use super::{path_mtime_unix, DetectedGame, LaunchTarget, StoreConnector};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

pub struct XboxConnector;

impl StoreConnector for XboxConnector {
    fn id(&self) -> &'static str {
        "xbox"
    }

    fn name(&self) -> &'static str {
        "Xbox"
    }

    fn scan(&self) -> Vec<DetectedGame> {
        let mut games = Vec::new();
        let mut seen_ids = HashSet::new();
        let mut seen_titles = HashSet::new();

        for root in discover_xbox_library_roots() {
            let Ok(entries) = fs::read_dir(&root) else {
                continue;
            };
            for entry in entries.flatten() {
                let game_folder = entry.path();
                if !game_folder.is_dir() {
                    continue;
                }

                let config_candidates = [
                    game_folder.join("Content").join("MicrosoftGame.config"),
                    game_folder.join("MicrosoftGame.config"),
                ];
                let Some(cfg_path) = config_candidates.into_iter().find(|p| p.is_file()) else {
                    continue;
                };
                let Ok(xml) = fs::read_to_string(&cfg_path) else {
                    continue;
                };
                let Some(parsed) = parse_microsoft_game_config(&xml) else {
                    continue;
                };

                let content_dir = cfg_path.parent().unwrap_or(&game_folder);
                let helper = content_dir.join("gamelaunchhelper.exe");
                let exe_path = if helper.is_file() {
                    helper
                } else if let Some(ref exe_rel) = parsed.executable {
                    let candidate = content_dir.join(exe_rel);
                    if candidate.is_file() {
                        candidate
                    } else {
                        continue;
                    }
                } else {
                    continue;
                };

                let id_slug = if !parsed.identity_name.is_empty() {
                    parsed.identity_name
                } else {
                    parsed.display_name.clone()
                };
                let full_id = format!("xbox:{id_slug}");
                if !seen_ids.insert(full_id.clone()) {
                    continue;
                }

                let title = if parsed.display_name.starts_with("ms-resource:") {
                    game_folder
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or(&parsed.display_name)
                        .to_string()
                } else {
                    parsed.display_name
                };
                seen_titles.insert(title.to_ascii_lowercase());

                let cover_path = parsed
                    .splash_image
                    .or(parsed.logo_image)
                    .map(|rel| content_dir.join(rel))
                    .filter(|p| p.is_file())
                    .map(|p| p.to_string_lossy().to_string());

                games.push(DetectedGame {
                    id: full_id,
                    store_id: "xbox".to_string(),
                    store_name: "Xbox".to_string(),
                    title,
                    install_dir: content_dir.to_string_lossy().to_string(),
                    launch_target: LaunchTarget::Executable {
                        path: exe_path.to_string_lossy().to_string(),
                        args: Vec::new(),
                        working_dir: Some(content_dir.to_string_lossy().to_string()),
                    },
                    cover_path,
                    remote_cover_url: None,
                    cover_data_url: None,
                    cover_missing: false,
                    hero_data_url: None,
                    square_data_url: None,
                    logo_data_url: None,
                    details: None,
                    last_played_unix: path_mtime_unix(content_dir),
                    hidden: false,
                });
            }
        }

        // Also detect UWP / MSIX / WindowsApps Xbox & Microsoft Store games launched via shell:AppsFolder
        for uwp in scan_uwp_xbox_games() {
            if seen_ids.contains(&uwp.id) || seen_titles.contains(&uwp.title.to_ascii_lowercase()) {
                continue;
            }
            seen_ids.insert(uwp.id.clone());
            seen_titles.insert(uwp.title.to_ascii_lowercase());
            games.push(uwp);
        }

        games
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct ParsedXboxConfig {
    pub identity_name: String,
    pub display_name: String,
    pub executable: Option<String>,
    pub splash_image: Option<String>,
    pub logo_image: Option<String>,
}

pub fn parse_microsoft_game_config(xml: &str) -> Option<ParsedXboxConfig> {
    let identity_name = extract_xml_attr(xml, "Identity", "Name").unwrap_or_default();
    let display_name = extract_xml_attr(xml, "ShellVisuals", "DefaultDisplayName")?;
    let splash_image = extract_xml_attr(xml, "ShellVisuals", "SplashScreenImage");
    let logo_image = extract_xml_attr(xml, "ShellVisuals", "Square480x480Logo")
        .or_else(|| extract_xml_attr(xml, "ShellVisuals", "StoreLogo"));
    let executable = extract_xml_attr(xml, "Executable", "Name");

    Some(ParsedXboxConfig {
        identity_name,
        display_name,
        executable,
        splash_image,
        logo_image,
    })
}

pub fn decode_gaming_root_bytes(bytes: &[u8], drive_prefix: &str) -> Option<PathBuf> {
    // .GamingRoot starts with "RGBX" + 4-byte version (8 bytes total), then UTF-16LE relative path
    if bytes.len() < 10 || &bytes[0..4] != b"RGBX" {
        return None;
    }
    let u16s: Vec<u16> = bytes[8..]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .take_while(|&ch| ch != 0)
        .collect();
    let rel = String::from_utf16_lossy(&u16s)
        .trim_matches('\\')
        .trim()
        .to_string();
    if rel.is_empty() {
        return None;
    }
    Some(Path::new(drive_prefix).join(rel))
}

#[cfg(windows)]
fn is_fixed_drive(drive_root: &str) -> bool {
    use windows::core::PCWSTR;
    use windows::Win32::Storage::FileSystem::GetDriveTypeW;
    const DRIVE_FIXED: u32 = 3;
    let wide: Vec<u16> = drive_root.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe { GetDriveTypeW(PCWSTR(wide.as_ptr())) == DRIVE_FIXED }
}

#[cfg(not(windows))]
fn is_fixed_drive(drive_root: &str) -> bool {
    Path::new(drive_root).is_dir()
}

fn discover_xbox_library_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    // Includes A: and B: while skipping disconnected mapped network/optical drives via DRIVE_FIXED
    for letter in b'A'..=b'Z' {
        let drive = format!("{}:\\", letter as char);
        if !is_fixed_drive(&drive) {
            continue;
        }
        let drive_path = Path::new(&drive);
        if !drive_path.is_dir() {
            continue;
        }

        let gaming_root_file = drive_path.join(".GamingRoot");
        if let Ok(bytes) = fs::read(&gaming_root_file) {
            if let Some(decoded) = decode_gaming_root_bytes(&bytes, &drive) {
                if decoded.is_dir() && !roots.contains(&decoded) {
                    roots.push(decoded);
                }
            }
        }

        let default_xbox = drive_path.join("XboxGames");
        if default_xbox.is_dir() && !roots.contains(&default_xbox) {
            roots.push(default_xbox);
        }
    }
    roots
}

