//! Default audio output: finding the TV's endpoint, waiting for it to wake up, switching to it.

use crate::displays::wait_until;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::Duration;
use windows::Win32::Media::Audio::{
    eCommunications, eConsole, eMultimedia, eRender, ERole, IMMDevice, IMMDeviceEnumerator,
    MMDeviceEnumerator, DEVICE_STATE_ACTIVE,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
    COINIT_MULTITHREADED, STGM_READ,
};

/// Profile value meaning "the sound output of the selected TV".
pub const TV_AUTO: &str = "tv_auto";

/// Bumped by every switch, so that a late background retry never overrides a newer choice.
static GENERATION: AtomicU64 = AtomicU64::new(0);
static SWITCH_LOCK: Mutex<()> = Mutex::new(());

/// Result of a search that went on after the switch to the TV was already reported.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LateSwitch {
    pub ok: bool,
    pub message: String,
}

static LATE_LISTENER: OnceLock<Box<dyn Fn(LateSwitch) + Send + Sync>> = OnceLock::new();

/// Sets who is told about late results (the interface). Called once, at startup.
pub fn on_late_switch(listener: impl Fn(LateSwitch) + Send + Sync + 'static) {
    let _ = LATE_LISTENER.set(Box::new(listener));
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DefaultOutputs {
    pub main: Option<String>,
    pub communications: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Endpoint {
    pub(crate) id: String,
    pub(crate) name: String,
}

#[derive(Debug, Clone)]
pub enum Wanted {
    Id(String),
    /// Output carried by the video cable of the monitor with this name.
    MonitorNamed(String),
}

struct Com(bool);

impl Com {
    fn init() -> Self {
        Com(unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok())
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() };
        }
    }
}

fn enumerator() -> Option<IMMDeviceEnumerator> {
    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }.ok()
}

fn device_id(device: &IMMDevice) -> Option<String> {
    unsafe {
        let raw = device.GetId().ok()?;
        let id = raw.to_string().ok();
        CoTaskMemFree(Some(raw.0 as *const _));
        id
    }
}

fn default_for(role: ERole) -> Option<String> {
    let _com = Com::init();
    let enumerator = enumerator()?;
    let device = unsafe { enumerator.GetDefaultAudioEndpoint(eRender, role) }.ok()?;
    device_id(&device)
}

pub fn current_defaults() -> DefaultOutputs {
    DefaultOutputs {
        main: default_for(eConsole),
        communications: default_for(eCommunications),
    }
}

pub(crate) fn try_active_endpoints() -> Result<Vec<Endpoint>, String> {
    use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
    use windows::Win32::Foundation::RPC_E_CHANGED_MODE;

    let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let _com = if hr.is_ok() {
        Com(true)
    } else if hr == RPC_E_CHANGED_MODE {
        Com(false)
    } else {
        return Err("Initialisation du service audio Windows impossible.".to_string());
    };
    let enumerator =
        enumerator().ok_or_else(|| "Service audio Windows inaccessible.".to_string())?;
    let list = unsafe { enumerator.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE) }
        .map_err(|_| "Impossible de lister les sorties audio Windows.".to_string())?;
    let mut out = Vec::new();
    unsafe {
        for i in 0..list.GetCount().unwrap_or(0) {
            let Ok(device) = list.Item(i) else { continue };
            let Some(id) = device_id(&device) else {
                continue;
            };
            let name = device
                .OpenPropertyStore(STGM_READ)
                .and_then(|s| s.GetValue(&PKEY_Device_FriendlyName))
                .map(|v| v.to_string())
                .unwrap_or_default();
            out.push(Endpoint { id, name });
        }
    }
    Ok(out)
}

fn active_endpoints() -> Vec<Endpoint> {
    try_active_endpoints().unwrap_or_default()
}

/// Monitor name inside an endpoint name: "4 - LIVINGROOM TV (AMD High Definition Audio Device)" → "livingroom tv".
fn endpoint_label(name: &str) -> String {
    let full = name.to_lowercase();
    let label = full.rsplit_once(" (").map_or(full.as_str(), |(l, _)| l);
    let label = match label.split_once(" - ") {
        Some((n, rest)) if n.trim().chars().all(|c| c.is_ascii_digit()) => rest,
        _ => label,
    };
    label.trim().to_string()
}

fn find_endpoint(list: &[Endpoint], wanted: &Wanted) -> Option<Endpoint> {
    match wanted {
        Wanted::Id(id) => list.iter().find(|e| e.id.eq_ignore_ascii_case(id)),
        Wanted::MonitorNamed(name) => {
            let name = name.trim().to_lowercase();
            list.iter()
                .find(|e| !name.is_empty() && endpoint_label(&e.name) == name)
        }
    }
    .cloned()
}

