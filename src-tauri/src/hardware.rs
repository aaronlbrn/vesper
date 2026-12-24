use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::{LazyLock, Mutex};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DisplayInfo {
    /// Monitor device path: the only identifier that always designates the same screen
    pub id: String,
    /// Current GDI name, or a free one while the screen is off. Informative only.
    pub gdi_name: String,
    pub name: String,
    pub label: String,
    pub is_primary: bool,
    pub is_active: bool,
    pub current_width: u32,
    pub current_height: u32,
    pub current_hz: u32,
    pub resolutions: Vec<String>,
    pub refresh_rates: Vec<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioOutputInfo {
    pub id: String,
    pub name: String,
    pub is_default: bool,
    pub is_unplugged: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HardwareSnapshot {
    pub displays: Vec<DisplayInfo>,
    pub audio_outputs: Vec<AudioOutputInfo>,
    pub xinput_controllers: u32,
}

pub fn probe_hardware() -> HardwareSnapshot {
    HardwareSnapshot {
        displays: list_displays(),
        audio_outputs: list_audio_outputs(),
        xinput_controllers: count_xinput_controllers(),
    }
}

/// `(device path, name)` of the screen that older versions stored under this GDI name.
pub fn find_display_by_gdi_name(gdi_name: &str) -> Option<(String, String)> {
    list_displays()
        .into_iter()
        .find(|d| d.gdi_name.eq_ignore_ascii_case(gdi_name))
        .map(|d| (d.id, d.name))
}

#[cfg(windows)]
#[derive(Debug, Clone)]
struct CcdMonitorTarget {
    device_path: String,
    target: crate::displays::Key,
    gdi_device_name: String,
    friendly_name: String,
    is_active: bool,
    is_virtual: bool,
}

/// Queries Windows CCD (`QDC_ALL_PATHS`) and deduplicates by unique physical/virtual target `(adapterId, targetId)`.
/// This matches the exact list of monitors shown in Windows Display Settings (including disconnected & virtual displays, excluding empty GPU ports).
#[cfg(windows)]
fn query_ccd_unique_monitors() -> Vec<CcdMonitorTarget> {
    use windows::Win32::Devices::Display::{
        DisplayConfigGetDeviceInfo, GetDisplayConfigBufferSizes, QueryDisplayConfig,
        DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME, DISPLAYCONFIG_DEVICE_INFO_HEADER,
        DISPLAYCONFIG_MODE_INFO, DISPLAYCONFIG_OUTPUT_TECHNOLOGY_INDIRECT_WIRED,
        DISPLAYCONFIG_PATH_INFO, DISPLAYCONFIG_TARGET_DEVICE_NAME, QDC_ALL_PATHS,
    };
    use windows::Win32::Foundation::ERROR_SUCCESS;

    const DISPLAYCONFIG_PATH_ACTIVE_FLAG: u32 = 0x0000_0001;

    let mut by_target: HashMap<(i32, u32, u32), CcdMonitorTarget> = HashMap::new();
    let mut order: Vec<(i32, u32, u32)> = Vec::new();
    let mut active_gdi_names: HashSet<String> = HashSet::new();

    unsafe {
        let mut path_count = 0u32;
        let mut mode_count = 0u32;
        if GetDisplayConfigBufferSizes(QDC_ALL_PATHS, &mut path_count, &mut mode_count)
            != ERROR_SUCCESS
        {
            return Vec::new();
        }
        let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); path_count as usize];
        let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); mode_count as usize];
        if QueryDisplayConfig(
            QDC_ALL_PATHS,
            &mut path_count,
            paths.as_mut_ptr(),
            &mut mode_count,
            modes.as_mut_ptr(),
            None,
        ) != ERROR_SUCCESS
        {
            return Vec::new();
        }

        // Pass 1: collect all active GDI source names first
        for path in &paths[..path_count as usize] {
            if !path.targetInfo.targetAvailable.as_bool() {
                continue;
            }
            if (path.flags & DISPLAYCONFIG_PATH_ACTIVE_FLAG) != 0 {
                if let Some(gdi) = get_source_gdi_name(path.sourceInfo.adapterId, path.sourceInfo.id)
                {
                    active_gdi_names.insert(gdi.to_ascii_uppercase());
                }
            }
        }

        // Pass 2: deduplicate each available target (active OR disconnected/virtual)
        for path in &paths[..path_count as usize] {
            if !path.targetInfo.targetAvailable.as_bool() {
                continue;
            }

            let target_key = (
                path.targetInfo.adapterId.HighPart,
                path.targetInfo.adapterId.LowPart,
                path.targetInfo.id,
            );
            let is_active = (path.flags & DISPLAYCONFIG_PATH_ACTIVE_FLAG) != 0;

            let Some(gdi_name) = get_source_gdi_name(path.sourceInfo.adapterId, path.sourceInfo.id)
            else {
                continue;
            };

            // For a disconnected target, avoid borrowing a GDI source name already owned by an active display
            if !is_active && active_gdi_names.contains(&gdi_name.to_ascii_uppercase()) {
                if by_target.contains_key(&target_key) {
                    continue;
                }
            }

            let mut tgt_name = DISPLAYCONFIG_TARGET_DEVICE_NAME {
                header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                    r#type: DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
                    size: std::mem::size_of::<DISPLAYCONFIG_TARGET_DEVICE_NAME>() as u32,
                    adapterId: path.targetInfo.adapterId,
                    id: path.targetInfo.id,
                },
                ..Default::default()
            };

            let known = DisplayConfigGetDeviceInfo(&mut tgt_name.header) == 0;
            let device_path = utf16_z_to_string(&tgt_name.monitorDevicePath);
            if !known || device_path.is_empty() {
                continue;
            }
            let (friendly, is_virtual) = {
                let name = utf16_z_to_string(&tgt_name.monitorFriendlyDeviceName);
                let virt = tgt_name.outputTechnology == DISPLAYCONFIG_OUTPUT_TECHNOLOGY_INDIRECT_WIRED
                    || name.to_ascii_lowercase().contains("virtual")
                    || name.to_ascii_lowercase().contains("idd")
                    || name.to_ascii_lowercase().contains("sudo");
                (name, virt)
            };

            let candidate = CcdMonitorTarget {
                device_path,
                target: target_key,
                gdi_device_name: gdi_name,
                friendly_name: friendly,
                is_active,
                is_virtual,
            };

            match by_target.get(&target_key) {
                None => {
                    order.push(target_key);
                    by_target.insert(target_key, candidate);
                }
                Some(existing) => {
                    let existing_conflicts = !existing.is_active
                        && active_gdi_names.contains(&existing.gdi_device_name.to_ascii_uppercase());
                    let cand_conflicts = !candidate.is_active
                        && active_gdi_names.contains(&candidate.gdi_device_name.to_ascii_uppercase());

                    let should_replace = (!existing.is_active && candidate.is_active)
                        || (existing_conflicts && !cand_conflicts)
                        || (existing.friendly_name.is_empty() && !candidate.friendly_name.is_empty());
                    if should_replace {
                        by_target.insert(target_key, candidate);
                    }
                }
            }
        }
    }

    order
        .into_iter()
        .filter_map(|k| by_target.remove(&k))
        .collect()
}

