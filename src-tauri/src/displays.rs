//! Windows display topology (CCD API).
//!
//! Monitors are always identified by their device path (`\\?\DISPLAY#HEC0030#...`), which is tied to the
//! physical screen and port. GDI names (`\\.\DISPLAY3`) are only *sources*: while a screen is off, Windows
//! can route any free source to any monitor, so they must never be used to pick the TV.

use base64::Engine;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::thread;
use std::time::{Duration, Instant};
use windows::core::PCWSTR;
use windows::Win32::Devices::Display::*;
use windows::Win32::Foundation::{ERROR_INSUFFICIENT_BUFFER, ERROR_SUCCESS, LUID};

const PATH_ACTIVE: u32 = 0x1;
const MODE_IDX_INVALID: u32 = 0xFFFF_FFFF;
/// Scaling steps offered by Windows, in order.
const DPI_STEPS: [u32; 12] = [100, 125, 150, 175, 200, 225, 250, 300, 350, 400, 450, 500];

/// `(adapter high, adapter low, id)`: identifies a target or a source until the next reboot only.
pub type Key = (i32, u32, u32);

fn key(adapter: LUID, id: u32) -> Key {
    (adapter.HighPart, adapter.LowPart, id)
}

fn luid(k: Key) -> LUID {
    LUID {
        HighPart: k.0,
        LowPart: k.1,
    }
}

#[derive(Debug, Clone)]
pub struct Monitor {
    pub device_path: String,
    pub name: String,
    pub target: Key,
    /// Set only while the monitor is active.
    pub source: Option<Key>,
    pub gdi_name: Option<String>,
    pub x: i32,
    pub y: i32,
}

impl Monitor {
    pub fn is_active(&self) -> bool {
        self.source.is_some()
    }

    pub fn is_primary(&self) -> bool {
        self.is_active() && self.x == 0 && self.y == 0
    }

    pub fn display_name(&self) -> &str {
        if self.name.is_empty() {
            "Écran sans nom"
        } else {
            &self.name
        }
    }
}

#[derive(Clone, Default)]
struct Config {
    paths: Vec<DISPLAYCONFIG_PATH_INFO>,
    modes: Vec<DISPLAYCONFIG_MODE_INFO>,
}

/// Screen rectangle of one target: `(target, x, y, width, height)`.
type Placement = (Key, i32, i32, u32, u32);

impl Config {
    fn source_mode(&self, p: &DISPLAYCONFIG_PATH_INFO) -> Option<DISPLAYCONFIG_SOURCE_MODE> {
        let idx = unsafe { p.sourceInfo.Anonymous.modeInfoIdx } as usize;
        let mode = self.modes.get(idx)?;
        (mode.infoType == DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE)
            .then(|| unsafe { mode.Anonymous.sourceMode })
    }

    /// Where each screen sits on the desktop, sorted so that two layouts can be compared.
    fn layout(&self) -> Vec<Placement> {
        let mut out: Vec<Placement> = self
            .paths
            .iter()
            .filter_map(|p| {
                let s = self.source_mode(p)?;
                let target = key(p.targetInfo.adapterId, p.targetInfo.id);
                Some((target, s.position.x, s.position.y, s.width, s.height))
            })
            .collect();
        out.sort_unstable();
        out
    }

    /// Moves the whole desktop so that the given point becomes the origin (= the primary screen).
    fn shift_origin(&mut self, x: i32, y: i32) {
        for m in &mut self.modes {
            if m.infoType == DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE {
                unsafe {
                    m.Anonymous.sourceMode.position.x -= x;
                    m.Anonymous.sourceMode.position.y -= y;
                }
            }
        }
    }
}

fn query(flags: QUERY_DISPLAY_CONFIG_FLAGS) -> Result<Config, String> {
    // The topology can change between the two calls, hence the retry.
    for _ in 0..5 {
        let (mut p_cnt, mut m_cnt) = (0u32, 0u32);
        unsafe {
            if GetDisplayConfigBufferSizes(flags, &mut p_cnt, &mut m_cnt) != ERROR_SUCCESS {
                break;
            }
            let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); p_cnt as usize];
            let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); m_cnt as usize];
            let rc = QueryDisplayConfig(
                flags,
                &mut p_cnt,
                paths.as_mut_ptr(),
                &mut m_cnt,
                modes.as_mut_ptr(),
                None,
            );
            if rc == ERROR_INSUFFICIENT_BUFFER {
                continue;
            }
            if rc != ERROR_SUCCESS {
                break;
            }
            paths.truncate(p_cnt as usize);
            modes.truncate(m_cnt as usize);
            return Ok(Config { paths, modes });
        }
    }
    Err("Impossible de lire la configuration des écrans Windows".to_string())
}