/// Switches the given roles and checks that Windows really took the change into account.
fn switch_to(id: &str, roles: &[ERole]) -> Result<(), String> {
    for &role in roles {
        if default_for(role).as_deref() != Some(id) {
            set_default_endpoint(id, role)?;
        }
    }
    if roles.iter().all(|&r| default_for(r).as_deref() == Some(id)) {
        Ok(())
    } else {
        Err("Windows n’a pas changé la sortie audio".to_string())
    }
}

/// One attempt. `None` = superseded by a newer switch.
fn attempt(generation: u64, wanted: &Wanted) -> Option<Result<String, String>> {
    let _guard = SWITCH_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    if GENERATION.load(Ordering::SeqCst) != generation {
        return None;
    }
    Some(match find_endpoint(&active_endpoints(), wanted) {
        Some(e) => switch_to(&e.id, &[eConsole, eMultimedia, eCommunications]).map(|_| e.name),
        None => Err("sortie audio absente".to_string()),
    })
}

#[derive(Debug, PartialEq, Eq)]
enum SearchEnd {
    Switched(String),
    /// A newer switch took over: nothing to say about this one.
    Superseded,
    /// Reason of the last failure.
    TimedOut(String),
}

/// Retries until the output is there, a newer switch takes over, or the time is up.
fn search(
    timeout: Duration,
    mut attempt: impl FnMut() -> Option<Result<String, String>>,
) -> SearchEnd {
    let mut end = SearchEnd::Superseded;
    wait_until(timeout, || {
        end = match attempt() {
            Some(Ok(name)) => SearchEnd::Switched(name),
            Some(Err(reason)) => SearchEnd::TimedOut(reason),
            None => SearchEnd::Superseded,
        };
        !matches!(end, SearchEnd::TimedOut(_))
    });
    end
}

fn late_switch(end: SearchEnd) -> Option<LateSwitch> {
    match end {
        SearchEnd::Switched(name) => Some(LateSwitch {
            ok: true,
            message: format!("Son de la télé activé : {name}"),
        }),
        SearchEnd::TimedOut(reason) => Some(LateSwitch {
            ok: false,
            message: format!("Le son n’est pas passé sur la télé : {reason}"),
        }),
        SearchEnd::Superseded => None,
    }
}

/// Switches to the TV sound. HDMI outputs often appear a few seconds after the picture, so after a short
/// wait the search goes on in the background instead of delaying the display of Vesper.
pub fn switch_to_tv(wanted: Wanted) -> String {
    let generation = GENERATION.fetch_add(1, Ordering::SeqCst) + 1;
    match search(Duration::from_millis(1500), || attempt(generation, &wanted)) {
        SearchEnd::Switched(name) => return format!("Son : {name}"),
        SearchEnd::Superseded => {}
        SearchEnd::TimedOut(_) => {
            thread::spawn(move || {
                let end = search(Duration::from_secs(30), || attempt(generation, &wanted));
                if let (Some(late), Some(tell)) = (late_switch(end), LATE_LISTENER.get()) {
                    tell(late);
                }
            });
        }
    }
    "Son : en attente de la sortie de la télé".to_string()
}

/// Cancels any pending TV search and switches every audio role to an active output.
pub(crate) fn select_endpoint(id: &str) -> Result<Endpoint, String> {
    let trimmed = id.trim();
    if trimmed.is_empty() {
        return Err("Cette sortie audio est introuvable ou débranchée.".to_string());
    }
    let _guard = SWITCH_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let endpoints = try_active_endpoints()?;
    let Some(endpoint) = find_endpoint(&endpoints, &Wanted::Id(trimmed.to_string())) else {
        return Err("Cette sortie audio est introuvable ou débranchée.".to_string());
    };
    GENERATION.fetch_add(1, Ordering::SeqCst);
    switch_to(&endpoint.id, &[eConsole, eMultimedia, eCommunications])?;
    Ok(endpoint)
}

/// Cancels any pending TV switch and puts the desk outputs back.
pub fn restore(saved: &DefaultOutputs) -> Result<(), String> {
    GENERATION.fetch_add(1, Ordering::SeqCst);
    let _guard = SWITCH_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut result = Ok(());
    for (id, roles) in [
        (&saved.main, &[eConsole, eMultimedia][..]),
        (&saved.communications, &[eCommunications][..]),
    ] {
        let Some(id) = id else { continue };
        let mut last = Err("la sortie du bureau n’est pas disponible".to_string());
        // Sound carried by a desk monitor comes back after the monitor itself.
        wait_until(Duration::from_secs(5), || {
            if active_endpoints().iter().any(|e| &e.id == id) {
                last = switch_to(id, roles);
            }
            last.is_ok()
        });
        if result.is_ok() {
            result = last;
        }
    }
    result
}