#[cfg(windows)]
unsafe fn get_source_gdi_name(
    adapter_id: windows::Win32::Foundation::LUID,
    source_id: u32,
) -> Option<String> {
    use windows::Win32::Devices::Display::{
        DisplayConfigGetDeviceInfo, DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
        DISPLAYCONFIG_DEVICE_INFO_HEADER, DISPLAYCONFIG_SOURCE_DEVICE_NAME,
    };

    let mut src_name = DISPLAYCONFIG_SOURCE_DEVICE_NAME {
        header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
            r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
            size: std::mem::size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32,
            adapterId: adapter_id,
            id: source_id,
        },
        ..Default::default()
    };
    if DisplayConfigGetDeviceInfo(&mut src_name.header) != 0 {
        return None;
    }
    let name = utf16_z_to_string(&src_name.viewGdiDeviceName);
    if name.is_empty() { None } else { Some(name) }
}

#[derive(Debug, Clone, Default, PartialEq)]
struct ModeList {
    res_pairs: BTreeSet<(u32, u32)>,
    hz_set: BTreeSet<u32>,
}

static KNOWN_MODES: LazyLock<Mutex<HashMap<String, ModeList>>> = LazyLock::new(Default::default);

/// Asking Windows for the modes of a screen that is off freezes the picture of all the others for about half a
/// second: on the TV, the desk screens are off. Such a screen is asked only once, then remembered.
fn modes_of(
    known: &mut HashMap<String, ModeList>,
    device_path: &str,
    is_active: bool,
    read: impl FnOnce() -> ModeList,
) -> ModeList {
    if !is_active {
        if let Some(modes) = known.get(device_path) {
            return modes.clone();
        }
    }
    let modes = read();
    // Nothing read: Windows may answer next time
    if !modes.res_pairs.is_empty() {
        known.insert(device_path.to_string(), modes.clone());
    }
    modes
}

