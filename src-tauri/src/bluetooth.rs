//! Native Windows Bluetooth device listing, pairing, and reconnection for Vesper's Control Center.
//!
//! Uses Win32 Bluetooth APIs for fast radio/device discovery and clean disconnection, and WinRT
//! `DeviceInformation.Pairing` for silent "Just Works" pairing of headsets and controllers without
//! leaving Vesper's 10-foot interface.

use serde::Serialize;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct BluetoothDeviceItem {
    /// Formatted MAC address (`AA:BB:CC:DD:EE:FF`).
    pub address: String,
    pub name: String,
    /// `"audio"` | `"gamepad"` | `"other"`
    pub kind: String,
    pub connected: bool,
    pub paired: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct BluetoothSnapshot {
    pub available: bool,
    pub devices: Vec<BluetoothDeviceItem>,
}

/// Formats a 48-bit Bluetooth address (`u64`) as `AA:BB:CC:DD:EE:FF`.
pub fn format_bt_address(addr: u64) -> String {
    let bytes = addr.to_be_bytes();
    format!(
        "{:02X}:{:02X}:{:02X}:{:02X}:{:02X}:{:02X}",
        bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7]
    )
}

/// Parses `AA:BB:CC:DD:EE:FF` or `aabbccddeeff` into a 48-bit Bluetooth address (`u64`).
pub fn parse_bt_address(text: &str) -> Result<u64, String> {
    let hex: String = text.chars().filter(|c| c.is_ascii_hexdigit()).collect();
    if hex.len() != 12 {
        return Err(crate::lang::technical(format!("Adresse Bluetooth invalide : {text}")));
    }
    u64::from_str_radix(&hex, 16).map_err(|_| crate::lang::technical(format!("Adresse Bluetooth invalide : {text}")))
}

/// Classifies a Bluetooth device using its Class of Device (CoD) and friendly name.
pub fn classify_device(cod: u32, name: &str) -> &'static str {
    let major = (cod >> 8) & 0x1F;
    let minor = (cod >> 2) & 0x3F;
    let low = name.to_ascii_lowercase();

    // Name heuristics catch BLE/modern headsets & controllers with generic CoD
    if [
        "dualsense",
        "dualshock",
        "wireless controller",
        "xbox",
        "pro controller",
        "joy-con",
        "8bitdo",
        "gamepad",
        "stadia",
        "luna controller",
    ]
    .iter()
    .any(|kw| low.contains(kw))
    {
        return "gamepad";
    }

    if [
        "airpods",
        "wh-1000",
        "wf-1000",
        "buds",
        "headset",
        "headphone",
        "casque",
        "earbuds",
        "beats",
        "bose",
        "jbl",
        "sennheiser",
        "marshall",
        "steelseries",
        "arctis",
        "pulse 3d",
        "pulse elite",
        "soundbar",
        "speaker",
        "enceinte",
        "audio",
    ]
    .iter()
    .any(|kw| low.contains(kw))
    {
        return "audio";
    }

    match major {
        // Audio/Video (headphones, headsets, speakers, hi-fi)
        0x04 => "audio",
        // Peripheral: minor bits 0x01 = Joystick, 0x02 = Gamepad
        0x05 if matches!(minor & 0x0F, 0x01 | 0x02) => "gamepad",
        _ => "other",
    }
}

fn kind_priority(kind: &str) -> u8 {
    match kind {
        "audio" => 0,
        "gamepad" => 1,
        _ => 2,
    }
}

pub fn sort_devices(devices: &mut [BluetoothDeviceItem]) {
    devices.sort_by(|a, b| {
        b.connected
            .cmp(&a.connected)
            .then_with(|| kind_priority(&a.kind).cmp(&kind_priority(&b.kind)))
            .then_with(|| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()))
    });
}