fn active_config() -> Result<Config, String> {
    query(QDC_ONLY_ACTIVE_PATHS)
}

fn info_header<T>(kind: DISPLAYCONFIG_DEVICE_INFO_TYPE, k: Key) -> DISPLAYCONFIG_DEVICE_INFO_HEADER {
    DISPLAYCONFIG_DEVICE_INFO_HEADER {
        r#type: kind,
        size: std::mem::size_of::<T>() as u32,
        adapterId: luid(k),
        id: k.2,
    }
}

fn wide_to_string(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end]).trim().to_string()
}

/// `(device path, friendly name)` of a target.
pub fn target_identity(target: Key) -> Option<(String, String)> {
    let mut info = DISPLAYCONFIG_TARGET_DEVICE_NAME {
        header: info_header::<DISPLAYCONFIG_TARGET_DEVICE_NAME>(
            DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
            target,
        ),
        ..Default::default()
    };
    if unsafe { DisplayConfigGetDeviceInfo(&mut info.header) } != 0 {
        return None;
    }
    let path = wide_to_string(&info.monitorDevicePath);
    (!path.is_empty()).then(|| (path, wide_to_string(&info.monitorFriendlyDeviceName)))
}

fn source_gdi_name(source: Key) -> Option<String> {
    let mut info = DISPLAYCONFIG_SOURCE_DEVICE_NAME {
        header: info_header::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>(
            DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
            source,
        ),
        ..Default::default()
    };
    if unsafe { DisplayConfigGetDeviceInfo(&mut info.header) } != 0 {
        return None;
    }
    let name = wide_to_string(&info.viewGdiDeviceName);
    (!name.is_empty()).then_some(name)
}

/// Best mode announced by the monitor itself (available even while it is inactive).
pub fn preferred_mode(target: Key) -> Option<(u32, u32, u32)> {
    let mut info = DISPLAYCONFIG_TARGET_PREFERRED_MODE {
        header: info_header::<DISPLAYCONFIG_TARGET_PREFERRED_MODE>(
            DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_PREFERRED_MODE,
            target,
        ),
        ..Default::default()
    };
    if unsafe { DisplayConfigGetDeviceInfo(&mut info.header) } != 0 || info.width == 0 {
        return None;
    }
    let rate = info.targetMode.targetVideoSignalInfo.vSyncFreq;
    let hz = if rate.Denominator == 0 {
        60
    } else {
        (rate.Numerator as f64 / rate.Denominator as f64).round() as u32
    };
    Some((info.width, info.height, hz))
}

/// Every monitor Windows can currently reach, active or not.
pub fn list_monitors() -> Result<Vec<Monitor>, String> {
    let all = query(QDC_ALL_PATHS)?;
    let mut out: Vec<Monitor> = Vec::new();
    for p in &all.paths {
        if !p.targetInfo.targetAvailable.as_bool() {
            continue;
        }
        let target = key(p.targetInfo.adapterId, p.targetInfo.id);
        let idx = match out.iter().position(|m| m.target == target) {
            Some(i) => i,
            None => {
                let Some((device_path, name)) = target_identity(target) else {
                    continue;
                };
                out.push(Monitor {
                    device_path,
                    name,
                    target,
                    source: None,
                    gdi_name: None,
                    x: 0,
                    y: 0,
                });
                out.len() - 1
            }
        };
        if p.flags & PATH_ACTIVE != 0 {
            let source = key(p.sourceInfo.adapterId, p.sourceInfo.id);
            let m = &mut out[idx];
            m.source = Some(source);
            m.gdi_name = source_gdi_name(source);
            if let Some(s) = all.source_mode(p) {
                (m.x, m.y) = (s.position.x, s.position.y);
            }
        }
    }
    Ok(out)
}

/// Manufacturer + product code inside a device path; survives plugging the screen into another port.
fn model_code(device_path: &str) -> Option<&str> {
    device_path.split('#').nth(1).filter(|s| !s.is_empty())
}

/// Finds a saved monitor: same device path, or else the only connected screen of the same model.
pub fn find_monitor<'a>(monitors: &'a [Monitor], device_path: &str) -> Option<&'a Monitor> {
    if let Some(m) = monitors
        .iter()
        .find(|m| m.device_path.eq_ignore_ascii_case(device_path))
    {
        return Some(m);
    }
    let wanted = model_code(device_path)?;
    let mut same = monitors.iter().filter(|m| {
        model_code(&m.device_path).is_some_and(|code| code.eq_ignore_ascii_case(wanted))
    });
    let first = same.next()?;
    same.next().is_none().then_some(first)
}

// ---------------------------------------------------------------------------------------------
// Applying topologies
// ---------------------------------------------------------------------------------------------

