//! Default audio output: finding the TV's endpoint, waiting for it to wake up, switching to it.

use crate::displays::wait_until;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};
use windows::Win32::Media::Audio::{
    eCommunications, eConsole, eMultimedia, eRender, DigitalAudioDisplayDevice, ERole, IMMDevice,
    IMMDeviceEnumerator, MMDeviceEnumerator, PKEY_AudioEndpoint_FormFactor, DEVICE_STATE_ACTIVE,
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

/// The outputs that were there before the TV was lit.
static BEFORE_TV: Mutex<Vec<String>> = Mutex::new(Vec::new());
/// `(TV, output)` found by guessing: next time, it is not waited for.
static GUESSED: Mutex<Option<(String, String)>> = Mutex::new(None);
/// An output named after the TV may take a few seconds to come: guessing starts after them.
const GUESS_AFTER: Duration = Duration::from_secs(4);

/// Result of a search that went on after the switch to the TV was already reported.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LateSwitch {
    pub ok: bool,
    pub message: String,
    /// Nothing looks like the TV: the user is asked which output it is
    pub choose: bool,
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
    /// Carried by a video cable (HDMI, DisplayPort)
    pub(crate) on_screen: bool,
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
        return Err(tr!("Windows n’a pas changé le son. Réessayez."));
    };
    let enumerator =
        enumerator().ok_or_else(|| tr!("Windows n’a pas changé le son. Réessayez."))?;
    let list = unsafe { enumerator.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE) }
        .map_err(|_| tr!("Windows n’a pas changé le son. Réessayez."))?;
    let mut out = Vec::new();
    unsafe {
        for i in 0..list.GetCount().unwrap_or(0) {
            let Ok(device) = list.Item(i) else { continue };
            let Some(id) = device_id(&device) else {
                continue;
            };
            let store = device.OpenPropertyStore(STGM_READ);
            let read = |key| store.as_ref().ok().and_then(|s| s.GetValue(key).ok());
            let name = read(&PKEY_Device_FriendlyName).map(|v| v.to_string()).unwrap_or_default();
            let on_screen = read(&PKEY_AudioEndpoint_FormFactor)
                .and_then(|v| u32::try_from(&v).ok())
                .is_some_and(|form| form == DigitalAudioDisplayDevice.0 as u32);
            out.push(Endpoint { id, name, on_screen });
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

/// Called just before the TV is lit: the output that comes next is probably its own.
pub fn remember_outputs() {
    let ids = active_endpoints().into_iter().map(|e| e.id).collect();
    *BEFORE_TV.lock().unwrap_or_else(|e| e.into_inner()) = ids;
}

/// The output of a TV that does not give its exact name: an amplifier or a soundbar stands in between, or the
/// driver has its own names. `other_screens` are never chosen. `None` when several could be the one.
fn guess_tv_output(
    list: &[Endpoint],
    tv: &str,
    before: &[String],
    other_screens: &[String],
) -> Option<Endpoint> {
    let letters = |s: &str| -> String { s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect() };
    let tv = letters(tv);
    let is_near = |e: &&&Endpoint| {
        let label = letters(&endpoint_label(&e.name));
        label.len() >= 3 && tv.len() >= 3 && (label.contains(&tv) || tv.contains(&label))
    };
    let screens: Vec<&Endpoint> = list
        .iter()
        .filter(|e| e.on_screen)
        .filter(|e| !other_screens.iter().any(|s| s.trim().to_lowercase() == endpoint_label(&e.name)))
        .collect();
    let only = |found: Vec<&&Endpoint>| match found[..] {
        [one] => Some((*one).clone()),
        _ => None,
    };
    only(screens.iter().filter(is_near).collect())
        .or_else(|| only(screens.iter().filter(|e| !before.contains(&e.id)).collect()))
        .or_else(|| only(screens.iter().collect()))
}

/// What is known about this TV, without its name in the list. A guess is kept for the next time.
fn find_unnamed(list: &[Endpoint], tv: &str) -> Option<Endpoint> {
    let mut known = GUESSED.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, id)) = known.as_ref().filter(|(name, _)| name == tv) {
        if let Some(found) = list.iter().find(|e| &e.id == id) {
            return Some(found.clone());
        }
    }
    let others: Vec<String> = crate::displays::list_monitors()
        .unwrap_or_default()
        .into_iter()
        .map(|m| m.name)
        .filter(|name| !name.is_empty() && name != tv)
        .collect();
    let before = BEFORE_TV.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let found = guess_tv_output(list, tv, &before, &others)?;
    crate::logs::info(format!("Son : « {} » choisi pour la télé « {tv} »", found.name));
    *known = Some((tv.to_string(), found.id.clone()));
    Some(found)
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
        Err(tr!("Windows n’a pas changé la sortie audio"))
    }
}

/// One attempt. `None` = superseded by a newer switch.
fn attempt(generation: u64, wanted: &Wanted, may_guess: bool) -> Option<Result<String, String>> {
    let _guard = SWITCH_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    if GENERATION.load(Ordering::SeqCst) != generation {
        return None;
    }
    let list = active_endpoints();
    let found = find_endpoint(&list, wanted).or_else(|| match wanted {
        Wanted::MonitorNamed(tv) if may_guess || knows(tv) => find_unnamed(&list, tv),
        _ => None,
    });
    Some(match found {
        Some(e) => switch_to(&e.id, &[eConsole, eMultimedia, eCommunications]).map(|_| e.name),
        None => Err(tr!("sortie audio absente")),
    })
}

