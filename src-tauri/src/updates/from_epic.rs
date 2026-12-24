//! Epic Games: manifests and `.egstore`.

use super::*;

#[derive(Clone, Debug, Deserialize)]
pub(super) struct RawEpicItem {
    #[serde(rename = "DisplayName", default)]
    pub(super) display_name: String,
    #[serde(rename = "AppVersionString", default)]
    pub(super) version: String,
    #[serde(rename = "InstallLocation", default)]
    pub(super) install_location: String,
    #[serde(rename = "StagingLocation", default)]
    pub(super) staging_location: String,
    #[serde(rename = "AppName", default)]
    pub(super) app_name: String,
    #[serde(rename = "CatalogNamespace", default)]
    pub(super) catalog_namespace: String,
    #[serde(rename = "CatalogItemId", default)]
    pub(super) catalog_item_id: String,
    #[serde(rename = "bIsIncompleteInstall", default)]
    pub(super) is_incomplete: bool,
    #[serde(rename = "AppCategories", default)]
    pub(super) app_categories: Vec<String>,
}

#[derive(Clone, Debug)]
pub(super) struct EpicItemEntry {
    pub(super) display_name: String,
    pub(super) version: String,
    pub(super) install_location: String,
    pub(super) staging_location: String,
    pub(super) app_name: String,
    pub(super) catalog_namespace: String,
    pub(super) catalog_item_id: String,
    pub(super) is_incomplete: bool,
}

pub(super) fn parse_epic_item_entry(raw: &str) -> Result<Option<EpicItemEntry>, serde_json::Error> {
    let item: RawEpicItem = serde_json::from_str(raw)?;
    if item.display_name.trim().is_empty() || item.app_name.trim().is_empty() {
        return Ok(None);
    }
    if !item.app_categories.is_empty()
        && !item
            .app_categories
            .iter()
            .any(|c| c.eq_ignore_ascii_case("games"))
    {
        return Ok(None);
    }

    Ok(Some(EpicItemEntry {
        display_name: item.display_name,
        version: item.version,
        install_location: item.install_location,
        staging_location: item.staging_location,
        app_name: item.app_name,
        catalog_namespace: item.catalog_namespace,
        catalog_item_id: item.catalog_item_id,
        is_incomplete: item.is_incomplete,
    }))
}

pub(super) fn resolve_epic_title(item: &EpicItemEntry, catalog: &HashMap<String, EpicCatalogEntry>) -> String {
    catalog
        .get(&format!(
            "{}:{}",
            item.catalog_namespace, item.catalog_item_id
        ))
        .or_else(|| catalog.get(&item.catalog_item_id))
        .map(|e| e.title.clone())
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| humanize_compact_title(&item.display_name))
}

/// Checks `.egstore/Pending`, `.egstore/bps`, and an optional `StagingLocation` for active
/// staging files. Empty directories (such as idle `.egstore/Pending`) return `None`.
pub(super) fn inspect_epic_staging(
    install_location: Option<&str>,
    staging_location: Option<&str>,
) -> Option<StagingSnapshot> {
    let mut roots: Vec<PathBuf> = Vec::new();
    if let Some(install) = install_location {
        let egstore = Path::new(install).join(".egstore");
        if egstore.is_dir() {
            roots.push(egstore.join("Pending"));
            roots.push(egstore.join("bps"));
        }
    }
    if let Some(staging) = staging_location {
        let staging_path = PathBuf::from(staging);
        if staging_path.is_dir() && !roots.contains(&staging_path) {
            roots.push(staging_path);
        }
    }

    let mut file_count = 0usize;
    let mut total_bytes = 0u64;
    let mut latest_mtime: Option<SystemTime> = None;

    for root in roots {
        if !root.is_dir() {
            continue;
        }
        scan_staging_dir(
            &root,
            0,
            &mut file_count,
            &mut total_bytes,
            &mut latest_mtime,
        );
    }

    (file_count > 0).then_some(StagingSnapshot {
        file_count,
        total_bytes,
        latest_mtime,
    })
}

pub(super) fn scan_staging_dir(
    dir: &Path,
    depth: usize,
    file_count: &mut usize,
    total_bytes: &mut u64,
    latest_mtime: &mut Option<SystemTime>,
) {
    if depth > MAX_EPIC_STAGING_DEPTH || *file_count >= MAX_EPIC_STAGING_ENTRIES {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };

    let mut dir_has_files = false;
    for entry in entries.flatten() {
        if *file_count >= MAX_EPIC_STAGING_ENTRIES {
            break;
        }
        let path = entry.path();
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if meta.is_file() {
            dir_has_files = true;
            *file_count += 1;
            *total_bytes = total_bytes.saturating_add(meta.len());
            if let Ok(modified) = meta.modified() {
                update_latest(latest_mtime, modified);
            }
        } else if meta.is_dir() {
            let before = *file_count;
            scan_staging_dir(&path, depth + 1, file_count, total_bytes, latest_mtime);
            if *file_count > before {
                dir_has_files = true;
            }
        }
    }

    if dir_has_files {
        if let Ok(modified) = fs::metadata(dir).and_then(|m| m.modified()) {
            update_latest(latest_mtime, modified);
        }
    }
}

pub(super) fn update_latest(slot: &mut Option<SystemTime>, candidate: SystemTime) {
    if slot.is_none_or(|prev| candidate > prev) {
        *slot = Some(candidate);
    }
}

pub(super) fn classify_epic_state(
    has_pending_manifest: bool,
    has_incomplete_manifest: bool,
    staging: Option<StagingSnapshot>,
    staging_changed: bool,
    now_wall: SystemTime,
) -> Option<UpdateState> {
    if !has_pending_manifest && !has_incomplete_manifest && staging.is_none() {
        return None;
    }

    let recently_active = staging_changed
        || staging.and_then(|s| s.latest_mtime).is_some_and(|mtime| {
            now_wall
                .duration_since(mtime)
                .map(|age| age <= EPIC_ACTIVE_WINDOW)
                .unwrap_or(true)
        });

    if recently_active {
        Some(UpdateState::Downloading)
    } else if staging.is_some() || has_incomplete_manifest {
        Some(UpdateState::Paused)
    } else {
        Some(UpdateState::Queued)
    }
}