#[cfg(windows)]
mod win_impl {
    use super::*;
    use crate::{bluetooth_le, logs};
    use std::ffi::c_void;
    use windows::core::GUID;
    use windows::Devices::Bluetooth::BluetoothDevice;
    use windows::Devices::Enumeration::{DeviceInformation, DevicePairingResultStatus};
    use windows::Win32::Devices::Bluetooth::{
        BluetoothFindDeviceClose, BluetoothFindFirstDevice, BluetoothFindFirstRadio,
        BluetoothFindNextDevice, BluetoothFindRadioClose, BluetoothRemoveDevice,
        BluetoothSetServiceState, BLUETOOTH_ADDRESS, BLUETOOTH_ADDRESS_0, BLUETOOTH_DEVICE_INFO,
        BLUETOOTH_DEVICE_SEARCH_PARAMS, BLUETOOTH_FIND_RADIO_PARAMS, BLUETOOTH_SERVICE_DISABLE,
        BLUETOOTH_SERVICE_ENABLE,
    };

    const fn bt_base_uuid(uuid16: u16) -> GUID {
        GUID::from_values(
            uuid16 as u32,
            0x0000,
            0x1000,
            [0x80, 0x00, 0x00, 0x80, 0x5F, 0x9B, 0x34, 0xFB],
        )
    }

    const AUDIO_SINK_UUID: GUID = bt_base_uuid(0x110B);
    const AV_REMOTE_CONTROL_UUID: GUID = bt_base_uuid(0x110E);
    const HANDSFREE_UUID: GUID = bt_base_uuid(0x111E);
    const HID_UUID: GUID = bt_base_uuid(0x1124);
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::System::IO::DeviceIoControl;

    const IOCTL_BTH_DISCONNECT_DEVICE: u32 = 0x0041_000C;
    /// As long as the older search
    const LE_SCAN: std::time::Duration = std::time::Duration::from_millis(3800);

    struct RadioHandle(HANDLE);

    impl Drop for RadioHandle {
        fn drop(&mut self) {
            if !self.0.is_invalid() {
                unsafe {
                    let _ = CloseHandle(self.0);
                }
            }
        }
    }

    fn open_first_radio() -> Option<RadioHandle> {
        let params = BLUETOOTH_FIND_RADIO_PARAMS {
            dwSize: std::mem::size_of::<BLUETOOTH_FIND_RADIO_PARAMS>() as u32,
        };
        let mut radio = HANDLE::default();
        unsafe {
            let search = BluetoothFindFirstRadio(&params, &mut radio).ok()?;
            let _ = BluetoothFindRadioClose(search);
        }
        if radio.is_invalid() {
            None
        } else {
            Some(RadioHandle(radio))
        }
    }

    fn decode_name(raw: &[u16]) -> String {
        let end = raw.iter().position(|&c| c == 0).unwrap_or(raw.len());
        String::from_utf16_lossy(&raw[..end]).trim().to_string()
    }

    fn find_devices(inquiry: bool) -> Result<BluetoothSnapshot, String> {
        let Some(radio) = open_first_radio() else {
            return Ok(BluetoothSnapshot {
                available: false,
                devices: Vec::new(),
            });
        };

        let mut params = BLUETOOTH_DEVICE_SEARCH_PARAMS {
            dwSize: std::mem::size_of::<BLUETOOTH_DEVICE_SEARCH_PARAMS>() as u32,
            fReturnAuthenticated: (!inquiry).into(),
            fReturnRemembered: (!inquiry).into(),
            fReturnUnknown: inquiry.into(),
            fReturnConnected: (!inquiry).into(),
            fIssueInquiry: inquiry.into(),
            cTimeoutMultiplier: if inquiry { 3 } else { 0 },
            hRadio: radio.0,
        };

        let mut info = BLUETOOTH_DEVICE_INFO {
            dwSize: std::mem::size_of::<BLUETOOTH_DEVICE_INFO>() as u32,
            ..Default::default()
        };

        let mut devices = Vec::new();
        unsafe {
            if let Ok(search) = BluetoothFindFirstDevice(&mut params, &mut info) {
                loop {
                    let addr = info.Address.Anonymous.ullLong;
                    let raw_name = decode_name(&info.szName);
                    let paired = info.fAuthenticated.as_bool() || info.fRemembered.as_bool();
                    let connected = info.fConnected.as_bool();
                    let formatted = format_bt_address(addr);
                    let name = if raw_name.is_empty() {
                        tr!("Appareil {address}", address = formatted)
                    } else {
                        raw_name
                    };
                    let kind = classify_device(info.ulClassofDevice, &name).to_string();

                    // During a scan, only surface unpaired nearby devices
                    if !inquiry || !paired {
                        devices.push(BluetoothDeviceItem {
                            address: formatted,
                            name,
                            kind,
                            connected,
                            paired,
                        });
                    }

                    info = BLUETOOTH_DEVICE_INFO {
                        dwSize: std::mem::size_of::<BLUETOOTH_DEVICE_INFO>() as u32,
                        ..Default::default()
                    };
                    if BluetoothFindNextDevice(search, &mut info).is_err() {
                        break;
                    }
                }
                let _ = BluetoothFindDeviceClose(search);
            }
        }

        sort_devices(&mut devices);
        Ok(BluetoothSnapshot {
            available: true,
            devices,
        })
    }