fn set_config(cfg: &Config, flags: SET_DISPLAY_CONFIG_FLAGS) -> Result<(), String> {
    let modes = (!cfg.modes.is_empty()).then_some(cfg.modes.as_slice());
    let flags = flags | SDC_USE_SUPPLIED_DISPLAY_CONFIG | SDC_ALLOW_CHANGES;
    match unsafe { SetDisplayConfig(Some(&cfg.paths), modes, flags) } {
        0 => Ok(()),
        rc => Err(format!(
            "Windows a refusé la disposition des écrans (code {rc})"
        )),
    }
}

/// Picks the path that lights `target`: the active one if any, otherwise one using a free source.
fn pick_path(all: &[DISPLAYCONFIG_PATH_INFO], target: Key) -> Option<DISPLAYCONFIG_PATH_INFO> {
    let source_of =
        |p: &DISPLAYCONFIG_PATH_INFO| key(p.sourceInfo.adapterId, p.sourceInfo.id);
    let candidates: Vec<_> = all
        .iter()
        .filter(|p| key(p.targetInfo.adapterId, p.targetInfo.id) == target)
        .collect();
    let used: Vec<Key> = all
        .iter()
        .filter(|p| p.flags & PATH_ACTIVE != 0)
        .map(source_of)
        .collect();
    candidates
        .iter()
        .find(|p| p.flags & PATH_ACTIVE != 0)
        .or_else(|| candidates.iter().find(|p| !used.contains(&source_of(p))))
        .map(|p| **p)
}

/// Lets Windows choose the mode of this path.
fn without_modes(mut p: DISPLAYCONFIG_PATH_INFO) -> DISPLAYCONFIG_PATH_INFO {
    p.flags |= PATH_ACTIVE;
    p.sourceInfo.Anonymous.modeInfoIdx = MODE_IDX_INVALID;
    p.targetInfo.Anonymous.modeInfoIdx = MODE_IDX_INVALID;
    p.targetInfo.refreshRate = DISPLAYCONFIG_RATIONAL::default();
    p.targetInfo.scanLineOrdering = DISPLAYCONFIG_SCANLINE_ORDERING_UNSPECIFIED;
    p
}

fn config_with_target(target: Key, only: bool) -> Result<Config, String> {
    let all = query(QDC_ALL_PATHS)?;
    let path = pick_path(&all.paths, target)
        .ok_or_else(|| "Aucune sortie vidéo libre pour allumer la télé".to_string())?;
    let mut cfg = if only {
        Config::default()
    } else {
        active_config()?
    };
    cfg.paths.push(without_modes(path));
    Ok(cfg)
}

/// Lights the target, alone or next to the active screens. Returns false when nothing had to change.
///
/// The TV layout is deliberately *not* saved in the Windows display database: the desk layout stays the
/// one Windows knows, so a crash or a power cut brings the desk back at the next start.
pub fn activate(target: Key, only: bool) -> Result<bool, String> {
    let is_done = || {
        list_monitors().is_ok_and(|list| {
            let mut active = list.iter().filter(|m| m.is_active());
            if only {
                active.next().is_some_and(|m| m.target == target) && active.next().is_none()
            } else {
                active.any(|m| m.target == target)
            }
        })
    };
    if is_done() {
        return Ok(false);
    }
    set_config(&config_with_target(target, only)?, SDC_APPLY)?;
    if wait_until(Duration::from_secs(4), is_done) {
        Ok(true)
    } else if only {
        Err("La télé ne s’est pas allumée seule comme demandé".to_string())
    } else {
        Err("La télé ne s’est pas allumée".to_string())
    }
}

/// Makes an active target the primary screen by moving the desktop origin onto it.
pub fn make_primary(target: Key) -> Result<(), String> {
    let mut cfg = active_config()?;
    let Some(&(_, x, y, _, _)) = cfg.layout().iter().find(|p| p.0 == target) else {
        return Err("La télé n’est pas active".to_string());
    };
    if (x, y) == (0, 0) {
        return Ok(());
    }
    cfg.shift_origin(x, y);
    set_config(&cfg, SDC_APPLY)
}

pub fn wait_until(timeout: Duration, mut done: impl FnMut() -> bool) -> bool {
    let start = Instant::now();
    loop {
        if done() {
            return true;
        }
        if start.elapsed() >= timeout {
            return false;
        }
        thread::sleep(Duration::from_millis(150));
    }
}

// ---------------------------------------------------------------------------------------------
// Saving / restoring an exact layout
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedPath {
    pub device_path: String,
    pub name: String,
    /// `DISPLAYCONFIG_PATH_INFO`, base64.
    raw: String,
}

/// Position, size, refresh rate and rotation of every active screen, as Windows describes them.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SavedLayout {
    pub paths: Vec<SavedPath>,
    /// `DISPLAYCONFIG_MODE_INFO`, base64.
    modes: Vec<String>,
}