#[cfg(windows)]
fn read_modes(dev_name_w: &[u16]) -> ModeList {
    use windows::core::PCWSTR;
    use windows::Win32::Graphics::Gdi::{EnumDisplaySettingsW, DEVMODEW, ENUM_DISPLAY_SETTINGS_MODE};

    let mut modes = ModeList::default();
    for mode_idx in 0u32.. {
        let mut dm = DEVMODEW {
            dmSize: std::mem::size_of::<DEVMODEW>() as u16,
            ..Default::default()
        };
        let found = unsafe {
            EnumDisplaySettingsW(PCWSTR(dev_name_w.as_ptr()), ENUM_DISPLAY_SETTINGS_MODE(mode_idx), &mut dm)
        };
        if !found.as_bool() {
            break;
        }
        if dm.dmPelsWidth >= 1280 && dm.dmPelsHeight >= 720 {
            modes.res_pairs.insert((dm.dmPelsWidth, dm.dmPelsHeight));
        }
        if dm.dmDisplayFrequency >= 24 {
            modes.hz_set.insert(dm.dmDisplayFrequency);
        }
    }
    modes
}

#[cfg(windows)]
fn list_displays() -> Vec<DisplayInfo> {
    use windows::core::PCWSTR;
    use windows::Win32::Graphics::Gdi::{
        EnumDisplayDevicesW, EnumDisplaySettingsW, DEVMODEW, DISPLAY_DEVICEW,
        DISPLAY_DEVICE_PRIMARY_DEVICE, ENUM_CURRENT_SETTINGS, ENUM_REGISTRY_SETTINGS,
    };

    let ccd_monitors = query_ccd_unique_monitors();

    // Map primary flag from EnumDisplayDevicesW
    let mut primary_gdi = String::new();
    unsafe {
        let mut i = 0u32;
        loop {
            let mut dev = DISPLAY_DEVICEW {
                cb: std::mem::size_of::<DISPLAY_DEVICEW>() as u32,
                ..Default::default()
            };
            if !EnumDisplayDevicesW(PCWSTR::null(), i, &mut dev, 0).as_bool() {
                break;
            }
            i += 1;
            if (dev.StateFlags & DISPLAY_DEVICE_PRIMARY_DEVICE).0 != 0 {
                primary_gdi = utf16_z_to_string(&dev.DeviceName).to_ascii_uppercase();
                break;
            }
        }
    }

    let mut displays = Vec::new();
    for mon in ccd_monitors {
        let dev_name = mon.gdi_device_name;
        let is_primary = mon.is_active && dev_name.eq_ignore_ascii_case(&primary_gdi);
        let dev_name_w: Vec<u16> = dev_name.encode_utf16().chain(std::iter::once(0)).collect();

        let ModeList { mut res_pairs, mut hz_set } = {
            let mut known = KNOWN_MODES.lock().unwrap_or_else(|e| e.into_inner());
            modes_of(&mut known, &mon.device_path, mon.is_active, || read_modes(&dev_name_w))
        };

        unsafe {
            let mut cur_dm = DEVMODEW {
                dmSize: std::mem::size_of::<DEVMODEW>() as u16,
                ..Default::default()
            };
            let native = crate::displays::preferred_mode(mon.target);
            if let Some((w, h, hz)) = native {
                res_pairs.insert((w, h));
                hz_set.insert(hz);
            }
            // A sleeping screen only borrows this GDI name: its current mode is meaningless.
            let has_cur = mon.is_active && (EnumDisplaySettingsW(
                PCWSTR(dev_name_w.as_ptr()),
                ENUM_CURRENT_SETTINGS,
                &mut cur_dm,
            )
            .as_bool()
                || EnumDisplaySettingsW(
                    PCWSTR(dev_name_w.as_ptr()),
                    ENUM_REGISTRY_SETTINGS,
                    &mut cur_dm,
                )
                .as_bool());

            let (cur_w, cur_h, cur_hz) = if has_cur && cur_dm.dmPelsWidth > 0 {
                res_pairs.insert((cur_dm.dmPelsWidth, cur_dm.dmPelsHeight));
                if cur_dm.dmDisplayFrequency > 1 {
                    hz_set.insert(cur_dm.dmDisplayFrequency);
                }
                (
                    cur_dm.dmPelsWidth,
                    cur_dm.dmPelsHeight,
                    cur_dm.dmDisplayFrequency,
                )
            } else if let Some(native) = native {
                native
            } else {
                let best_res = res_pairs
                    .iter()
                    .max_by_key(|(w, h)| (*w as u64) * (*h as u64))
                    .copied()
                    .unwrap_or((3840, 2160));
                let best_hz = hz_set.iter().max().copied().unwrap_or(60);
                (best_res.0, best_res.1, best_hz)
            };

            let mut res_vec: Vec<(u32, u32)> = res_pairs.into_iter().collect();
            res_vec.sort_by(|a, b| (b.0 as u64 * b.1 as u64).cmp(&(a.0 as u64 * a.1 as u64)));
            let mut resolutions: Vec<String> = res_vec
                .into_iter()
                .take(8)
                .map(|(w, h)| format!("{w}x{h}"))
                .collect();
            if resolutions.is_empty() {
                resolutions = vec![
                    "3840x2160".to_string(),
                    "2560x1440".to_string(),
                    "1920x1080".to_string(),
                ];
            }

            let mut refresh_rates: Vec<u32> = hz_set.into_iter().collect();
            refresh_rates.sort_by(|a, b| b.cmp(a));
            if refresh_rates.is_empty() {
                refresh_rates = vec![120, 60, 30];
            }

            let number = displays.len() + 1;
            let base_name = if !mon.friendly_name.is_empty() {
                mon.friendly_name
            } else if mon.is_virtual {
                tr!("Écran Virtuel")
            } else {
                tr!("Moniteur {number}", number)
            };

            let suffix = if is_primary {
                tr!(" (Principal)")
            } else if !mon.is_active && mon.is_virtual {
                tr!(" (Virtuel · Déconnecté)")
            } else if !mon.is_active {
                tr!(" (Déconnecté)")
            } else if mon.is_virtual {
                tr!(" (Virtuel)")
            } else {
                String::new()
            };

            displays.push(DisplayInfo {
                id: mon.device_path,
                gdi_name: dev_name,
                label: tr!("Écran {number} — {name}", number, name = format!("{base_name}{suffix}")),
                name: base_name,
                is_primary,
                is_active: mon.is_active,
                current_width: cur_w,
                current_height: cur_h,
                current_hz: cur_hz,
                resolutions,
                refresh_rates,
            });
        }
    }

    // Sort active primary first, then other active screens, then disconnected/virtual screens
    displays.sort_by(|a, b| {
        b.is_primary
            .cmp(&a.is_primary)
            .then_with(|| b.is_active.cmp(&a.is_active))
    });
    for (idx, d) in displays.iter_mut().enumerate() {
        if let Some(rest) = d.label.split_once(" — ").map(|(_, r)| r.to_string()) {
            d.label = tr!("Écran {number} — {name}", number = idx + 1, name = rest);
        }
    }

    if displays.is_empty() {
        displays.push(DisplayInfo {
            id: "primary".to_string(),
            gdi_name: String::new(),
            name: tr!("Écran principal"),
            label: tr!("Écran principal"),
            is_primary: true,
            is_active: true,
            current_width: 1920,
            current_height: 1080,
            current_hz: 60,
            resolutions: vec![
                "3840x2160".to_string(),
                "2560x1440".to_string(),
                "1920x1080".to_string(),
            ],
            refresh_rates: vec![120, 60],
        });
    }

    displays
}