    /// Without radio, the Low Energy side has nothing to say either
    fn with_le(snapshot: BluetoothSnapshot, le: Vec<BluetoothDeviceItem>) -> BluetoothSnapshot {
        if !snapshot.available {
            return snapshot;
        }
        bluetooth_le::leave_to_classic(&snapshot.devices);
        let mut devices = bluetooth_le::merge(snapshot.devices, le);
        sort_devices(&mut devices);
        BluetoothSnapshot { available: true, devices }
    }

    pub fn list_paired() -> Result<BluetoothSnapshot, String> {
        Ok(with_le(find_devices(false)?, bluetooth_le::paired()))
    }

    /// Both families at once: searching one after the other would double the wait
    pub fn scan_nearby() -> Result<BluetoothSnapshot, String> {
        let le = std::thread::spawn(|| bluetooth_le::scan(LE_SCAN));
        let classic = find_devices(true);
        let le = le.join().unwrap_or_default();
        Ok(with_le(classic?, le))
    }

    fn device_info_for(addr: u64) -> BLUETOOTH_DEVICE_INFO {
        BLUETOOTH_DEVICE_INFO {
            dwSize: std::mem::size_of::<BLUETOOTH_DEVICE_INFO>() as u32,
            Address: BLUETOOTH_ADDRESS {
                Anonymous: BLUETOOTH_ADDRESS_0 { ullLong: addr },
            },
            ..Default::default()
        }
    }

