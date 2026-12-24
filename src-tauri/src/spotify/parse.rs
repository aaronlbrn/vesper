//! What the answers of Spotify contain.

use super::*;

pub(super) fn parse_profile_name(body: &str) -> Option<String> {
    let json: Value = serde_json::from_str(body).ok()?;
    json["display_name"]
        .as_str()
        .or_else(|| json["id"].as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

/// Parses a `GET /v1/me/playlists` page, handling both the Feb 2026 `items.total` field
/// and the legacy `tracks.total` field.
pub(super) fn parse_playlists_page(body: &str) -> Result<(Vec<Playlist>, Option<String>), String> {
    let json: Value = serde_json::from_str(body)
        .map_err(|_| tr!("Réponse de Spotify illisible. Réessayez."))?;
    let mut out = Vec::new();
    if let Some(items) = json["items"].as_array() {
        for item in items {
            if item.is_null() {
                continue;
            }
            let Some(uri) = item["uri"].as_str().map(str::trim) else {
                continue;
            };
            if parse_play_target(uri).is_err() {
                continue;
            }
            let name = item["name"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(crate::lang::text(fr!("Playlist sans nom")))
                .to_string();
            let owner = item["owner"]["display_name"]
                .as_str()
                .or_else(|| item["owner"]["id"].as_str())
                .map(str::trim)
                .unwrap_or_default()
                .to_string();
            let image = pick_best_image(item.get("images"));
            // Spotify's February 2026 update renamed `tracks` to `items` on playlist objects.
            let tracks = item["items"]["total"]
                .as_u64()
                .or_else(|| item["tracks"]["total"].as_u64())
                .unwrap_or(0)
                .min(u32::MAX as u64) as u32;

            out.push(Playlist {
                uri: uri.to_string(),
                name,
                owner,
                image,
                tracks,
            });
        }
    }
    let next = json["next"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    Ok((out, next))
}

pub(super) fn parse_liked_songs_summary(body: &str, owner: &str) -> Option<Playlist> {
    let json: Value = serde_json::from_str(body).ok()?;
    let total = json["total"].as_u64()?.min(u32::MAX as u64) as u32;
    if total == 0 {
        return None;
    }
    let image = json["items"]
        .as_array()
        .and_then(|arr| arr.first())
        .and_then(|first| pick_best_image(first["track"]["album"].get("images")));
    Some(Playlist {
        uri: LIKED_SONGS_URI.to_string(),
        name: tr!("Titres aimés"),
        owner: owner.to_string(),
        image,
        tracks: total,
    })
}

pub(super) fn parse_saved_track_uris(body: &str) -> Result<Vec<String>, String> {
    let json: Value = serde_json::from_str(body)
        .map_err(|_| tr!("Réponse de Spotify illisible. Réessayez."))?;
    let mut uris = Vec::new();
    if let Some(items) = json["items"].as_array() {
        for item in items {
            if let Some(uri) = item["track"]["uri"].as_str().map(str::trim) {
                if matches!(parse_play_target(uri), Ok(PlayTarget::Track(_))) {
                    uris.push(uri.to_string());
                }
            }
        }
    }
    Ok(uris)
}

pub(super) fn parse_devices(body: &str) -> Result<Vec<ConnectDevice>, String> {
    let json: Value = serde_json::from_str(body)
        .map_err(|_| tr!("Réponse de Spotify illisible. Réessayez."))?;
    let mut devices = Vec::new();
    if let Some(list) = json["devices"].as_array() {
        for dev in list {
            let Some(id) = dev["id"].as_str().map(str::trim).filter(|s| !s.is_empty()) else {
                continue;
            };
            devices.push(ConnectDevice {
                id: id.to_string(),
                name: dev["name"].as_str().unwrap_or_default().trim().to_string(),
                kind: dev["type"].as_str().unwrap_or_default().trim().to_string(),
                is_active: dev["is_active"].as_bool().unwrap_or(false),
                is_restricted: dev["is_restricted"].as_bool().unwrap_or(false),
            });
        }
    }
    Ok(devices)
}

pub(super) fn matches_host_name(device_name: &str, computer_name: &str) -> bool {
    let d = device_name.trim().to_ascii_lowercase();
    let c = computer_name.trim().to_ascii_lowercase();
    if d.is_empty() || c.is_empty() {
        return false;
    }
    d == c || (c.len() == 15 && d.starts_with(&c)) || (d.len() == 15 && c.starts_with(&d))
}

/// Selects the Spotify Connect device belonging to THIS PC only (never phones, speakers, or TVs).
pub(super) fn pick_local_device(devices: &[ConnectDevice], computer_name: Option<&str>) -> Option<String> {
    let usable: Vec<&ConnectDevice> = devices
        .iter()
        .filter(|d| !d.id.is_empty() && !d.is_restricted)
        .collect();

    if let Some(host) = computer_name.filter(|s| !s.trim().is_empty()) {
        // 1. Computer device whose name matches this PC's hostname.
        let matching_computers: Vec<&ConnectDevice> = usable
            .iter()
            .copied()
            .filter(|d| {
                d.kind.eq_ignore_ascii_case("computer") && matches_host_name(&d.name, host)
            })
            .collect();
        if let Some(best) = matching_computers
            .iter()
            .find(|d| d.is_active)
            .or_else(|| matching_computers.first())
        {
            return Some(best.id.clone());
        }
        // 2. Any usable device with this exact PC name.
        if let Some(best) = usable
            .iter()
            .find(|d| matches_host_name(&d.name, host))
        {
            return Some(best.id.clone());
        }
    }

    // 3. Fallback: if there is a single desktop computer device (not a browser Web Player), use it.
    let desktop_computers: Vec<&ConnectDevice> = usable
        .iter()
        .copied()
        .filter(|d| {
            d.kind.eq_ignore_ascii_case("computer")
                && !d.name.to_ascii_lowercase().starts_with("web player")
        })
        .collect();
    if desktop_computers.len() == 1 {
        return Some(desktop_computers[0].id.clone());
    }
    None
}
