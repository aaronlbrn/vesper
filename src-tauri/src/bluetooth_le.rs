//! Bluetooth Low Energy, which `bluetooth.rs` alone would miss: recent Xbox controllers speak nothing else.
//!
//! Windows lists these devices through `DeviceInformation`, never through the older Win32 functions.

use crate::bluetooth::{classify_device, BluetoothDeviceItem};

/// What a device says it is ("appearance" in the Bluetooth standard), its name coming first.
fn classify_le(appearance: u16, name: &str) -> &'static str {
    match classify_device(0, name) {
        "other" => match appearance {
            0x03C3 | 0x03C4 => "gamepad",
            // Earbuds, headsets, headphones, speakers, sound bars
            0x0841..=0x0845 | 0x0941..=0x0943 => "audio",
            _ => "other",
        },
        known => known,
    }
}

/// The room is full of sensors, lamps and tags without a name: only what the user can recognise is kept.
fn nearby_item(address: &str, name: &str, appearance: u16) -> Option<BluetoothDeviceItem> {
    let name = name.trim();
    let address = crate::bluetooth::parse_bt_address(address).ok()?;
    (!name.is_empty()).then(|| BluetoothDeviceItem {
        address: crate::bluetooth::format_bt_address(address),
        name: name.to_string(),
        kind: classify_le(appearance, name).to_string(),
        connected: false,
        paired: false,
    })
}

/// A headset may answer on both sides: the older one, which Vesper can also connect, wins.
pub(crate) fn merge(classic: Vec<BluetoothDeviceItem>, le: Vec<BluetoothDeviceItem>) -> Vec<BluetoothDeviceItem> {
    let mut all = classic;
    for device in le {
        if !all.iter().any(|d| d.address == device.address) {
            all.push(device);
        }
    }
    all
}

#[cfg(windows)]
pub(crate) use native::{is_known, leave_to_classic, pair, paired, scan, unpair, wake_up};

#[cfg(windows)]
mod native {
    use super::*;
    use std::collections::HashMap;
    use std::sync::{Arc, LazyLock, Mutex, MutexGuard};
    use std::time::Duration;
    use windows::core::{Interface, HSTRING};
    use windows::Devices::Enumeration::{
        DeviceInformation, DeviceInformationCustomPairing, DeviceInformationKind, DeviceInformationUpdate,
        DevicePairingKinds, DevicePairingRequestedEventArgs, DevicePairingResultStatus, DeviceUnpairingResultStatus,
        DeviceWatcher,
    };
    use windows::Foundation::{IPropertyValue, TypedEventHandler};

    const PROTOCOL: &str = "System.Devices.Aep.ProtocolId:=\"{bb7bb05e-5972-42b5-94fc-76eaa7084d49}\"";
    const ADDRESS: &str = "System.Devices.Aep.DeviceAddress";
    const CONNECTED: &str = "System.Devices.Aep.IsConnected";
    const PAIRED: &str = "System.Devices.Aep.IsPaired";
    const APPEARANCE: &str = "System.Devices.Aep.Bluetooth.Le.Appearance";

    /// Address to Windows identifier, for every Low Energy device seen since Vesper started
    static SEEN: LazyLock<Mutex<HashMap<String, HSTRING>>> = LazyLock::new(Default::default);

    fn seen() -> MutexGuard<'static, HashMap<String, HSTRING>> {
        SEEN.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub(crate) fn is_known(address: &str) -> bool {
        seen().contains_key(address)
    }

    /// These ones also speak the older Bluetooth, which `bluetooth.rs` handles on its own
    pub(crate) fn leave_to_classic(devices: &[BluetoothDeviceItem]) {
        seen().retain(|address, _| !devices.iter().any(|d| d.address == *address));
    }

    fn property(info: &DeviceInformation, name: &str) -> Option<IPropertyValue> {
        info.Properties().ok()?.Lookup(&HSTRING::from(name)).ok()?.cast().ok()
    }

    fn wanted() -> windows_collections::IIterable<HSTRING> {
        [ADDRESS, CONNECTED, PAIRED, APPEARANCE].map(HSTRING::from).to_vec().into()
    }

    fn item(info: &DeviceInformation) -> Option<BluetoothDeviceItem> {
        let address = property(info, ADDRESS)?.GetString().ok()?.to_string();
        let name = info.Name().ok()?.to_string();
        let appearance = property(info, APPEARANCE).and_then(|v| v.GetUInt16().ok()).unwrap_or(0);
        let found = nearby_item(&address, &name, appearance)?;
        seen().insert(found.address.clone(), info.Id().ok()?);
        Some(found)
    }