    fn service_uuids_for_kind(kind: &str) -> &'static [GUID] {
        match kind {
            "gamepad" => &[HID_UUID],
            _ => &[
                AUDIO_SINK_UUID,
                HANDSFREE_UUID,
                AV_REMOTE_CONTROL_UUID,
                HID_UUID,
            ],
        }
    }

    pub fn connect_device(address: &str, kind_hint: Option<&str>) -> Result<String, String> {
        let addr = parse_bt_address(address)?;
        let radio = open_first_radio()
            .ok_or_else(|| tr!("Aucun adaptateur Bluetooth actif sur ce PC."))?;
        if bluetooth_le::is_known(address) {
            return Ok(bluetooth_le::wake_up());
        }
        let mut info = device_info_for(addr);
        let kind = kind_hint.unwrap_or("audio");

        let mut any_ok = false;
        for uuid in service_uuids_for_kind(kind) {
            unsafe {
                // Re-enabling an already enabled service prompts Windows to reconnect audio/HID profiles.
                let _ = BluetoothSetServiceState(
                    Some(radio.0),
                    &mut info,
                    uuid,
                    BLUETOOTH_SERVICE_DISABLE,
                );
                if BluetoothSetServiceState(
                    Some(radio.0),
                    &mut info,
                    uuid,
                    BLUETOOTH_SERVICE_ENABLE,
                ) == 0
                {
                    any_ok = true;
                }
            }
        }

        // Also touch the WinRT BluetoothDevice object so Windows refreshes its connection state.
        if let Ok(op) = BluetoothDevice::FromBluetoothAddressAsync(addr) {
            if let Ok(dev) = op.join() {
                if dev.Name().is_ok() {
                    any_ok = true;
                }
            }
        }

        if any_ok {
            logs::info(format!("Bluetooth : connexion demandée pour {address}"));
            Ok(tr!("Connexion demandée."))
        } else {
            Err(tr!("Impossible de contacter cet appareil. Vérifiez qu’il est allumé et à portée."))
        }
    }

    pub fn disconnect_device(address: &str) -> Result<String, String> {
        let addr = parse_bt_address(address)?;
        let radio = open_first_radio()
            .ok_or_else(|| tr!("Aucun adaptateur Bluetooth actif sur ce PC."))?;
        let mut returned = 0u32;
        let ok = unsafe {
            DeviceIoControl(
                radio.0,
                IOCTL_BTH_DISCONNECT_DEVICE,
                Some(&addr as *const u64 as *const c_void),
                std::mem::size_of::<u64>() as u32,
                None,
                0,
                Some(&mut returned),
                None,
            )
            .is_ok()
        };
        if ok {
            logs::info(format!("Bluetooth : déconnexion de {address}"));
            Ok(tr!("Appareil déconnecté."))
        } else {
            Err(if bluetooth_le::is_known(address) {
                tr!("Éteignez cet appareil pour le déconnecter.")
            } else {
                tr!("Impossible de déconnecter cet appareil.")
            })
        }
    }

    pub fn pair_device(address: &str) -> Result<String, String> {
        let addr = parse_bt_address(address)?;
        if bluetooth_le::is_known(address) {
            return bluetooth_le::pair(address);
        }
        let selector = BluetoothDevice::GetDeviceSelectorFromBluetoothAddress(addr)
            .map_err(|e| crate::lang::technical(format!("Sélecteur Bluetooth indisponible : {e}")))?;
        let found = DeviceInformation::FindAllAsyncAqsFilter(&selector)
            .map_err(|e| crate::lang::logged(e, tr!("Appareil hors de portée ou plus en mode appairage. Relancez la recherche.")))?
            .join()
            .map_err(|e| crate::lang::logged(e, tr!("Appareil hors de portée ou plus en mode appairage. Relancez la recherche.")))?;

        let info = found.GetAt(0).map_err(|_| {
            tr!("Appareil hors de portée ou plus en mode appairage. Relancez la recherche.")
        })?;
        let pairing = info
            .Pairing()
            .map_err(|e| crate::lang::logged(e, tr!("Échec de l’appairage Bluetooth. Réessayez.")))?;

        if pairing.IsPaired().unwrap_or(false) {
            let _ = connect_device(address, None);
            return Ok(tr!("Appareil déjà appairé — connexion demandée."));
        }

        let result = pairing
            .PairAsync()
            .map_err(|e| crate::lang::logged(e, tr!("Échec de l’appairage Bluetooth. Réessayez.")))?
            .join()
            .map_err(|e| crate::lang::logged(e, tr!("Échec de l’appairage Bluetooth. Réessayez.")))?;

        let status = result
            .Status()
            .unwrap_or(DevicePairingResultStatus::Failed);

        match status {
            DevicePairingResultStatus::Paired | DevicePairingResultStatus::AlreadyPaired => {
                logs::info(format!("Bluetooth : appairage réussi pour {address}"));
                let _ = connect_device(address, None);
                Ok(tr!("Appareil appairé et connecté."))
            }
            DevicePairingResultStatus::AuthenticationTimeout => {
                Err(tr!("Délai dépassé : vérifiez que l’appareil est bien en mode appairage."))
            }
            DevicePairingResultStatus::RejectedByHandler
            | DevicePairingResultStatus::AuthenticationFailure => {
                Err(tr!("Appairage refusé par l’appareil. Réessayez en mode appairage."))
            }
            _ => Err(tr!("Échec de l’appairage Bluetooth. Réessayez.")),
        }
    }

    pub fn remove_device(address: &str) -> Result<String, String> {
        let addr = parse_bt_address(address)?;
        if bluetooth_le::is_known(address) {
            return bluetooth_le::unpair(address);
        }
        let bt_addr = BLUETOOTH_ADDRESS {
            Anonymous: BLUETOOTH_ADDRESS_0 { ullLong: addr },
        };
        let code = unsafe { BluetoothRemoveDevice(&bt_addr) };
        if code == 0 {
            logs::info(format!("Bluetooth : appareil oublié ({address})"));
            Ok(tr!("Appareil oublié."))
        } else {
            Err(tr!("Impossible d’oublier cet appareil Bluetooth."))
        }
    }
}

