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
                    hero_data_url: None,
                    logo_data_url: None,
                    details: None,
                    last_played_unix: path_mtime_unix(content_dir),
                    hidden: false,
                });
            }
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
        .chunks_exact(2)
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

fn discover_xbox_library_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    for letter in b'C'..=b'Z' {
        let drive = format!("{}:\\", letter as char);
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
            let attr_pattern = format!("{attr}=\"");
            if let Some(attr_pos) = tag_body.find(&attr_pattern) {
                let val_start = &tag_body[attr_pos + attr_pattern.len()..];
                let val_end = val_start.find('"')?;
                let val = val_start[..val_end].trim();
                if !val.is_empty() {
                    return Some(val.to_string());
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
  <ShellVisuals DefaultDisplayName="Forza Horizon 5" SplashScreenImage="SplashScreen.png" StoreLogo="Logo.png" />
</Game>
"#;
        let cfg = parse_microsoft_game_config(xml).expect("valid config");
        assert_eq!(cfg.identity_name, "PlaygroundGames.ForzaHorizon5");
        assert_eq!(cfg.display_name, "Forza Horizon 5");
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
}