    /// Already paired devices, connected or not.
    pub(crate) fn paired() -> Vec<BluetoothDeviceItem> {
        // Written as Windows writes it. Without the last part, it searches the air for thirty seconds before it
        // answers; that part also lets in devices only seen once, sorted out below
        let filter = format!(
            "{PROTOCOL} AND (System.Devices.Aep.IsPaired:=System.StructuredQueryType.Boolean#True \
             OR System.Devices.Aep.Bluetooth.IssueInquiry:=System.StructuredQueryType.Boolean#False)"
        );
        let found = DeviceInformation::FindAllAsyncWithKindAqsFilterAndAdditionalProperties(
            &HSTRING::from(filter),
            &wanted(),
            DeviceInformationKind::AssociationEndpoint,
        )
        .and_then(|search| search.join());
        let Ok(found) = found else {
            return Vec::new();
        };
        (0..found.Size().unwrap_or(0))
            .filter_map(|i| {
                let info = found.GetAt(i).ok()?;
                if !property(&info, PAIRED).is_some_and(|v| v.GetBoolean().unwrap_or(false)) {
                    return None;
                }
                let connected = property(&info, CONNECTED).is_some_and(|v| v.GetBoolean().unwrap_or(false));
                Some(BluetoothDeviceItem { connected, paired: true, ..item(&info)? })
            })
            .collect()
    }

    /// Listens for `duration` to the devices waiting for a pairing.
    pub(crate) fn scan(duration: Duration) -> Vec<BluetoothDeviceItem> {
        let found: Arc<Mutex<HashMap<String, DeviceInformation>>> = Arc::default();
        match listen(&found, duration) {
            Ok(()) => {}
            Err(e) => crate::logs::error(format!("Recherche Bluetooth basse consommation impossible : {e}")),
        }
        let found = found.lock().unwrap_or_else(|e| e.into_inner());
        found.values().filter_map(item).collect()
    }

    fn listen(found: &Arc<Mutex<HashMap<String, DeviceInformation>>>, duration: Duration) -> windows::core::Result<()> {
        let filter = format!("{PROTOCOL} AND System.Devices.Aep.IsPaired:=System.StructuredQueryType.Boolean#False");
        let watcher = DeviceInformation::CreateWatcherWithKindAqsFilterAndAdditionalProperties(
            &HSTRING::from(filter),
            &wanted(),
            DeviceInformationKind::AssociationEndpoint,
        )?;
        let list = Arc::clone(found);
        watcher.Added(&TypedEventHandler::<DeviceWatcher, DeviceInformation>::new(move |_, info| {
            if let Some(info) = info.as_ref() {
                list.lock().unwrap_or_else(|e| e.into_inner()).insert(info.Id()?.to_string(), info.clone());
            }
            Ok(())
        }))?;
        // The name often comes after the device
        let list = Arc::clone(found);
        watcher.Updated(&TypedEventHandler::<DeviceWatcher, DeviceInformationUpdate>::new(move |_, update| {
            if let Some(update) = update.as_ref() {
                if let Some(info) = list.lock().unwrap_or_else(|e| e.into_inner()).get(&update.Id()?.to_string()) {
                    info.Update(update)?;
                }
            }
            Ok(())
        }))?;
        let list = Arc::clone(found);
        watcher.Removed(&TypedEventHandler::<DeviceWatcher, DeviceInformationUpdate>::new(move |_, gone| {
            if let Some(gone) = gone.as_ref() {
                list.lock().unwrap_or_else(|e| e.into_inner()).remove(&gone.Id()?.to_string());
            }
            Ok(())
        }))?;
        watcher.Start()?;
        std::thread::sleep(duration);
        watcher.Stop()
    }

    fn device(address: &str) -> Option<DeviceInformation> {
        let id = seen().get(address).cloned()?;
        DeviceInformation::CreateFromIdAsyncWithKindAndAdditionalProperties(&id, &wanted(), DeviceInformationKind::AssociationEndpoint)
            .and_then(|found| found.join())
            .ok()
    }