fn set_default_endpoint(device_id: &str, role: ERole) -> Result<(), String> {
    use std::ffi::c_void;
    use windows::core::{IUnknown, Interface, GUID, HRESULT, PCWSTR};

    // Undocumented but standard Windows IPolicyConfig COM interface used by EarTrumpet & SoundSwitch
    const CLSID_POLICY_CONFIG: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);
    const IID_POLICY_CONFIG: GUID = GUID::from_u128(0xf8679f50_850a_41cf_9c72_430f290290c8);

    #[repr(C)]
    struct PolicyConfigVtbl {
        query_interface: *const c_void,
        add_ref: *const c_void,
        release: unsafe extern "system" fn(*mut c_void) -> u32,
        // Slots 3..12
        _pad: [*const c_void; 10],
        // Slot 13
        set_default_endpoint: unsafe extern "system" fn(*mut c_void, PCWSTR, ERole) -> HRESULT,
    }

    let id_w: Vec<u16> = device_id.encode_utf16().chain(std::iter::once(0)).collect();
    let _com = Com::init();
    unsafe {
        let unknown: IUnknown = CoCreateInstance(&CLSID_POLICY_CONFIG, None, CLSCTX_ALL)
            .map_err(|_| "Service audio Windows inaccessible".to_string())?;
        let mut raw: *mut c_void = std::ptr::null_mut();
        let hr = (unknown.vtable().QueryInterface)(unknown.as_raw(), &IID_POLICY_CONFIG, &mut raw);
        if hr.is_err() || raw.is_null() {
            return Err("Interface audio Windows indisponible".to_string());
        }
        let vtbl = *(raw as *mut *const PolicyConfigVtbl);
        let hr = ((*vtbl).set_default_endpoint)(raw, PCWSTR(id_w.as_ptr()), role);
        ((*vtbl).release)(raw);
        if hr.is_ok() {
            Ok(())
        } else {
            Err("Échec de la bascule audio Windows".to_string())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_sound_output_of_the_tv() {
        let ep = |id: &str, name: &str| Endpoint {
            id: id.to_string(),
            name: name.to_string(),
        };
        let list = [
            ep("r", "Haut-parleurs (Realtek(R) Audio)"),
            ep("mon", "1 - DESK MONITOR (AMD High Definition Audio Device)"),
            ep("tv", "4 - LIVINGROOM TV (AMD High Definition Audio Device)"),
        ];
        let by_name = |n: &str| find_endpoint(&list, &Wanted::MonitorNamed(n.to_string()));
        assert_eq!(by_name("LIVINGROOM TV").unwrap().id, "tv");
        assert_eq!(by_name("DESK MONITOR").unwrap().id, "mon");
        assert!(by_name("DESK").is_none());
        assert!(by_name("").is_none());
        assert_eq!(find_endpoint(&list, &Wanted::Id("R".into())).unwrap().id, "r");
    }

    #[test]
    fn late_searches_report_success_and_failure_but_not_replacement() {
        let mut tries = 0;
        let end = search(Duration::from_secs(5), || {
            tries += 1;
            Some(if tries < 3 {
                Err("sortie audio absente".to_string())
            } else {
                Ok("LIVINGROOM TV".to_string())
            })
        });
        assert_eq!(tries, 3);
        let late = late_switch(end).unwrap();
        assert!(late.ok && late.message.contains("LIVINGROOM TV"));

        let end = search(Duration::ZERO, || Some(Err("sortie audio absente".to_string())));
        let late = late_switch(end).unwrap();
        assert!(!late.ok && late.message.contains("sortie audio absente"));

        assert_eq!(late_switch(search(Duration::from_secs(5), || None)), None);
    }

    #[test]
    fn bumping_generation_supersedes_older_attempts() {
        let old = GENERATION.fetch_add(1, Ordering::SeqCst);
        GENERATION.fetch_add(1, Ordering::SeqCst);
        assert_eq!(attempt(old, &Wanted::Id("unused".into())), None);
    }

    #[test]
    #[ignore = "needs real audio outputs; read-only"]
    fn real_hardware_list() {
        println!("defaults: {:?}", current_defaults());
        let list = active_endpoints();
        for e in &list {
            println!("{e:?}");
        }
        for m in crate::displays::list_monitors().unwrap() {
            let found = find_endpoint(&list, &Wanted::MonitorNamed(m.name.clone()));
            println!("{} -> {found:?}", m.name);
        }
    }
}