/// Plain C structs without pointers, for which every bit pattern is valid.
trait RawStruct: Copy {}
impl RawStruct for DISPLAYCONFIG_PATH_INFO {}
impl RawStruct for DISPLAYCONFIG_MODE_INFO {}

fn to_raw<T: RawStruct>(v: &T) -> String {
    let bytes =
        unsafe { std::slice::from_raw_parts(v as *const T as *const u8, std::mem::size_of::<T>()) };
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

fn from_raw<T: RawStruct>(s: &str) -> Option<T> {
    let bytes = base64::engine::general_purpose::STANDARD.decode(s).ok()?;
    (bytes.len() == std::mem::size_of::<T>())
        .then(|| unsafe { std::ptr::read_unaligned(bytes.as_ptr() as *const T) })
}

pub fn capture_layout() -> Result<SavedLayout, String> {
    capture_layout_excluding(None)
}

pub fn capture_layout_excluding(exclude_device_path: Option<&str>) -> Result<SavedLayout, String> {
    let cfg = active_config()?;
    let mut all_paths = Vec::new();
    for p in &cfg.paths {
        let (device_path, name) = target_identity(key(p.targetInfo.adapterId, p.targetInfo.id))
            .ok_or_else(|| "Un écran du bureau n’a pas pu être identifié".to_string())?;
        all_paths.push(SavedPath {
            device_path,
            name,
            raw: to_raw(p),
        });
    }
    if all_paths.is_empty() {
        return Err("Aucun écran actif à sauvegarder".to_string());
    }
    let paths = if let Some(excluded) = exclude_device_path.filter(|s| !s.trim().is_empty()) {
        let filtered: Vec<SavedPath> = all_paths
            .iter()
            .filter(|p| !p.device_path.eq_ignore_ascii_case(excluded))
            .cloned()
            .collect();
        // Safety: never produce an empty layout if only the excluded virtual screen was active.
        if filtered.is_empty() {
            all_paths
        } else {
            filtered
        }
    } else {
        all_paths
    };
    Ok(SavedLayout {
        paths,
        modes: cfg.modes.iter().map(to_raw).collect(),
    })
}

impl SavedLayout {
    /// Names of the saved screens that cannot be reached right now.
    fn missing(&self, monitors: &[Monitor]) -> Vec<String> {
        self.paths
            .iter()
            .filter(|p| find_monitor(monitors, &p.device_path).is_none())
            .map(|p| p.name.clone())
            .collect()
    }

    /// True when exactly the saved screens are on (wherever they are placed).
    pub fn same_screens_active(&self, monitors: &[Monitor]) -> bool {
        let wanted: Option<Vec<Key>> = self
            .paths
            .iter()
            .map(|p| find_monitor(monitors, &p.device_path).map(|m| m.target))
            .collect();
        let Some(mut wanted) = wanted else {
            return false;
        };
        let mut active: Vec<Key> = monitors
            .iter()
            .filter(|m| m.is_active())
            .map(|m| m.target)
            .collect();
        wanted.sort_unstable();
        active.sort_unstable();
        wanted == active
    }

    /// Translates the saved structures to today's adapter/target ids (they change at each reboot) and
    /// drops the screens that are not reachable.
    fn rebuild(&self, monitors: &[Monitor]) -> Config {
        let mut kept: Vec<(DISPLAYCONFIG_PATH_INFO, Key)> = Vec::new();
        let mut adapters: HashMap<(i32, u32), (i32, u32)> = HashMap::new();
        for saved in &self.paths {
            let (Some(p), Some(m)) = (
                from_raw::<DISPLAYCONFIG_PATH_INFO>(&saved.raw),
                find_monitor(monitors, &saved.device_path),
            ) else {
                continue;
            };
            let old = p.targetInfo.adapterId;
            adapters.insert((old.HighPart, old.LowPart), (m.target.0, m.target.1));
            kept.push((p, m.target));
        }

        let mut cfg = Config::default();
        let mut moved: HashMap<u32, u32> = HashMap::new();
        for (mut p, target) in kept {
            let old = p.sourceInfo.adapterId;
            let old = (old.HighPart, old.LowPart);
            let (high, low) = adapters.get(&old).copied().unwrap_or(old);
            let source: Key = (high, low, p.sourceInfo.id);

            let mut move_mode = |idx: u32, owner: Key| -> u32 {
                if let Some(&new) = moved.get(&idx) {
                    return new; // cloned screens share one source mode
                }
                let Some(mut mode) = self
                    .modes
                    .get(idx as usize)
                    .and_then(|raw| from_raw::<DISPLAYCONFIG_MODE_INFO>(raw))
                else {
                    return MODE_IDX_INVALID;
                };
                mode.adapterId = luid(owner);
                mode.id = owner.2;
                cfg.modes.push(mode);
                let new = cfg.modes.len() as u32 - 1;
                moved.insert(idx, new);
                new
            };
            let source_idx = move_mode(unsafe { p.sourceInfo.Anonymous.modeInfoIdx }, source);
            let target_idx = move_mode(unsafe { p.targetInfo.Anonymous.modeInfoIdx }, target);

            p.sourceInfo.adapterId = luid(source);
            p.sourceInfo.Anonymous.modeInfoIdx = source_idx;
            p.targetInfo.adapterId = luid(target);
            p.targetInfo.id = target.2;
            p.targetInfo.Anonymous.modeInfoIdx = target_idx;
            p.flags |= PATH_ACTIVE;
            cfg.paths.push(p);
        }

        // Windows requires a screen at the origin; it may be the one that is missing.
        let layout = cfg.layout();
        if !layout.iter().any(|p| (p.1, p.2) == (0, 0)) {
            if let Some(&(_, x, y, _, _)) = layout.first() {
                cfg.shift_origin(x, y);
            }
        }
        cfg
    }

    /// Puts the saved layout back and checks the result. `Ok` carries warnings to show to the user.
    pub fn restore(&self) -> Result<Vec<String>, String> {
        // Monitors in deep sleep can take a few seconds to answer again.
        wait_until(Duration::from_secs(6), || {
            list_monitors().is_ok_and(|m| self.missing(&m).is_empty())
        });
        let monitors = list_monitors()?;
        let missing = self.missing(&monitors);
        if missing.len() == self.paths.len() {
            return Err("Aucun écran du bureau n’est détecté".to_string());
        }
        let mut warnings = Vec::new();
        if !missing.is_empty() {
            warnings.push(format!("Écran(s) non détecté(s) : {}", missing.join(", ")));
        }

        let wanted = self.rebuild(&monitors);
        let expected = wanted.layout();
        if expected.is_empty() {
            return Err("La disposition sauvegardée est illisible".to_string());
        }
        let exact = || active_config().is_ok_and(|c| c.layout() == expected);
        let screens_on = || {
            active_config().is_ok_and(|c| {
                let on = c.layout();
                on.len() == expected.len() && on.iter().zip(&expected).all(|(a, b)| a.0 == b.0)
            })
        };

        // Always applied once, even if positions already match: the refresh rate may differ.
        let mut last_err = String::new();
        for _ in 0..3 {
            match set_config(&wanted, SDC_APPLY | SDC_SAVE_TO_DATABASE) {
                Ok(()) if wait_until(Duration::from_secs(3), exact) => return Ok(warnings),
                Ok(()) => last_err = "disposition obtenue différente".to_string(),
                Err(e) => last_err = e,
            }
            thread::sleep(Duration::from_millis(500));
        }

        // Last resort: the desk layout Windows itself remembers for these screens.
        if !screens_on() {
            unsafe { SetDisplayConfig(None, None, SDC_APPLY | SDC_USE_DATABASE_CURRENT) };
            wait_until(Duration::from_secs(3), screens_on);
        }
        if exact() {
            Ok(warnings)
        } else if screens_on() {
            warnings.push("Écrans rallumés, mais leur position est à vérifier".to_string());
            Ok(warnings)
        } else {
            Err(format!(
                "Les écrans du bureau ne sont pas revenus : {last_err}"
            ))
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Resolution / refresh rate
// ---------------------------------------------------------------------------------------------

/// Closest supported mode: exact resolution, then the highest refresh rate not above the wanted one.
fn pick_mode(modes: &[(u32, u32, u32)], res: (u32, u32), hz: u32) -> Option<(u32, u32, u32)> {
    let rates = || modes.iter().filter(|m| (m.0, m.1) == res).copied();
    rates()
        .filter(|m| m.2 <= hz)
        .max_by_key(|m| m.2)
        .or_else(|| rates().min_by_key(|m| m.2))
}

/// Refresh rate in use on an active screen.
pub fn current_hz(mon: &Monitor) -> Option<u32> {
    use windows::Win32::Graphics::Gdi::*;

    let dev: Vec<u16> = mon.gdi_name.as_deref()?.encode_utf16().chain(std::iter::once(0)).collect();
    let mut mode = DEVMODEW {
        dmSize: std::mem::size_of::<DEVMODEW>() as u16,
        ..Default::default()
    };
    unsafe { EnumDisplaySettingsW(PCWSTR(dev.as_ptr()), ENUM_CURRENT_SETTINGS, &mut mode) }
        .as_bool()
        .then_some(mode.dmDisplayFrequency)
}

/// `res == None` / `hz == 0` mean "native for this screen".
pub fn apply_mode(mon: &Monitor, res: Option<(u32, u32)>, hz: u32) -> Result<String, String> {
    use windows::Win32::Graphics::Gdi::*;

    let gdi = mon.gdi_name.as_deref().ok_or("Écran inactif")?;
    let dev_w: Vec<u16> = gdi.encode_utf16().chain(std::iter::once(0)).collect();
    let dev = PCWSTR(dev_w.as_ptr());
    let mut current = DEVMODEW {
        dmSize: std::mem::size_of::<DEVMODEW>() as u16,
        ..Default::default()
    };
    let mut modes = Vec::new();
    unsafe {
        let mut dm = current;
        if !EnumDisplaySettingsW(dev, ENUM_CURRENT_SETTINGS, &mut current).as_bool() {
            return Err("Impossible de lire le mode d’affichage actuel".to_string());
        }
        let mut i = 0;
        while EnumDisplaySettingsW(dev, ENUM_DISPLAY_SETTINGS_MODE(i), &mut dm).as_bool() {
            modes.push((dm.dmPelsWidth, dm.dmPelsHeight, dm.dmDisplayFrequency));
            i += 1;
        }
    }

    let cur = (
        current.dmPelsWidth,
        current.dmPelsHeight,
        current.dmDisplayFrequency,
    );
    let native = preferred_mode(mon.target).unwrap_or(cur);
    let res = res.unwrap_or((native.0, native.1));
    let chosen = pick_mode(&modes, res, if hz > 0 { hz } else { native.2 })
        .ok_or_else(|| format!("{}×{} non pris en charge par cet écran", res.0, res.1))?;

    if chosen != cur {
        let mut dm = current;
        dm.dmPelsWidth = chosen.0;
        dm.dmPelsHeight = chosen.1;
        dm.dmDisplayFrequency = chosen.2;
        dm.dmFields = DM_PELSWIDTH | DM_PELSHEIGHT | DM_DISPLAYFREQUENCY;
        // No CDS_UPDATEREGISTRY: like the topology, the TV mode is temporary.
        for flags in [CDS_TEST, CDS_TYPE(0)] {
            let rc = unsafe { ChangeDisplaySettingsExW(dev, Some(&dm), None, flags, None) };
            if rc != DISP_CHANGE_SUCCESSFUL {
                return Err(format!(
                    "Windows a refusé {}×{} à {} Hz",
                    chosen.0, chosen.1, chosen.2
                ));
            }
        }
    }
    let mut msg = format!("{}×{} à {} Hz", chosen.0, chosen.1, chosen.2);
    if hz > 0 && chosen.2 != hz {
        msg.push_str(&format!(" ({hz} Hz non disponible)"));
    }
    Ok(msg)
}

// ---------------------------------------------------------------------------------------------
// HDR and scaling
// ---------------------------------------------------------------------------------------------

/// `None` when the screen does not support HDR.
pub fn hdr_enabled(target: Key) -> Option<bool> {
    let mut info = DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO {
        header: info_header::<DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO>(
            DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO,
            target,
        ),
        ..Default::default()
    };
    if unsafe { DisplayConfigGetDeviceInfo(&mut info.header) } != 0 {
        return None;
    }
    let bits = unsafe { info.Anonymous.value };
    (bits & 0x1 != 0).then_some(bits & 0x2 != 0)
}

pub fn set_hdr(target: Key, enable: bool) -> Result<(), String> {
    let mut req = DISPLAYCONFIG_SET_ADVANCED_COLOR_STATE {
        header: info_header::<DISPLAYCONFIG_SET_ADVANCED_COLOR_STATE>(
            DISPLAYCONFIG_DEVICE_INFO_SET_ADVANCED_COLOR_STATE,
            target,
        ),
        ..Default::default()
    };
    req.Anonymous.value = enable as u32;
    if unsafe { DisplayConfigSetDeviceInfo(&req.header) } == 0 {
        Ok(())
    } else {
        Err("Impossible de modifier le HDR sur cet écran".to_string())
    }
}

// Undocumented but stable since Windows 10: the calls behind the "Scale" list of Windows Settings.
// Values are relative to the recommended scaling of the screen.
#[repr(C)]
struct DpiGet {
    header: DISPLAYCONFIG_DEVICE_INFO_HEADER,
    min_rel: i32,
    cur_rel: i32,
    max_rel: i32,
}

#[repr(C)]
struct DpiSet {
    header: DISPLAYCONFIG_DEVICE_INFO_HEADER,
    rel: i32,
}

fn dpi_info(source: Key) -> Option<DpiGet> {
    let mut info = DpiGet {
        header: info_header::<DpiGet>(DISPLAYCONFIG_DEVICE_INFO_TYPE(-3), source),
        min_rel: 0,
        cur_rel: 0,
        max_rel: 0,
    };
    (unsafe { DisplayConfigGetDeviceInfo(&mut info.header) } == 0).then_some(info)
}

fn dpi_step(min_rel: i32, rel: i32) -> Option<u32> {
    let idx = usize::try_from(rel - min_rel).ok()?;
    DPI_STEPS.get(idx).copied()
}

/// Relative value for a percentage, clamped to what the screen allows.
fn dpi_relative(min_rel: i32, max_rel: i32, percent: u32) -> Option<i32> {
    let idx = DPI_STEPS.iter().position(|&s| s == percent)? as i32;
    Some((idx + min_rel).min(max_rel))
}

pub fn dpi_percent(source: Key) -> Option<u32> {
    let info = dpi_info(source)?;
    dpi_step(info.min_rel, info.cur_rel)
}

/// Returns the percentage really applied.
pub fn set_dpi_percent(source: Key, percent: u32) -> Result<u32, String> {
    let fail = || "Impossible de modifier la mise à l’échelle".to_string();
    let info = dpi_info(source).ok_or_else(fail)?;
    let rel = dpi_relative(info.min_rel, info.max_rel, percent).ok_or_else(fail)?;
    if rel != info.cur_rel {
        let req = DpiSet {
            header: info_header::<DpiSet>(DISPLAYCONFIG_DEVICE_INFO_TYPE(-4), source),
            rel,
        };
        if unsafe { DisplayConfigSetDeviceInfo(&req.header) } != 0 {
            return Err(fail());
        }
    }
    dpi_step(info.min_rel, rel).ok_or_else(fail)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn monitor(path: &str, target: Key) -> Monitor {
        Monitor {
            device_path: path.to_string(),
            name: path.to_string(),
            target,
            source: None,
            gdi_name: None,
            x: 0,
            y: 0,
        }
    }

    fn path(source: Key, target: Key, active: bool, idx: (u32, u32)) -> DISPLAYCONFIG_PATH_INFO {
        let mut p = DISPLAYCONFIG_PATH_INFO::default();
        p.sourceInfo.adapterId = luid(source);
        p.sourceInfo.id = source.2;
        p.sourceInfo.Anonymous.modeInfoIdx = idx.0;
        p.targetInfo.adapterId = luid(target);
        p.targetInfo.id = target.2;
        p.targetInfo.Anonymous.modeInfoIdx = idx.1;
        p.flags = active as u32;
        p
    }

    fn source_mode(source: Key, x: i32, y: i32, w: u32, h: u32) -> DISPLAYCONFIG_MODE_INFO {
        let mut s = DISPLAYCONFIG_SOURCE_MODE {
            width: w,
            height: h,
            ..Default::default()
        };
        s.position.x = x;
        s.position.y = y;
        let mut m = DISPLAYCONFIG_MODE_INFO {
            infoType: DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE,
            id: source.2,
            adapterId: luid(source),
            ..Default::default()
        };
        m.Anonymous.sourceMode = s;
        m
    }

    fn target_mode(target: Key) -> DISPLAYCONFIG_MODE_INFO {
        DISPLAYCONFIG_MODE_INFO {
            infoType: DISPLAYCONFIG_MODE_INFO_TYPE_TARGET,
            id: target.2,
            adapterId: luid(target),
            ..Default::default()
        }
    }

    const LG: &str = r"\\?\DISPLAY#GSM1#a&UID260#{x}";
    const M27: &str = r"\\?\DISPLAY#GBT2#a&UID264#{x}";

    /// LG primary (2560x1440) with the M27Q on its left.
    fn desk() -> SavedLayout {
        let modes = [
            target_mode((0, 1, 260)),
            source_mode((0, 1, 0), 0, 0, 2560, 1440),
            target_mode((0, 1, 264)),
            source_mode((0, 1, 1), -1920, 100, 1920, 1080),
        ];
        let saved = |p: &str, raw| SavedPath {
            device_path: p.to_string(),
            name: p.to_string(),
            raw: to_raw(&raw),
        };
        SavedLayout {
            paths: vec![
                saved(LG, path((0, 1, 0), (0, 1, 260), true, (1, 0))),
                saved(M27, path((0, 1, 1), (0, 1, 264), true, (3, 2))),
            ],
            modes: modes.iter().map(to_raw).collect(),
        }
    }

    #[test]
    fn tv_path_targets_the_tv_and_not_the_first_screen_sharing_the_gdi_name() {
        // Real case: free source 2 (\\.\DISPLAY3) is routable to LG, M27Q and the TV, LG first.
        let (lg, m27, tv) = ((0, 1, 260), (0, 1, 264), (0, 1, 268));
        let all = [
            path((0, 1, 0), lg, true, (0, 0)),
            path((0, 1, 1), m27, true, (0, 0)),
            path((0, 1, 2), lg, false, (0, 0)),
            path((0, 1, 2), m27, false, (0, 0)),
            path((0, 1, 0), tv, false, (0, 0)),
            path((0, 1, 2), tv, false, (0, 0)),
        ];
        let p = pick_path(&all, tv).expect("tv path");
        assert_eq!(p.targetInfo.id, 268);
        assert_eq!(p.sourceInfo.id, 2, "must use a source no desk screen is using");
        assert_eq!(pick_path(&all, lg).unwrap().sourceInfo.id, 0);
    }

    #[test]
    fn layout_survives_json_and_a_reboot_that_changes_ids() {
        let json = serde_json::to_string(&desk()).unwrap();
        let saved: SavedLayout = serde_json::from_str(&json).unwrap();
        let now = [monitor(LG, (0, 77, 300)), monitor(M27, (0, 77, 304))];
        let cfg = saved.rebuild(&now);
        assert_eq!(
            cfg.layout(),
            vec![
                ((0, 77, 300), 0, 0, 2560, 1440),
                ((0, 77, 304), -1920, 100, 1920, 1080)
            ]
        );
        assert!(cfg.modes.iter().all(|m| m.adapterId.LowPart == 77));
        assert_eq!(cfg.paths[0].sourceInfo.adapterId.LowPart, 77);
    }

    #[test]
    fn missing_primary_moves_the_origin_to_a_remaining_screen() {
        let now = [monitor(M27, (0, 1, 264))];
        let saved = desk();
        assert_eq!(saved.missing(&now), vec![LG.to_string()]);
        let cfg = saved.rebuild(&now);
        assert_eq!(cfg.layout(), vec![((0, 1, 264), 0, 0, 1920, 1080)]);
        assert_eq!(cfg.modes.len(), 2, "modes of the missing screen must be dropped");
    }

    #[test]
    fn finds_a_screen_moved_to_another_port_only_when_unambiguous() {
        let moved = r"\\?\DISPLAY#GSM1#b&UID999#{x}";
        let one = [monitor(moved, (0, 1, 1)), monitor(M27, (0, 1, 2))];
        assert_eq!(find_monitor(&one, LG).unwrap().target, (0, 1, 1));
        let two = [
            monitor(moved, (0, 1, 1)),
            monitor(r"\\?\DISPLAY#GSM1#c&UID998#{x}", (0, 1, 2)),
        ];
        assert!(find_monitor(&two, LG).is_none());
    }

    #[test]
    fn picks_closest_supported_refresh_rate() {
        let modes = [(3840, 2160, 60), (3840, 2160, 120), (1920, 1080, 144)];
        assert_eq!(pick_mode(&modes, (3840, 2160), 144), Some((3840, 2160, 120)));
        assert_eq!(pick_mode(&modes, (3840, 2160), 60), Some((3840, 2160, 60)));
        assert_eq!(pick_mode(&modes, (3840, 2160), 30), Some((3840, 2160, 60)));
        assert_eq!(pick_mode(&modes, (2560, 1440), 60), None);
    }

    #[test]
    fn converts_dpi_steps() {
        // Recommended = 150 % (two steps above 100 %), currently 125 %.
        assert_eq!(dpi_step(-2, -1), Some(125));
        assert_eq!(dpi_relative(-2, 3, 150), Some(0));
        assert_eq!(dpi_relative(-2, 1, 225), Some(1));
        assert_eq!(dpi_relative(-2, 1, 130), None);
    }

    /// Runs on the real machine but only *validates* (SDC_VALIDATE): nothing is ever applied.
    #[test]
    #[ignore = "needs real monitors; read-only"]
    fn real_hardware_dry_run() {
        let monitors = list_monitors().unwrap();
        for m in &monitors {
            println!(
                "{} active={} gdi={:?} preferred={:?} hdr={:?} dpi={:?} {}",
                m.display_name(),
                m.is_active(),
                m.gdi_name,
                preferred_mode(m.target),
                hdr_enabled(m.target),
                m.source.and_then(dpi_percent),
                m.device_path
            );
            for only in [true, false] {
                if m.is_active() && !only {
                    continue;
                }
                let cfg = config_with_target(m.target, only).unwrap();
                println!("  only={only}: {:?}", set_config(&cfg, SDC_VALIDATE));
            }
        }
        let saved = capture_layout().unwrap();
        let cfg = saved.rebuild(&monitors);
        assert_eq!(cfg.layout(), active_config().unwrap().layout());
        assert!(saved.same_screens_active(&monitors));
        set_config(&cfg, SDC_VALIDATE).unwrap();
        println!("restore layout valid: {:?}", cfg.layout());
    }
}