    /// Pairs without any Windows dialog: a controller has no code to confirm.
    pub(crate) fn pair(address: &str) -> Result<String, String> {
        let gone = || tr!("Appareil hors de portée ou plus en mode appairage. Relancez la recherche.");
        let failed = || tr!("Échec de l’appairage Bluetooth. Réessayez.");
        let pairing = device(address).ok_or_else(gone)?.Pairing().map_err(|e| crate::lang::logged(e, failed()))?;
        if pairing.IsPaired().unwrap_or(false) {
            return Ok(wake_up());
        }
        let run = || {
            let custom = pairing.Custom()?;
            let accept = TypedEventHandler::<DeviceInformationCustomPairing, DevicePairingRequestedEventArgs>::new(|_, request| {
                match request.as_ref() {
                    Some(request) => request.Accept(),
                    None => Ok(()),
                }
            });
            let token = custom.PairingRequested(&accept)?;
            let result = custom.PairAsync(DevicePairingKinds::ConfirmOnly).and_then(|pairing| pairing.join());
            let _ = custom.RemovePairingRequested(token);
            result?.Status()
        };
        let status = run().map_err(|e| crate::lang::logged(e, failed()))?;
        match status {
            DevicePairingResultStatus::Paired | DevicePairingResultStatus::AlreadyPaired => {
                crate::logs::info(format!("Bluetooth basse consommation : appairage réussi pour {address}"));
                Ok(tr!("Appareil appairé et connecté."))
            }
            DevicePairingResultStatus::AuthenticationTimeout => {
                Err(tr!("Délai dépassé : vérifiez que l’appareil est bien en mode appairage."))
            }
            other => {
                crate::logs::error(format!("Appairage basse consommation refusé ({})", other.0));
                Err(failed())
            }
        }
    }

    /// These devices choose when they connect: turning them on is enough.
    pub(crate) fn wake_up() -> String {
        tr!("Allumez cet appareil : il se connecte tout seul.")
    }

    pub(crate) fn unpair(address: &str) -> Result<String, String> {
        let failed = || tr!("Impossible d’oublier cet appareil Bluetooth.");
        let status = device(address)
            .ok_or_else(failed)?
            .Pairing()
            .and_then(|pairing| pairing.UnpairAsync())
            .and_then(|unpairing| unpairing.join())
            .and_then(|result| result.Status())
            .map_err(|e| crate::lang::logged(e, failed()))?;
        match status {
            DeviceUnpairingResultStatus::Unpaired | DeviceUnpairingResultStatus::AlreadyUnpaired => {
                seen().remove(address);
                crate::logs::info(format!("Bluetooth : appareil oublié ({address})"));
                Ok(tr!("Appareil oublié."))
            }
            _ => Err(failed()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_xbox_controller_is_found_by_its_name_or_by_what_it_says_it_is() {
        assert_eq!(classify_le(0, "Xbox Wireless Controller"), "gamepad");
        assert_eq!(classify_le(0x03C4, "Manette du salon"), "gamepad");
        assert_eq!(classify_le(0x0941, "Mes écouteurs"), "audio");
        assert_eq!(classify_le(0x03C1, "Clavier"), "other");
    }

    #[test]
    fn a_device_without_a_name_is_not_shown() {
        assert!(nearby_item("aa:bb:cc:dd:ee:ff", "  ", 0x03C4).is_none());
        assert!(nearby_item("", "Xbox Wireless Controller", 0x03C4).is_none());
        let pad = nearby_item("aa:bb:cc:dd:ee:ff", "Xbox Wireless Controller", 0x03C4).unwrap();
        assert_eq!(pad.address, "AA:BB:CC:DD:EE:FF", "written like the other Bluetooth devices");
        assert_eq!(pad.kind, "gamepad");
    }

    #[test]
    fn a_device_on_both_sides_is_listed_once() {
        let device = |address: &str, kind: &str| BluetoothDeviceItem {
            address: address.into(),
            name: address.into(),
            kind: kind.into(),
            connected: false,
            paired: true,
        };
        let all = merge(vec![device("A", "audio")], vec![device("A", "other"), device("B", "gamepad")]);
        assert_eq!(all.iter().map(|d| d.kind.as_str()).collect::<Vec<_>>(), ["audio", "gamepad"]);
    }

    /// Needs a Bluetooth radio: `cargo test bluetooth_le -- --ignored --nocapture`
    #[cfg(windows)]
    #[test]
    #[ignore]
    fn real_devices_around() {
        let start = std::time::Instant::now();
        let paired = paired();
        println!("paired: {paired:#?}");
        assert!(!paired.is_empty(), "this PC has paired devices");
        let took = start.elapsed();
        println!("in {took:?}");
        assert!(took < std::time::Duration::from_secs(3), "the Control Center waits for this list");
        println!("around: {:#?}", scan(std::time::Duration::from_secs(5)));
    }
}
