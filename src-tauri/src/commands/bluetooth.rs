//! Tauri commands for Bluetooth management from the Control Center.

use crate::bluetooth::{self, BluetoothSnapshot};

#[tauri::command]
pub async fn bluetooth_list() -> Result<BluetoothSnapshot, String> {
    tauri::async_runtime::spawn_blocking(bluetooth::list_paired)
        .await
        .map_err(|e| format!("Bluetooth interrompu : {e}"))?
}

#[tauri::command]
pub async fn bluetooth_scan() -> Result<BluetoothSnapshot, String> {
    tauri::async_runtime::spawn_blocking(bluetooth::scan_nearby)
        .await
        .map_err(|e| format!("Recherche Bluetooth interrompue : {e}"))?
}

#[tauri::command]
pub async fn bluetooth_connect(address: String, kind: Option<String>) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        bluetooth::connect_device(&address, kind.as_deref())
    })
    .await
    .map_err(|e| format!("Connexion Bluetooth interrompue : {e}"))?
}

#[tauri::command]
pub async fn bluetooth_disconnect(address: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || bluetooth::disconnect_device(&address))
        .await
        .map_err(|e| format!("Déconnexion Bluetooth interrompue : {e}"))?
}

#[tauri::command]
pub async fn bluetooth_pair(address: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || bluetooth::pair_device(&address))
        .await
        .map_err(|e| format!("Appairage Bluetooth interrompu : {e}"))?
}

#[tauri::command]
pub async fn bluetooth_remove(address: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || bluetooth::remove_device(&address))
        .await
        .map_err(|e| format!("Suppression Bluetooth interrompue : {e}"))?
}