/* ---------- UWP / MSIX / WindowsApps Xbox & Microsoft Store Games ---------- */

#[derive(Debug, PartialEq, Eq)]
pub struct ParsedUwpGame {
    pub identity_name: String,
    pub display_name: String,
    pub app_id: String,
    pub image_rel: Option<String>,
}

/// Derives `PackageFamilyName` (`<Name>_<PublisherId>`) from an Appx `PackageFullName`
/// such as `Microsoft.MinecraftUWP_1.26.7101.0_x64__8wekyb3d8bbwe`.
#[cfg(windows)]
const PACKAGES_KEY: &str =
    r"Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\Repository\Packages";

/// Windows knows the game only once it can be started: its files are there long before.
#[cfg(windows)]
pub fn is_registered(game_id: &str) -> bool {
    use super::win_reg::list_subkeys;
    use windows::Win32::System::Registry::HKEY_CURRENT_USER;

    let package = format!("{}_", game_id.trim_start_matches("xbox:")).to_ascii_lowercase();
    list_subkeys(HKEY_CURRENT_USER, PACKAGES_KEY)
        .iter()
        .any(|name| name.to_ascii_lowercase().starts_with(&package))
}

/// Only the characters an AppX `PackageFullName` may carry — never anything a shell would interpret.
pub fn is_safe_package_name(name: &str) -> bool {
    !name.is_empty()
        && name.contains('_')
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

/// Unambiguous AppX `PackageFullName` for an installed Xbox / Microsoft Store game.
pub fn package_full_name(game: &DetectedGame) -> Option<String> {
    #[cfg(windows)]
    {
        use super::win_reg::{list_subkeys, read_string};
        use windows::Win32::System::Registry::HKEY_CURRENT_USER;

        let identity = game.id.strip_prefix("xbox:")?;
        let packages: Vec<(String, String)> = list_subkeys(HKEY_CURRENT_USER, PACKAGES_KEY)
            .into_iter()
            .map(|name| {
                let root = read_string(HKEY_CURRENT_USER, &format!(r"{PACKAGES_KEY}\{name}"), "PackageRootFolder")
                    .unwrap_or_default();
                (name, root)
            })
            .collect();
        select_package_full_name(identity, &game.install_dir, &packages)
    }
    #[cfg(not(windows))]
    {
        let _ = game;
        None
    }
}

/// Picks the single AppX package matching this Xbox game by identity or install folder.
pub(crate) fn select_package_full_name(
    identity: &str,
    install_dir: &str,
    packages: &[(String, String)],
) -> Option<String> {
    use super::launcher_common::native_dir;
    use crate::switcher::normalize_windows_path;

    let valid: Vec<(&str, String)> = packages
        .iter()
        .filter(|(name, _)| !is_excluded_uwp_package(name) && is_safe_package_name(name))
        .map(|(name, root)| (name.as_str(), normalize_windows_path(&native_dir(root))))
        .collect();

    let dir = normalize_windows_path(&native_dir(install_dir));
    let parent_dir = Path::new(&native_dir(install_dir))
        .parent()
        .map(|p| normalize_windows_path(&native_dir(&p.to_string_lossy())))
        .filter(|p| !p.is_empty());
    let matches_dir = |root: &str| {
        !root.is_empty() && (!dir.is_empty() && root == dir || parent_dir.as_deref() == Some(root))
    };

    if !identity.trim().is_empty() {
        let prefix = format!("{}_", identity.trim().to_ascii_lowercase());
        let by_id: Vec<(&str, &str)> = valid
            .iter()
            .filter(|(name, _)| name.to_ascii_lowercase().starts_with(&prefix))
            .map(|(name, root)| (*name, root.as_str()))
            .collect();
        if let [(only, _)] = by_id[..] {
            return Some(only.to_string());
        }
        if by_id.len() > 1 {
            let narrowed: Vec<&str> = by_id
                .into_iter()
                .filter(|(_, root)| matches_dir(root))
                .map(|(name, _)| name)
                .collect();
            if let [only] = narrowed[..] {
                return Some(only.to_string());
            }
        }
    }

    if !dir.is_empty() {
        let by_dir: Vec<&str> = valid
            .iter()
            .filter(|(_, root)| matches_dir(root))
            .map(|(name, _)| *name)
            .collect();
        if let [only] = by_dir[..] {
            return Some(only.to_string());
        }
    }
    None
}

pub fn package_family_from_full_name(full_name: &str) -> Option<String> {
    let first_sep = full_name.find('_')?;
    let last_sep = full_name.rfind('_')?;
    if last_sep <= first_sep {
        return None;
    }
    let name = &full_name[..first_sep];
    let publisher_id = &full_name[last_sep + 1..];
    if name.is_empty() || publisher_id.is_empty() {
        return None;
    }
    Some(format!("{name}_{publisher_id}"))
}

/// Companion apps, overlays, stores, and system utilities that must never appear as games.
pub fn is_excluded_uwp_package(identity_or_full_name: &str) -> bool {
    let low = identity_or_full_name.to_ascii_lowercase();
    const BLOCKED_PREFIXES: &[&str] = &[
        "microsoft.gamingapp",
        "microsoft.gamingservices",
        "microsoft.xboxapp",
        "microsoft.xboxgamingoverlay",
        "microsoft.xboxgameoverlay",
        "microsoft.xboxgamecallableui",
        "microsoft.xboxidentityprovider",
        "microsoft.xboxspeechtotextoverlay",
        "microsoft.xbox.tcui",
        "microsoft.xboxdevices",
        "microsoft.edge.gameassist",
        "microsoft.windowsstore",
        "microsoft.storepurchaseapp",
        "microsoft.desktopappinstaller",
        "microsoft.vclibs",
        "microsoft.net.",
        "microsoft.ui.",
        "microsoft.windowsappruntime",
        "microsoft.directxruntime",
        "microsoft.services.store",
        "microsoft.sechealthui",
    ];
    BLOCKED_PREFIXES
        .iter()
        .any(|prefix| low == *prefix || low.starts_with(&format!("{prefix}_")) || low.starts_with(&format!("{prefix}.")))
}

/// Detects whether an `AppxManifest.xml` registers an Xbox Live Title ID protocol (`ms-xbl-<hex>`).
fn has_xbox_live_title_protocol(manifest_xml: &str) -> bool {
    let lower = manifest_xml.to_ascii_lowercase();
    let mut slice = lower.as_str();
    while let Some(pos) = slice.find("ms-xbl-") {
        let rest = &slice[pos + "ms-xbl-".len()..];
        let end = rest
            .find(|c: char| !c.is_ascii_alphanumeric() && c != '-')
            .unwrap_or(rest.len());
        let suffix = &rest[..end];
        // Real Xbox Live Title IDs are 6..=10 hex digits (ignores `ms-xbl-multiplayer`, `ms-xbl-auth`, etc.)
        if (6..=10).contains(&suffix.len()) && suffix.bytes().all(|b| b.is_ascii_hexdigit()) {
            return true;
        }
        slice = &rest[end..];
    }
    false
}

/// Parses an installed UWP/MSIX package's `AppxManifest.xml` (plus optional `MicrosoftGame.config`
/// or `xboxservices.config`) to identify genuine Xbox / Microsoft Store games.
pub fn parse_uwp_manifest_game(
    manifest_xml: &str,
    game_config_xml: Option<&str>,
    has_xbox_services: bool,
    reg_display_name: Option<&str>,
) -> Option<ParsedUwpGame> {
    let identity_name = extract_xml_attr(manifest_xml, "Identity", "Name")?;
    if is_excluded_uwp_package(&identity_name) {
        return None;
    }

    let parsed_cfg = game_config_xml.and_then(parse_microsoft_game_config);
    let is_game = parsed_cfg.is_some()
        || has_xbox_services
        || has_xbox_live_title_protocol(manifest_xml);
    if !is_game {
        return None;
    }

    let app_id = extract_xml_attr(manifest_xml, "Application", "Id")
        .filter(|id| !id.is_empty() && !id.chars().any(|c| c.is_control() || c.is_whitespace()))?;

    let display_name = parsed_cfg
        .as_ref()
        .map(|c| c.display_name.as_str())
        .filter(|s| !s.is_empty() && !s.starts_with("ms-resource:"))
        .or_else(|| {
            reg_display_name.filter(|s| !s.trim().is_empty() && !s.starts_with("@{") && !s.starts_with("ms-resource:"))
        })
        .or_else(|| {
            extract_xml_attr(manifest_xml, "uap:VisualElements", "DisplayName")
                .or_else(|| extract_xml_attr(manifest_xml, "VisualElements", "DisplayName"))
                .filter(|s| !s.is_empty() && !s.starts_with("ms-resource:"))
                .map(|_| "")
                .and(None)
        });

    let title = match display_name {
        Some(t) => t.trim().to_string(),
        None => extract_xml_attr(manifest_xml, "uap:VisualElements", "DisplayName")
            .or_else(|| extract_xml_attr(manifest_xml, "VisualElements", "DisplayName"))
            .or_else(|| extract_xml_tag_text(manifest_xml, "DisplayName"))
            .filter(|s| !s.is_empty() && !s.starts_with("ms-resource:"))?,
    };

    let image_rel = parsed_cfg
        .and_then(|c| c.splash_image.or(c.logo_image))
        .or_else(|| extract_xml_attr(manifest_xml, "uap:SplashScreen", "Image"))
        .or_else(|| extract_xml_attr(manifest_xml, "uap:VisualElements", "Square150x150Logo"))
        .or_else(|| extract_xml_tag_text(manifest_xml, "Logo"));

    Some(ParsedUwpGame {
        identity_name,
        display_name: decode_xml_entities(&title),
        app_id,
        image_rel,
    })
}

fn find_uwp_asset(root: &Path, rel: &str) -> Option<PathBuf> {
    let direct = root.join(rel);
    if direct.is_file() {
        return Some(direct);
    }
    // UWP packages often store qualified scales like `Logo.scale-200.png` or `Logo.scale-100.png`
    let path = Path::new(rel);
    let stem = path.file_stem()?.to_str()?;
    let ext = path.extension()?.to_str()?;
    let dir = path.parent().map(|p| root.join(p)).unwrap_or_else(|| root.to_path_buf());
    for scale in ["scale-400", "scale-200", "scale-150", "scale-125", "scale-100"] {
        let candidate = dir.join(format!("{stem}.{scale}.{ext}"));
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

#[cfg(windows)]
fn scan_uwp_xbox_games() -> Vec<DetectedGame> {
    use super::win_reg::{list_subkeys, read_string};
    use windows::Win32::System::Registry::HKEY_CURRENT_USER;

    let mut games = Vec::new();
    for pkg_full_name in list_subkeys(HKEY_CURRENT_USER, PACKAGES_KEY) {
        if is_excluded_uwp_package(&pkg_full_name) {
            continue;
        }
        let Some(family) = package_family_from_full_name(&pkg_full_name) else {
            continue;
        };
        let subkey = format!(r"{PACKAGES_KEY}\{pkg_full_name}");
        let Some(root_str) = read_string(HKEY_CURRENT_USER, &subkey, "PackageRootFolder") else {
            continue;
        };
        let root = PathBuf::from(&root_str);
        if !root.is_dir() {
            continue;
        }
        let manifest_path = root.join("AppxManifest.xml");
        let Ok(manifest_xml) = fs::read_to_string(&manifest_path) else {
            continue;
        };
        let game_cfg = [
            root.join("MicrosoftGame.config"),
            root.join("Content").join("MicrosoftGame.config"),
        ]
        .into_iter()
        .find_map(|p| fs::read_to_string(p).ok());
        let has_xbox_services = root.join("xboxservices.config").is_file()
            || root.join("XboxServices.config").is_file();
        let reg_display = read_string(HKEY_CURRENT_USER, &subkey, "DisplayName");

        let Some(parsed) = parse_uwp_manifest_game(
            &manifest_xml,
            game_cfg.as_deref(),
            has_xbox_services,
            reg_display.as_deref(),
        ) else {
            continue;
        };

        let cover_path = parsed
            .image_rel
            .as_deref()
            .and_then(|rel| find_uwp_asset(&root, rel))
            .map(|p| p.to_string_lossy().to_string());

        games.push(DetectedGame {
            id: format!("xbox:{}", parsed.identity_name),
            store_id: "xbox".to_string(),
            store_name: "Xbox".to_string(),
            title: parsed.display_name,
            install_dir: root_str,
            launch_target: LaunchTarget::ProtocolUri {
                uri: format!(r"shell:AppsFolder\{family}!{}", parsed.app_id),
            },
            cover_path,
            remote_cover_url: None,
            cover_data_url: None,
            cover_missing: false,
            hero_data_url: None,
            square_data_url: None,
            logo_data_url: None,
            details: None,
            last_played_unix: path_mtime_unix(&root),
            hidden: false,
        });
    }
    games
}

#[cfg(not(windows))]
fn scan_uwp_xbox_games() -> Vec<DetectedGame> {
    Vec::new()
}

fn decode_xml_entities(raw: &str) -> String {
    raw.replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
}

fn extract_xml_tag_text(xml: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = xml.find(&open)? + open.len();
    let rest = &xml[start..];
    let end = rest.find(&close)?;
    let val = rest[..end].trim();
    (!val.is_empty()).then(|| decode_xml_entities(val))
}

fn extract_xml_attr(xml: &str, tag: &str, attr: &str) -> Option<String> {
    let needle = format!("<{tag}");
    let mut slice = xml;
    while let Some(pos) = slice.find(&needle) {
        let after_tag = &slice[pos + needle.len()..];
        let valid_boundary = after_tag
            .chars()
            .next()
            .map(|c| c.is_whitespace() || c == '>' || c == '/')
            .unwrap_or(false);
        if valid_boundary {
            let end = after_tag.find('>')?;
            let tag_body = &after_tag[..end];
            for quote in ['"', '\''] {
                let attr_pattern = format!("{attr}={quote}");
                if let Some(attr_pos) = tag_body.find(&attr_pattern) {
                    let val_start = &tag_body[attr_pos + attr_pattern.len()..];
                    if let Some(val_end) = val_start.find(quote) {
                        let val = val_start[..val_end].trim();
                        if !val.is_empty() {
                            return Some(decode_xml_entities(val));
                        }
                    }
                }
            }
        }
        slice = after_tag;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_microsoft_game_config_xml() {
        let xml = r#"
<?xml version="1.0" encoding="utf-8"?>
<Game configVersion="1">
  <Identity Name="PlaygroundGames.ForzaHorizon5" Publisher="CN=Microsoft" Version="1.650.0.0" />
  <ExecutableList>
    <Executable Name="ForzaHorizon5.exe" Id="Game" />
  </ExecutableList>
  <ShellVisuals DefaultDisplayName="Forza Horizon 5 &amp; Expansion" SplashScreenImage="SplashScreen.png" StoreLogo="Logo.png" />
</Game>
"#;
        let cfg = parse_microsoft_game_config(xml).expect("valid config");
        assert_eq!(cfg.identity_name, "PlaygroundGames.ForzaHorizon5");
        assert_eq!(cfg.display_name, "Forza Horizon 5 & Expansion");
        assert_eq!(cfg.executable.as_deref(), Some("ForzaHorizon5.exe"));
        assert_eq!(cfg.splash_image.as_deref(), Some("SplashScreen.png"));
    }

    #[test]
    fn decodes_xbox_gaming_root() {
        let mut raw = b"RGBX\x01\x00\x00\x00".to_vec();
        for ch in "\\XboxGames\0".encode_utf16() {
            raw.extend_from_slice(&ch.to_le_bytes());
        }
        let decoded = decode_gaming_root_bytes(&raw, "D:\\").expect("should decode");
        assert_eq!(decoded, PathBuf::from(r"D:\XboxGames"));
    }

    #[test]
    fn parses_uwp_xbox_game_and_excludes_system_apps() {
        assert_eq!(
            package_family_from_full_name("Microsoft.MinecraftUWP_1.26.7101.0_x64__8wekyb3d8bbwe").as_deref(),
            Some("Microsoft.MinecraftUWP_8wekyb3d8bbwe")
        );
        assert!(is_excluded_uwp_package("Microsoft.XboxGamingOverlay_7.326.0_x64__8wekyb3d8bbwe"));
        assert!(is_excluded_uwp_package("Microsoft.GamingApp_2401.0_x64__8wekyb3d8bbwe"));
        assert!(!is_excluded_uwp_package("Microsoft.MinecraftUWP_1.26.7101.0_x64__8wekyb3d8bbwe"));

        let manifest = r#"
<Package>
  <Identity Name="Microsoft.MinecraftUWP" Version="1.26.0.0" />
  <Properties><DisplayName>Minecraft for Windows</DisplayName><Logo>StoreLogo.png</Logo></Properties>
  <Applications>
    <Application Id="Game" Executable="GameLaunchHelper.exe">
      <uap:VisualElements DisplayName="Minecraft for Windows" Square150x150Logo="Logo.png">
        <uap:SplashScreen Image="MCSplashScreen.png" />
      </uap:VisualElements>
      <Extensions>
        <uap:Extension Category="windows.protocol">
          <uap:Protocol Name="ms-xbl-35760c07" />
        </uap:Extension>
      </Extensions>
    </Application>
  </Applications>
</Package>
"#;
        let parsed = parse_uwp_manifest_game(manifest, None, false, Some("Minecraft for Windows"))
            .expect("should detect UWP Xbox game");
        assert_eq!(parsed.identity_name, "Microsoft.MinecraftUWP");
        assert_eq!(parsed.display_name, "Minecraft for Windows");
        assert_eq!(parsed.app_id, "Game");
        assert_eq!(parsed.image_rel.as_deref(), Some("MCSplashScreen.png"));

        // Non-game UWP app without ms-xbl title protocol or MicrosoftGame.config is ignored
        let calc = r#"<Package><Identity Name="Microsoft.WindowsCalculator"/><Applications><Application Id="App"><uap:VisualElements DisplayName="Calculator"/></Application></Applications></Package>"#;
        assert!(parse_uwp_manifest_game(calc, None, false, Some("Calculator")).is_none());
    }

    #[test]
    fn selects_unambiguous_xbox_package_and_rejects_unsafe_names() {
        let packages = vec![
            (
                "Microsoft.GamingApp_2401.0_x64__8wekyb3d8bbwe".into(),
                r"C:\Program Files\WindowsApps\GamingApp".into(),
            ),
            (
                "PlaygroundGames.ForzaHorizon5_1.650.0.0_x64__8wekyb3d8bbwe".into(),
                r"D:\XboxGames\Forza Horizon 5\Content".into(),
            ),
            (
                "Bad;Name_1.0__abc".into(),
                r"D:\XboxGames\Bad".into(),
            ),
        ];
        assert_eq!(
            select_package_full_name("PlaygroundGames.ForzaHorizon5", r"D:\XboxGames\Forza Horizon 5\Content", &packages).as_deref(),
            Some("PlaygroundGames.ForzaHorizon5_1.650.0.0_x64__8wekyb3d8bbwe")
        );
        // Fallback by folder (e.g. when MicrosoftGame.config lacked Identity Name)
        assert_eq!(
            select_package_full_name("Forza Horizon 5", r"D:\XboxGames\Forza Horizon 5\Content", &packages).as_deref(),
            Some("PlaygroundGames.ForzaHorizon5_1.650.0.0_x64__8wekyb3d8bbwe")
        );
        // System apps and unsafe package names are never selected
        assert_eq!(select_package_full_name("Microsoft.GamingApp", "", &packages), None);
        assert_eq!(select_package_full_name("Bad;Name", r"D:\XboxGames\Bad", &packages), None);
    }
}