#[cfg(not(windows))]
fn list_displays() -> Vec<DisplayInfo> {
    Vec::new()
}

#[cfg(windows)]
fn list_audio_outputs() -> Vec<AudioOutputInfo> {
    use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
    use windows::Win32::Media::Audio::{
        eConsole, eRender, IMMDeviceEnumerator, MMDeviceEnumerator, DEVICE_STATE,
        DEVICE_STATE_ACTIVE, DEVICE_STATE_UNPLUGGED,
    };
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
        COINIT_MULTITHREADED, STGM_READ,
    };

    let mut outputs = Vec::new();
    unsafe {
        let hr = CoInitializeEx(None, COINIT_MULTITHREADED);
        let should_uninit = hr.is_ok();

        if let Ok(enumerator) =
            CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL)
        {
            let default_id = enumerator
                .GetDefaultAudioEndpoint(eRender, eConsole)
                .ok()
                .and_then(|d| d.GetId().ok())
                .map(|pw| {
                    let s = pw.to_string().unwrap_or_default();
                    CoTaskMemFree(Some(pw.0 as *const _));
                    s
                })
                .unwrap_or_default();

            let mask = DEVICE_STATE(DEVICE_STATE_ACTIVE.0 | DEVICE_STATE_UNPLUGGED.0);
            if let Ok(collection) = enumerator.EnumAudioEndpoints(eRender, mask) {
                let count = collection.GetCount().unwrap_or(0);
                for idx in 0..count {
                    let Ok(device) = collection.Item(idx) else {
                        continue;
                    };
                    let Ok(raw_id) = device.GetId() else {
                        continue;
                    };
                    let id = raw_id.to_string().unwrap_or_default();
                    CoTaskMemFree(Some(raw_id.0 as *const _));
                    if id.is_empty() {
                        continue;
                    }

                    let dev_state = device.GetState().unwrap_or(DEVICE_STATE_ACTIVE);
                    let is_unplugged = dev_state == DEVICE_STATE_UNPLUGGED;

                    let mut friendly = String::new();
                    if let Ok(store) = device.OpenPropertyStore(STGM_READ) {
                        if let Ok(prop) = store.GetValue(&PKEY_Device_FriendlyName) {
                            let s = prop.to_string();
                            if !s.trim().is_empty() {
                                friendly = s.trim().to_string();
                            }
                        }
                    }
                    if friendly.is_empty() {
                        friendly = tr!("Sortie audio {number}", number = idx + 1);
                    }
                    if is_unplugged {
                        friendly = tr!("{friendly} (Hors ligne)", friendly);
                    }

                    outputs.push(AudioOutputInfo {
                        is_default: id == default_id,
                        is_unplugged,
                        id,
                        name: friendly,
                    });
                }
            }
        }

        if should_uninit {
            CoUninitialize();
        }
    }

    // Active audio outputs first, then unplugged HDMI/TV outputs
    outputs.sort_by(|a, b| {
        b.is_default
            .cmp(&a.is_default)
            .then_with(|| a.is_unplugged.cmp(&b.is_unplugged))
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });

    if outputs.is_empty() {
        outputs.push(AudioOutputInfo {
            id: "default".to_string(),
            name: tr!("Sortie audio de Windows"),
            is_default: true,
            is_unplugged: false,
        });
    }
    outputs
}

