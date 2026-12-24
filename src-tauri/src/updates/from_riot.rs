//! Riot Games: `*.update-status.json`.

use super::*;

#[derive(Clone, Debug, Deserialize)]
pub(super) struct RawRiotUpdateStatusFile {
    #[serde(default)]
    pub(super) status: RiotUpdateStatus,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub(super) struct RiotUpdateStatus {
    #[serde(rename = "updateAvailable", default)]
    pub(super) update_available: bool,
    #[serde(rename = "updateRequired", default)]
    pub(super) update_required: bool,
}

#[derive(Clone, Debug)]
pub(super) struct RiotProductInfo {
    pub(super) install_dir: String,
    pub(super) title: String,
}

pub(super) fn parse_riot_update_status(raw: &str) -> Result<RiotUpdateStatus, serde_json::Error> {
    let parsed: RawRiotUpdateStatusFile = serde_json::from_str(raw)?;
    Ok(parsed.status)
}

pub(super) fn parse_riot_product_info(yaml: &str, product: &str, patchline: &str) -> Option<RiotProductInfo> {
    let raw_dir = riot::yaml_top_level(yaml, "product_install_full_path")?;
    let install_dir = raw_dir
        .trim()
        .trim_matches('"')
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_string();
    if install_dir.is_empty() {
        return None;
    }
    let mut title = riot::riot_title(product, yaml, &install_dir);
    if patchline != "live" {
        title = format!("{title} ({})", patchline.to_uppercase());
    }
    Some(RiotProductInfo { install_dir, title })
}