fn knows(tv: &str) -> bool {
    let known = GUESSED.lock().unwrap_or_else(|e| e.into_inner());
    known.as_ref().is_some_and(|(name, _)| name == tv)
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

fn late_switch(end: SearchEnd, wanted: &Wanted) -> Option<LateSwitch> {
    match end {
        SearchEnd::Switched(name) => Some(LateSwitch {
            ok: true,
            message: tr!("Son de la télé activé : {name}", name),
            choose: false,
        }),
        SearchEnd::TimedOut(reason) => Some(LateSwitch {
            ok: false,
            message: tr!("Le son n’est pas passé sur la télé : {reason}", reason),
            choose: matches!(wanted, Wanted::MonitorNamed(_)),
        }),
        SearchEnd::Superseded => None,
    }
}

/// Switches to the TV sound, and gives a line for the journal. HDMI outputs often appear a few seconds after the picture, so after a short
/// wait the search goes on in the background instead of delaying the display of Vesper.
pub fn switch_to_tv(wanted: Wanted) -> String {
    let generation = GENERATION.fetch_add(1, Ordering::SeqCst) + 1;
    match search(Duration::from_millis(1500), || attempt(generation, &wanted, false)) {
        SearchEnd::Switched(name) => return format!("Son : {name}"),
        SearchEnd::Superseded => {}
        SearchEnd::TimedOut(_) => {
            thread::spawn(move || {
                let start = Instant::now();
                let end = search(Duration::from_secs(30), || {
                    attempt(generation, &wanted, start.elapsed() >= GUESS_AFTER)
                });
                if let (Some(late), Some(tell)) = (late_switch(end, &wanted), LATE_LISTENER.get()) {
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
        return Err(tr!("Cette sortie audio est introuvable ou débranchée."));
    }
    let _guard = SWITCH_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let endpoints = try_active_endpoints()?;
    let Some(endpoint) = find_endpoint(&endpoints, &Wanted::Id(trimmed.to_string())) else {
        return Err(tr!("Cette sortie audio est introuvable ou débranchée."));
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
        let mut last = Err(tr!("la sortie du bureau n’est pas disponible"));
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
            .map_err(|_| tr!("Windows n’a pas changé le son. Réessayez."))?;
        let mut raw: *mut c_void = std::ptr::null_mut();
        let hr = (unknown.vtable().QueryInterface)(unknown.as_raw(), &IID_POLICY_CONFIG, &mut raw);
        if hr.is_err() || raw.is_null() {
            return Err(tr!("Windows n’a pas changé le son. Réessayez."));
        }
        let vtbl = *(raw as *mut *const PolicyConfigVtbl);
        let hr = ((*vtbl).set_default_endpoint)(raw, PCWSTR(id_w.as_ptr()), role);
        ((*vtbl).release)(raw);
        if hr.is_ok() {
            Ok(())
        } else {
            Err(tr!("Windows n’a pas changé le son. Réessayez."))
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
            on_screen: id != "r",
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

    /// An amplifier, a soundbar or a driver may give another name to the output of the TV.
    #[test]
    fn guesses_the_output_of_a_tv_behind_an_amplifier() {
        let ep = |id: &str, name: &str, on_screen: bool| Endpoint {
            id: id.to_string(),
            name: name.to_string(),
            on_screen,
        };
        let speakers = ep("r", "Haut-parleurs (Realtek(R) Audio)", false);
        let desk = ep("mon", "1 - DESK MONITOR (AMD High Definition Audio Device)", true);
        let amp = ep("amp", "4 - DENON-AVR (AMD High Definition Audio Device)", true);
        let generic = ep("gen", "Digital Audio (HDMI) (High Definition Audio Device)", true);
        let desks = ["DESK MONITOR".to_string()];
        let guess = |list: &[Endpoint], before: &[&str]| {
            let before: Vec<String> = before.iter().map(|b| b.to_string()).collect();
            guess_tv_output(list, "LG TV SSCR2", &before, &desks).map(|e| e.id)
        };

        let near = ep("lg", "3 - LG TV (NVIDIA High Definition Audio)", true);
        assert_eq!(guess(&[near, amp.clone()], &["amp"]).as_deref(), Some("lg"), "the name is close");
        assert_eq!(guess(&[speakers.clone(), desk.clone(), amp.clone()], &["r", "mon"]).as_deref(), Some("amp"));
        assert_eq!(guess(&[amp.clone(), generic.clone()], &["gen"]).as_deref(), Some("amp"), "it came with the TV");
        assert_eq!(guess(&[amp.clone(), generic], &[]), None, "two of them: the user knows better");
        assert_eq!(guess(&[speakers, desk], &[]), None, "never the desk, nor the speakers");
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
        let tv = Wanted::MonitorNamed("LIVINGROOM TV".into());
        let late = late_switch(end, &tv).unwrap();
        assert!(late.ok && !late.choose && late.message.contains("LIVINGROOM TV"));

        let end = search(Duration::ZERO, || Some(Err("sortie audio absente".to_string())));
        let late = late_switch(end, &tv).unwrap();
        assert!(!late.ok && late.choose && late.message.contains("sortie audio absente"));
        let end = SearchEnd::TimedOut("sortie audio absente".into());
        assert!(!late_switch(end, &Wanted::Id("amp".into())).unwrap().choose, "the user already chose");

        assert_eq!(late_switch(search(Duration::from_secs(5), || None), &tv), None);
    }

    #[test]
    fn bumping_generation_supersedes_older_attempts() {
        let old = GENERATION.fetch_add(1, Ordering::SeqCst);
        GENERATION.fetch_add(1, Ordering::SeqCst);
        assert_eq!(attempt(old, &Wanted::Id("unused".into()), true), None);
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
            println!("{} -> {found:?}, guess {:?}", m.name, guess_tv_output(&list, &m.name, &[], &[]));
        }
    }
}