#[cfg(not(windows))]
mod win_impl {
    use super::*;

    pub fn list_paired() -> Result<BluetoothSnapshot, String> {
        Ok(BluetoothSnapshot {
            available: false,
            devices: Vec::new(),
        })
    }

    pub fn scan_nearby() -> Result<BluetoothSnapshot, String> {
        list_paired()
    }

    pub fn connect_device(_address: &str, _kind_hint: Option<&str>) -> Result<String, String> {
        Err("Bluetooth disponible sous Windows uniquement.".to_string())
    }

    pub fn disconnect_device(_address: &str) -> Result<String, String> {
        Err("Bluetooth disponible sous Windows uniquement.".to_string())
    }

    pub fn pair_device(_address: &str) -> Result<String, String> {
        Err("Bluetooth disponible sous Windows uniquement.".to_string())
    }

    pub fn remove_device(_address: &str) -> Result<String, String> {
        Err("Bluetooth disponible sous Windows uniquement.".to_string())
    }
}

pub use win_impl::{
    connect_device, disconnect_device, list_paired, pair_device, remove_device, scan_nearby,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_and_parses_bt_addresses() {
        let addr = parse_bt_address("D4:2F:4B:9C:FC:61").expect("valid mac");
        assert_eq!(addr, 0xD42F_4B9C_FC61);
        assert_eq!(format_bt_address(addr), "D4:2F:4B:9C:FC:61");
        assert_eq!(parse_bt_address("d42f4b9cfc61").unwrap(), addr);
        assert!(parse_bt_address("not-a-mac").is_err());
    }

    #[test]
    fn classifies_audio_gamepad_and_other_devices() {
        assert_eq!(classify_device(0x240404, "WH-1000XM5"), "audio");
        assert_eq!(classify_device(0, "AirPods Pro"), "audio");
        assert_eq!(classify_device(0x002508, "Wireless Controller"), "gamepad");
        assert_eq!(classify_device(0, "Xbox Wireless Controller"), "gamepad");
        assert_eq!(classify_device(0x002504, "Manette générique"), "gamepad");
        assert_eq!(classify_device(0x000100, "Clavier salon"), "other");
    }

    #[test]
    fn sorts_connected_then_audio_then_gamepad_then_name() {
        let mut items = vec![
            BluetoothDeviceItem {
                address: "00:00:00:00:00:01".into(),
                name: "Clavier".into(),
                kind: "other".into(),
                connected: false,
                paired: true,
            },
            BluetoothDeviceItem {
                address: "00:00:00:00:00:02".into(),
                name: "DualSense".into(),
                kind: "gamepad".into(),
                connected: true,
                paired: true,
            },
            BluetoothDeviceItem {
                address: "00:00:00:00:00:03".into(),
                name: "Sony WH-1000XM5".into(),
                kind: "audio".into(),
                connected: false,
                paired: true,
            },
        ];
        sort_devices(&mut items);
        assert_eq!(items[0].name, "DualSense");
        assert_eq!(items[1].name, "Sony WH-1000XM5");
        assert_eq!(items[2].name, "Clavier");
    }
}
