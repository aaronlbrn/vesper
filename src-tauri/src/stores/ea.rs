//! EA App: every EA installer registers an uninstall entry and leaves `__Installer\installerdata.xml`.

use super::launcher_common::{
    clean_title, installed_game, native_dir, read_text_lossy, title_from_dir,
    uninstall_entries_with, UninstallEntry,
};
use super::{DetectedGame, LaunchTarget, StoreConnector};
use std::path::Path;

pub struct EaConnector;

impl StoreConnector for EaConnector {
    fn id(&self) -> &'static str {
        "ea"
    }

    fn name(&self) -> &'static str {
        "EA App"
    }

    fn scan(&self) -> Vec<DetectedGame> {
        let mut games: Vec<DetectedGame> = Vec::new();
        for entry in uninstall_entries_with("EAInstaller") {
            if let Some(game) = ea_game_from_entry(&entry) {
                if !games.iter().any(|g| g.id == game.id) {
                    games.push(game);
                }
            }
        }
        games
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct EaInstallerData {
    pub content_ids: Vec<String>,
    pub title: Option<String>,
}

/// `(attributes, text)` of every `<tag ...>text</tag>`.
fn elements<'a>(xml: &'a str, tag: &str) -> Vec<(&'a str, &'a str)> {
    let open = format!("<{tag}");
    let close = format!("</{tag}>");
    let mut out = Vec::new();
    let mut rest = xml;
    while let Some(pos) = rest.find(&open) {
        rest = &rest[pos + open.len()..];
        if !rest.starts_with(|c: char| c.is_whitespace() || c == '>' || c == '/') {
            continue;
        }
        let Some(tag_end) = rest.find('>') else { break };
        let attrs = &rest[..tag_end];
        rest = &rest[tag_end + 1..];
        if attrs.ends_with('/') {
            continue;
        }
        let Some(end) = rest.find(&close) else { break };
        out.push((attrs, rest[..end].trim()));
        rest = &rest[end + close.len()..];
    }
    out
}

fn unescape_xml(s: &str) -> String {
    s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

/// Handles the current `<DiPManifest>` format and the older `<game><metadata><localeInfo>` one.
pub fn parse_ea_installer_data(xml: &str) -> EaInstallerData {
    let is_id = |id: &&str| {
        !id.is_empty()
            && id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
    };
    let content_ids = elements(xml, "contentIDs")
        .first()
        .map(|(_, body)| {
            elements(body, "contentID")
                .into_iter()
                .map(|(_, id)| id)
                .filter(is_id)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();

    let mut titles = elements(xml, "gameTitle");
    for (attrs, body) in elements(xml, "localeInfo") {
        if let Some((_, title)) = elements(body, "title").first() {
            titles.push((attrs, title));
        }
    }
    titles.retain(|(_, t)| !t.is_empty());
    let title = ["fr_FR", "en_US"]
        .iter()
        .find_map(|locale| titles.iter().find(|(attrs, _)| attrs.contains(locale)))
        .or_else(|| titles.first())
        .map(|(_, t)| clean_title(&unescape_xml(t)));

    EaInstallerData { content_ids, title }
}

pub fn build_ea_launch_uri(content_ids: &[String]) -> String {
    format!("origin2://game/launch?offerIds={}", content_ids.join(","))
}

fn ea_game_from_entry(entry: &UninstallEntry) -> Option<DetectedGame> {
    let install_dir = native_dir(&entry.install_location);
    if install_dir.is_empty() || !Path::new(&install_dir).is_dir() {
        return None;
    }
    let xml = read_text_lossy(
        &Path::new(&install_dir)
            .join("__Installer")
            .join("installerdata.xml"),
    )?;
    let data = parse_ea_installer_data(&xml);
    let key = data.content_ids.first()?;
    let title = Some(clean_title(&entry.display_name))
        .filter(|t| !t.is_empty())
        .or(data.title)
        .unwrap_or_else(|| title_from_dir(&install_dir));
    Some(installed_game(
        "ea",
        "EA App",
        key,
        title,
        install_dir,
        LaunchTarget::ProtocolUri {
            uri: build_ea_launch_uri(&data.content_ids),
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::super::launcher_common::temp_game_dir;
    use super::*;
    use std::fs;

    const DIP: &str = r#"<?xml version='1.0' encoding='utf-8'?>
<DiPManifest version="4.0">
  <contentIDs>
    <contentID>16425884</contentID>
    <contentID>16425885</contentID>
  </contentIDs>
  <gameTitles>
    <gameTitle locale="de_DE">EA SPORTS FC 27 DE</gameTitle>
    <gameTitle locale="en_US">Plants &amp; Zombies™</gameTitle>
  </gameTitles>
  <runtime>
    <launcher uid="1-3"><name locale="en_US">Trial</name><contentID /></launcher>
  </runtime>
</DiPManifest>"#;

    #[test]
    fn parses_current_installer_data() {
        let d = parse_ea_installer_data(DIP);
        assert_eq!(d.content_ids, ["16425884", "16425885"]);
        assert_eq!(d.title.as_deref(), Some("Plants & Zombies"));
        assert_eq!(
            build_ea_launch_uri(&d.content_ids),
            "origin2://game/launch?offerIds=16425884,16425885"
        );
    }

    #[test]
    fn parses_legacy_installer_data() {
        let xml = r#"<game gameVersion="1.0"><contentIDs><contentID>71314</contentID></contentIDs>
            <metadata><localeInfo locale="en_US"><title>Titanfall™ 2</title></localeInfo></metadata></game>"#;
        let d = parse_ea_installer_data(xml);
        assert_eq!(d.content_ids, ["71314"]);
        assert_eq!(d.title.as_deref(), Some("Titanfall 2"));
        assert_eq!(
            parse_ea_installer_data("garbage <contentIDs>"),
            EaInstallerData::default()
        );
    }

    #[test]
    fn builds_a_game_only_when_it_is_really_installed() {
        let dir = temp_game_dir("ea");
        let entry = UninstallEntry {
            display_name: "EA SPORTS FC™ 27".into(),
            install_location: format!("{}\\", dir.display()),
            ..Default::default()
        };
        assert!(ea_game_from_entry(&entry).is_none(), "no installer data");

        fs::create_dir_all(dir.join("__Installer")).unwrap();
        fs::write(dir.join("__Installer").join("installerdata.xml"), DIP).unwrap();
        let game = ea_game_from_entry(&entry).unwrap();
        assert_eq!(game.id, "ea:16425884");
        assert_eq!(game.title, "EA SPORTS FC 27");
        let _ = fs::remove_dir_all(dir);
        assert!(ea_game_from_entry(&entry).is_none(), "folder removed");
    }
}