#[cfg(not(windows))]
fn list_audio_outputs() -> Vec<AudioOutputInfo> {
    Vec::new()
}

#[cfg(windows)]
fn count_xinput_controllers() -> u32 {
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::UI::Input::XboxController::{XInputGetState, XINPUT_STATE};

    let mut connected = 0;
    for slot in 0..4 {
        let mut state = XINPUT_STATE::default();
        let code = unsafe { XInputGetState(slot, &mut state) };
        if code == ERROR_SUCCESS.0 {
            connected += 1;
        }
    }
    connected
}

#[cfg(not(windows))]
fn count_xinput_controllers() -> u32 {
    0
}

fn utf16_z_to_string(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end]).trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_screen_that_is_off_is_asked_for_its_modes_only_once() {
        let list = |hz: u32| ModeList { res_pairs: BTreeSet::from([(3840, 2160)]), hz_set: BTreeSet::from([hz]) };
        let mut known = HashMap::new();
        assert_eq!(modes_of(&mut known, "desk", false, ModeList::default), ModeList::default());
        assert_eq!(modes_of(&mut known, "desk", true, || list(170)), list(170));
        assert_eq!(modes_of(&mut known, "desk", false, || panic!("asked again")), list(170));
        assert_eq!(modes_of(&mut known, "desk", true, || list(60)), list(60));
        assert_eq!(modes_of(&mut known, "tv", false, || list(120)), list(120));
        assert_eq!(modes_of(&mut known, "tv", false, || panic!("asked again")), list(120));
    }


    #[test]
    fn lists_real_windows_displays_without_ghost_ports() {
        let list = list_displays();
        for d in &list {
            println!("DETECTED DISPLAY: id={} gdi={} active={} primary={} label={}", d.id, d.gdi_name, d.is_active, d.is_primary, d.label);
        }
        assert!(!list.is_empty());
        assert!(list.len() <= 8, "too many ghost displays detected: {}", list.len());
    }
}
