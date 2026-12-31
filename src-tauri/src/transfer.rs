//! The settings in one file, to find them again on another PC.
//!
//! The keys are encrypted with a password of the user: those of the settings file only open on this PC. The
//! screens, the sound outputs and the start with Windows belong to a PC, and never come from the file.
//! Neither do its programs, unless the user has seen them and agreed: the file may come from anyone.

use crate::password_lock::Locked;
use crate::pictures::{self, Drawn};
use crate::play::Session;
use crate::settings::{GlobalTvProfile, Layout, ManualGameEntry, PersistedState, Player};
use crate::switcher::{normalize_windows_path, process_path_matches_folder};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::path::PathBuf;

const APP: &str = "vesper-settings";
/// Pictures included
pub const MAX_BYTES: u64 = 200 * 1024 * 1024;

/// What the page keeps by itself: name -> value
pub type Page = BTreeMap<String, String>;

#[derive(Clone, Serialize, Deserialize)]
pub struct Transfer {
    app: String,
    /// Version of Vesper that wrote the file
    version: String,
    /// Seconds since 1970
    pub exported_at: u64,
    settings: PersistedState,
    #[serde(default)]
    pub page: Page,
    #[serde(default)]
    pictures: BTreeMap<String, Drawn>,
    #[serde(default)]
    keys: Option<Locked>,
    #[serde(default)]
    sessions: Vec<Session>,
}

/// What the file would let Vesper open on this PC.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Brought {
    /// Game or console, empty for a folder of the network
    pub title: String,
    /// With its arguments, or those added to a game alone
    pub path: String,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Keys {
    steamgriddb: String,
    retroachievements: String,
    xbox: String,
    igdb: String,
}

impl Keys {
    /// Leaves the settings without any key.
    fn take_from(settings: &mut PersistedState) -> Self {
        // Opens the whole EA account: not written in a file, even locked
        settings.ea_account = Default::default();
        // Four digits are quickly found in a file: the codes of the profiles stay on this PC
        settings.players.iter_mut().for_each(|p| p.code = Default::default());
        Self {
            steamgriddb: settings.global_profile.steamgriddb_api_key.take().unwrap_or_default(),
            retroachievements: std::mem::take(&mut settings.retro_account.api_key),
            xbox: std::mem::take(&mut settings.xbox_account.api_key),
            igdb: std::mem::take(&mut settings.igdb.client_secret),
        }
    }

    fn is_empty(&self) -> bool {
        [&self.steamgriddb, &self.retroachievements, &self.xbox, &self.igdb].iter().all(|key| key.is_empty())
    }

    /// A key that is not in the file leaves the one of this PC, with the account it belongs to.
    fn put_in(self, settings: &mut PersistedState, here: &PersistedState) {
        settings.global_profile.steamgriddb_api_key = Some(self.steamgriddb)
            .filter(|key| !key.is_empty())
            .or_else(|| here.global_profile.steamgriddb_api_key.clone());
        settings.retro_account.api_key = self.retroachievements;
        if settings.retro_account.api_key.is_empty() && here.retro_account.is_complete() {
            settings.retro_account = here.retro_account.clone();
        }
        settings.xbox_account.api_key = self.xbox;
        if settings.xbox_account.api_key.is_empty() {
            settings.xbox_account = here.xbox_account.clone();
        }
        settings.ea_account = here.ea_account.clone();
        for player in &mut settings.players {
            if let Some(known) = here.players.iter().find(|p| p.id == player.id) {
                player.code = known.code.clone();
            }
        }
        settings.igdb.client_secret = self.igdb;
        if settings.igdb.client_secret.is_empty() && here.igdb.is_complete() {
            settings.igdb = here.igdb.clone();
        }
    }
}

/// Without a password, the keys are left out.
pub fn export(
    settings: &PersistedState,
    page: Page,
    sessions: Vec<Session>,
    password: &str,
    now: u64,
) -> Result<String, String> {
    export_with(settings, page, sessions, password, now, pictures::load)
}

fn export_with(
    settings: &PersistedState,
    page: Page,
    sessions: Vec<Session>,
    password: &str,
    now: u64,
    picture: impl Fn(&str) -> Option<Drawn>,
) -> Result<String, String> {
    let mut settings = settings.clone();
    settings.page.clear(); // the page says what is worth taking elsewhere
    let keys = Keys::take_from(&mut settings);
    let keys = if password.is_empty() || keys.is_empty() {
        None
    } else {
        let plain = serde_json::to_vec(&keys).map_err(crate::lang::technical)?;
        Some(Locked::new(&plain, password)?)
    };
    let pictures = picture_ids(&settings).into_iter().filter_map(|id| Some((id.clone(), picture(&id)?))).collect();
    let file = Transfer {
        app: APP.to_string(),
        version: env!("CARGO_PKG_VERSION").to_string(),
        exported_at: now,
        settings,
        page,
        pictures,
        keys,
        sessions,
    };
    serde_json::to_string_pretty(&file).map_err(crate::lang::technical)
}

/// The settings of before an import, a file that can be imported in turn.
pub fn backup_path() -> PathBuf {
    crate::settings::data_dir().join("reglages-avant-import.json")
}

fn version_numbers(version: &str) -> Option<[u32; 3]> {
    let mut parts = version.split(['-', '+']).next()?.split('.').map(|n| n.parse().ok());
    Some([parts.next()??, parts.next()??, parts.next()??])
}

pub fn read(text: &str) -> Result<Transfer, String> {
    let unknown = || tr!("Ce fichier ne contient pas de réglages de Vesper.");
    let text = text.trim_start_matches('\u{feff}');
    let value: serde_json::Value = serde_json::from_str(text).map_err(|_| unknown())?;
    if value["app"] != APP {
        return Err(unknown());
    }
    // Before the rest: what a later version wrote may not be readable here
    let written_by = value["version"].as_str().and_then(version_numbers).ok_or_else(unknown)?;
    if Some(written_by) > version_numbers(env!("CARGO_PKG_VERSION")) {
        return Err(tr!("Ce fichier vient d’une version plus récente de Vesper. Mettez Vesper à jour, puis réessayez."));
    }
    let mut file: Transfer = serde_json::from_value(value).map_err(|e| crate::lang::logged(e, unknown()))?;
    file.settings.global_profile.name_gestures();
    Ok(file)
}

/// The path in full when it is on a drive, `C:\Jeux\jeu.exe`. Only reads the text: looking for a file on another
/// computer would already tell it who is logged in here.
fn on_a_drive(path: &str) -> Option<String> {
    let has_drive = |path: &str| matches!(path.as_bytes(), [letter, b':', b'\\' | b'/', _, ..] if letter.is_ascii_alphabetic());
    let path = path.trim();
    let full = has_drive(path).then(|| std::path::absolute(path).ok())??.to_string_lossy().into_owned();
    has_drive(&full).then_some(full)
}

/// The tools of Windows can do anything with the right arguments, and none is a game.
fn may_be_brought(program: &str) -> bool {
    let windows = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".to_string());
    on_a_drive(program).is_some_and(|path| !process_path_matches_folder(&path, &windows))
}

fn is_same_path(a: &str, b: &str) -> bool {
    normalize_windows_path(a) == normalize_windows_path(b)
}

/// What this PC already opens needs no question.
struct Known<'a>(&'a PersistedState);

impl Known<'_> {
    fn game(&self, game: &ManualGameEntry) -> bool {
        self.0.manual_games.iter().any(|g| {
            is_same_path(&g.exe_path, &game.exe_path)
                && g.arguments == game.arguments
                && g.working_dir == game.working_dir
        })
    }

    fn emulator(&self, path: &str) -> bool {
        let chosen = self.0.emulation.emulators.values().chain(self.0.emulation.per_game.values());
        chosen.chain(self.0.emulation_found.emulators.iter().map(|e| &e.path)).any(|p| is_same_path(p, path))
    }

    /// Arguments can make a game open a file, or reach another computer.
    fn arguments(&self, game_id: &str, arguments: &str) -> bool {
        let here = self.0.game_launch.get(game_id).map_or("", |launch| &launch.arguments);
        arguments.trim().is_empty() || here.trim() == arguments.trim()
    }

    fn folder(&self, path: &str) -> bool {
        self.0.watched_folders.iter().chain(&self.0.emulation.folders).any(|p| is_same_path(p, path))
    }
}

impl Transfer {
    pub fn has_keys(&self) -> bool {
        self.keys.is_some()
    }

    /// Sessions of the PC of the file.
    pub fn sessions(&self, now: u64) -> Vec<Session> {
        self.sessions.iter().filter(|s| s.is_plausible(now)).cloned().collect()
    }

    /// Everything the user has to agree to, which `settings_for` leaves out otherwise. `name`: title of a game
    /// of this PC.
    pub fn brings(
        &self,
        here: &PersistedState,
        name: impl Fn(&str) -> Option<String>,
        exists: impl Fn(&str) -> bool,
    ) -> Vec<Brought> {
        let known = Known(here);
        let games = self.settings.manual_games.iter().filter(|g| !known.game(g) && may_be_brought(&g.exe_path));
        let mut all: Vec<Brought> = games
            .map(|g| {
                let arguments = g.arguments.as_deref().unwrap_or_default();
                Brought { title: g.title.clone(), path: format!("{} {arguments}", g.exe_path).trim().to_string() }
            })
            .collect();

        let emulation = &self.settings.emulation;
        let of_consoles = emulation.emulators.iter().map(|(system, path)| {
            (crate::emulation::system_display_name(system).unwrap_or_default().to_string(), path)
        });
        let of_games = emulation.per_game.values().map(|path| (String::new(), path));
        for (title, path) in of_consoles.chain(of_games) {
            let seen = all.iter().any(|b| is_same_path(&b.path, path));
            if !seen && !known.emulator(path) && may_be_brought(path) && exists(path) {
                all.push(Brought { title, path: path.clone() });
            }
        }

        let mut added: Vec<Brought> = self
            .settings
            .game_launch
            .iter()
            .filter(|(id, launch)| !known.arguments(id, &launch.arguments))
            .map(|(id, launch)| Brought {
                title: name(id).unwrap_or_else(|| id.clone()),
                path: launch.arguments.trim().to_string(),
            })
            .collect();
        added.sort_by(|a, b| a.title.cmp(&b.title));
        all.extend(added);

        for folder in self.settings.watched_folders.iter().chain(&emulation.folders) {
            let seen = all.iter().any(|b| is_same_path(&b.path, folder));
            if !seen && !known.folder(folder) && on_a_drive(folder).is_none() {
                all.push(Brought { title: String::new(), path: folder.clone() });
            }
        }
        all
    }

    /// The settings to use on this PC, which has those of `here`. Pictures still have the names of the file.
    /// Without a password, the keys of the file are left aside. `agreed`: the user accepts what `brings` told.
    pub fn settings_for(
        &self,
        here: &PersistedState,
        password: &str,
        agreed: bool,
        sound_outputs: &[String],
        exists: impl Fn(&str) -> bool,
    ) -> Result<PersistedState, String> {
        let keys = match &self.keys {
            Some(locked) if !password.is_empty() => {
                serde_json::from_slice(&locked.open(password)?).map_err(crate::lang::technical)?
            }
            _ => Keys::default(),
        };
        let mut new = self.settings.clone().checked();
        Keys::take_from(&mut new);
        keys.put_in(&mut new, here);
        new.global_profile = of_this_pc(new.global_profile, &here.global_profile);
        new.language = here.language.clone();
        new.page = here.page.clone();
        new.page.extend(self.page.clone());
        crate::page_store::check(&new.page)?;
        new.confirmed_tv_settings = here.confirmed_tv_settings.clone();
        new.emulation_found = here.emulation_found.clone();

        for chosen in new.game_overrides.values_mut() {
            chosen.audio_device_id.take_if(|id| {
                id != "keep" && id != crate::audio::TV_AUTO && !sound_outputs.contains(id)
            });
        }
        new.game_overrides.retain(|_, chosen| !chosen.is_empty());

        let known = Known(here);
        if agreed || !self.settings.manual_games.iter().any(|g| !known.game(g)) {
            new.manual_games.retain(|g| known.game(g) || may_be_brought(&g.exe_path));
        } else {
            new.manual_games.clone_from(&here.manual_games);
        }
        for game in new.manual_games.iter_mut().filter(|g| !known.game(g)) {
            for path in [&mut game.working_dir, &mut game.cover_path, &mut game.install_dir] {
                path.take_if(|path| on_a_drive(path).is_none());
            }
        }
        for folders in [&mut new.watched_folders, &mut new.emulation.folders] {
            folders.retain(|path| agreed || known.folder(path) || on_a_drive(path).is_some());
        }

        // The programs around a game never come from the file, its arguments only once agreed to
        for (game, launch) in &mut new.game_launch {
            if !agreed && !known.arguments(game, &launch.arguments) {
                launch.arguments = here.game_launch.get(game).map(|l| l.arguments.clone()).unwrap_or_default();
            }
            launch.arguments = launch.arguments.trim().to_string();
            launch.before.clear();
            launch.after.clear();
        }
        for (game, launch) in &here.game_launch {
            let kept = new.game_launch.entry(game.clone()).or_default();
            kept.before.clone_from(&launch.before);
            kept.after.clone_from(&launch.after);
        }
        new.game_launch.retain(|_, launch| !launch.is_empty());

        // An empty path is a choice: no emulator for this console
        let is_here = |path: &String| {
            path.is_empty() || ((known.emulator(path) || (agreed && may_be_brought(path))) && exists(path))
        };
        new.emulation.per_game.retain(|_, path| is_here(path));
        new.emulation.emulators.retain(|_, path| is_here(path));
        for (system, path) in &here.emulation.emulators {
            new.emulation.emulators.entry(system.clone()).or_insert_with(|| path.clone());
        }
        Ok(new)
    }

    /// Keeps the pictures of the file on this PC, under new names. Returns those names.
    pub fn save_pictures(&self, settings: &mut PersistedState) -> Vec<String> {
        self.save_pictures_with(settings, pictures::save)
    }

    fn save_pictures_with(
        &self,
        settings: &mut PersistedState,
        save: impl Fn(&Drawn) -> Result<String, String>,
    ) -> Vec<String> {
        let mut names = BTreeMap::new();
        for id in picture_ids(settings) {
            match self.pictures.get(&id).map(&save) {
                Some(Ok(name)) => {
                    names.insert(id, name);
                }
                Some(Err(e)) => crate::logs::error(format!("Image du fichier de réglages laissée de côté : {e}")),
                None => {}
            }
        }
        for player in &mut settings.players {
            if let Some(id) = pictures::id_of_avatar(player.avatar.as_deref()) {
                player.avatar = names.get(id).map(|name| pictures::avatar_of(name));
            }
            if let Some(look) = &mut player.look {
                look.picture = names.get(&look.picture).cloned().unwrap_or_default();
            }
        }
        // The layout of the one who plays is kept apart from the players
        for layout in settings.players.iter_mut().map(|p| &mut p.layout).chain([&mut settings.layout]) {
            layout.banner_picture = names.get(&layout.banner_picture).cloned().unwrap_or_default();
        }
        for site in &mut settings.media_sites {
            site.image = names.get(&site.image).cloned().unwrap_or_default();
        }
        names.into_values().collect()
    }
}

/// Those of one player: their profile picture, their wallpaper and their banner. The banner of the one who
/// plays is in `PersistedState::layout`.
pub fn pictures_of_player(player: &Player) -> impl Iterator<Item = &str> {
    let wallpaper = player.look.as_ref().map(|look| look.picture.as_str()).filter(|id| !id.is_empty());
    pictures::id_of_avatar(player.avatar.as_deref()).into_iter().chain(wallpaper).chain(banner_of(&player.layout))
}

/// The banner a player brought.
pub fn banner_of(layout: &Layout) -> Option<&str> {
    Some(layout.banner_picture.as_str()).filter(|id| !id.is_empty())
}

/// Pictures brought by the user that these settings show.
pub fn picture_ids(settings: &PersistedState) -> HashSet<String> {
    let players = settings.players.iter().flat_map(pictures_of_player);
    let covers = settings.media_sites.iter().map(|s| s.image.as_str());
    players.chain(covers).chain(banner_of(&settings.layout)).filter(|id| pictures::is_id(id)).map(str::to_string).collect()
}

/// The choices of the file, with the screens, the sound and the start of this PC.
fn of_this_pc(file: GlobalTvProfile, here: &GlobalTvProfile) -> GlobalTvProfile {
    let here = here.clone();
    let on_tv = !here.handheld_mode && !here.desktop_only;
    GlobalTvProfile {
        target_display: here.target_display,
        target_display_name: here.target_display_name,
        multi_monitor_mode: here.multi_monitor_mode,
        resolution: here.resolution,
        refresh_hz: here.refresh_hz,
        hdr_mode: here.hdr_mode,
        dpi_scale: here.dpi_scale,
        tv_margin: here.tv_margin,
        audio_device_id: here.audio_device_id,
        stream_profile: here.stream_profile,
        handheld_mode: here.handheld_mode,
        desktop_only: here.desktop_only,
        // Without a TV, the question would make no sense
        desktop_launch_mode: if on_tv { file.desktop_launch_mode } else { here.desktop_launch_mode },
        custom_playnite_path: here.custom_playnite_path,
        clips_folder: here.clips_folder,
        clips_old_folders: here.clips_old_folders,
        start_with_windows: here.start_with_windows,
        start_in_foreground: here.start_in_foreground,
        start_on_tv: here.start_on_tv,
        setup_completed: here.setup_completed,
        tour_completed: here.tour_completed,
        last_seen_version: here.last_seen_version,
        profile_version: here.profile_version,
        ..file
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{GameTvOverride, MediaSite, OWNER};

    const HERE: &str = r"D:\Emu\here.exe";

    const PASSWORD: &str = "canapé et manette";

    fn from_another_pc() -> PersistedState {
        let mut s = PersistedState::default();
        s.global_profile.target_display = "other-tv".into();
        s.global_profile.start_with_windows = true;
        s.global_profile.clips_seconds = 120;
        s.global_profile.clips_folder = r"Z:\Ailleurs".into();
        s.global_profile.clips_old_folders = vec![r"Y:\Avant".into()];
        s.global_profile.steamgriddb_api_key = Some("clé-sgdb".into());
        s.retro_account.user = "ailleurs".into();
        s.retro_account.api_key = "clé-retro".into();
        s.favorite_game_ids = vec!["steam:1".into()];
        let look = Some(crate::themes::Look { wallpaper: "own".into(), picture: "18f3c".into(), ..Default::default() });
        s.players = vec![Player { id: OWNER.into(), name: "A".into(), avatar: Some("own:18f3a".into()), look, ..Default::default() }];
        // The one who plays has their layout apart from the players
        s.layout.banner_picture = "18f3d".into();
        let layout = Layout { banner_picture: "18f3e".into(), ..Default::default() };
        s.players.push(Player { id: "p2".into(), name: "B".into(), layout, ..Default::default() });
        s.media_sites = vec![
            MediaSite { id: "a".into(), name: "Arte".into(), url: "https://arte.tv".into(), image: "18f3b".into(), ..Default::default() },
            MediaSite { id: "b".into(), name: "X".into(), url: "file:///c:/x".into(), ..Default::default() },
        ];
        s
    }

    fn exported(password: &str) -> String {
        let page = Page::from([("vesper.prefs".into(), "{}".into())]);
        let picture = |id: &str| Some(Drawn { poster: format!("image {id}"), wide: None });
        export_with(&from_another_pc(), page, vec![session(1000, 90)], password, 42, picture).unwrap()
    }

    fn session(start: u64, seconds: u64) -> Session {
        Session { game_id: "steam:1".into(), title: "Jeu".into(), start, seconds, player: String::new() }
    }

    fn file_of(settings: &PersistedState) -> Transfer {
        read(&export_with(settings, Page::new(), Vec::new(), "", 0, |_| None).unwrap()).unwrap()
    }

    fn is_here(path: &str) -> bool {
        assert!(!path.starts_with(['\\', '/']), "another computer is never asked: {path}");
        path == HERE
    }

    fn no_name(_: &str) -> Option<String> {
        None
    }

    fn adopt(file: &Transfer, here: &PersistedState, password: &str) -> Result<PersistedState, String> {
        file.settings_for(here, password, true, &["speakers".into()], is_here)
    }

    fn game(exe_path: &str) -> ManualGameEntry {
        ManualGameEntry {
            id: format!("manual:{exe_path}"),
            title: "Celeste".into(),
            exe_path: exe_path.into(),
            arguments: Some("-windowed".into()),
            working_dir: None,
            cover_path: None,
            install_dir: None,
        }
    }

    #[test]
    fn programs_of_the_file_wait_for_an_agreement() {
        let mut there = PersistedState::default();
        there.manual_games = vec![game(r"D:\Jeux\Celeste.exe"), game(r"D:\Jeux\Known.exe")];
        there.emulation.emulators.insert("ds".into(), HERE.into());
        there.emulation.per_game.insert("rom:1".into(), HERE.into());
        there.watched_folders = vec![r"E:\Jeux".into(), r"\\NAS\Jeux".into()];
        there.emulation.folders = vec![r"\\nas\jeux\".into(), r"\\NAS\Roms".into()];
        let mut here = PersistedState::default();
        here.manual_games = vec![game(r"d:\jeux\known.exe"), game(r"D:\Jeux\Mine.exe")];
        here.emulation.folders = vec![r"\\nas\roms".into()];
        let file = file_of(&there);

        let brought = file.brings(&here, no_name, is_here);
        let shown: Vec<_> = brought.iter().map(|b| (b.title.as_str(), b.path.as_str())).collect();
        let expected =
            [("Celeste", r"D:\Jeux\Celeste.exe -windowed"), ("Nintendo DS", HERE), ("", r"\\NAS\Jeux")];
        assert_eq!(shown, expected, "each one once, and nothing this PC already opens");

        let refused = file.settings_for(&here, "", false, &[], is_here).unwrap();
        assert_eq!(refused.manual_games, here.manual_games);
        assert!(refused.emulation.emulators.is_empty() && refused.emulation.per_game.is_empty());
        assert_eq!(refused.watched_folders, [r"E:\Jeux"]);
        assert_eq!(refused.emulation.folders, [r"\\NAS\Roms"]);

        let agreed = file.settings_for(&here, "", true, &[], is_here).unwrap();
        assert_eq!(agreed.manual_games, there.manual_games);
        assert_eq!(agreed.emulation, there.emulation);
        assert_eq!(agreed.watched_folders, there.watched_folders);
        assert!(file.brings(&agreed, no_name, is_here).is_empty(), "the same file again asks nothing");
    }

    #[test]
    fn a_tool_of_windows_or_a_program_from_elsewhere_is_never_taken() {
        let windows = std::env::var("SystemRoot").unwrap();
        let tool = format!(r"{windows}\System32\cmd.exe");
        for path in [
            tool.as_str(),
            &tool.replace('\\', "/"),
            &tool.to_uppercase(),
            &format!(r"{}\Jeux\..\Windows\System32\cmd.exe", &windows[..2]),
            &format!(r"{windows}.\System32\cmd.exe"),
            r"\\ailleurs\partage\jeu.exe",
            "//ailleurs/partage/jeu.exe",
            r"\\?\UNC\ailleurs\partage\jeu.exe",
            r"\\.\C:\Jeux\jeu.exe",
            r"C:jeu.exe",
            "jeu.exe",
            "",
        ] {
            let mut there = PersistedState::default();
            there.manual_games = vec![game(path)];
            there.emulation.emulators.insert("ds".into(), path.into());
            let file = file_of(&there);
            let nothing = PersistedState::default();
            let everything_exists = |path: &str| {
                is_here(path);
                true
            };
            assert!(file.brings(&nothing, no_name, everything_exists).is_empty(), "{path}");
            let new = file.settings_for(&nothing, "", true, &[], everything_exists).unwrap();
            assert!(new.manual_games.is_empty(), "{path}");
            assert!(new.emulation.emulators.values().all(|p| p.is_empty()), "{path}");
        }
    }

    #[test]
    fn a_game_of_the_file_never_leads_to_another_computer() {
        let mut there = PersistedState::default();
        let mut odd = game(r"D:\Jeux\Celeste.exe");
        odd.cover_path = Some(r"\\ailleurs\partage\a.png".into());
        odd.working_dir = Some("//ailleurs/partage".into());
        odd.install_dir = Some(r"D:\Jeux".into());
        there.manual_games = vec![odd];
        let new = adopt(&file_of(&there), &PersistedState::default(), "").unwrap();
        let taken = &new.manual_games[0];
        assert_eq!((&taken.cover_path, &taken.working_dir), (&None, &None));
        assert_eq!(taken.install_dir.as_deref(), Some(r"D:\Jeux"));
    }

    #[test]
    fn sessions_travel_too() {
        let file = read(&exported("")).unwrap();
        assert_eq!(file.sessions(5000), [session(1000, 90)]);
        assert!(file.sessions(1000).is_empty(), "not from the future");
        let earlier = exported("").replace("\"sessions\"", "\"unknown\"");
        assert!(read(&earlier).unwrap().sessions(5000).is_empty(), "a file of an earlier version");
    }

    #[test]
    fn choices_travel_but_not_the_screens_nor_the_start() {
        let file = read(&exported("")).unwrap();
        assert_eq!((file.exported_at, file.page.len(), file.has_keys()), (42, 1, false));
        let mut here = PersistedState::default();
        here.global_profile.target_display = "my-tv".into();
        here.global_profile.setup_completed = true;
        let new = adopt(&file, &here, "").unwrap();
        assert_eq!(new.global_profile.target_display, "my-tv");
        assert!(new.global_profile.setup_completed && !new.global_profile.start_with_windows);
        assert_eq!(new.global_profile.clips_seconds, 120);
        assert!(new.global_profile.clips_folder.is_empty() && new.global_profile.clips_old_folders.is_empty());
        assert_eq!(new.favorite_game_ids, ["steam:1"]);
        assert_eq!(new.media_sites.len(), 1, "an address that is not a website is refused");
    }

    #[test]
    fn keys_only_leave_encrypted_and_only_open_with_the_password() {
        for text in [exported(""), exported(PASSWORD)] {
            assert!(!text.contains("clé-sgdb") && !text.contains("clé-retro"));
        }
        let file = read(&exported(PASSWORD)).unwrap();
        assert!(file.has_keys());
        let here = PersistedState::default();
        assert!(adopt(&file, &here, "autre mot de passe").is_err());
        let new = adopt(&file, &here, PASSWORD).unwrap();
        assert_eq!(new.global_profile.steamgriddb_api_key.as_deref(), Some("clé-sgdb"));
        assert_eq!(new.retro_account.api_key, "clé-retro");
    }

    #[test]
    fn the_ea_account_never_travels() {
        let ea = |session: &str| crate::settings::EaAccount { name: "n".into(), player: "p".into(), session: session.into() };
        let mut there = from_another_pc();
        there.ea_account = ea("session-ea");
        let text = export_with(&there, Page::new(), Vec::new(), "mot de passe", 0, |_| None).unwrap();
        assert!(!text.contains("session-ea"));
        assert_eq!(read(&text).unwrap().settings.ea_account, Default::default());

        let (mut settings, mut here) = (there, PersistedState::default());
        here.ea_account = ea("ici");
        let keys = Keys::take_from(&mut settings);
        keys.put_in(&mut settings, &here);
        assert_eq!(settings.ea_account, here.ea_account);
    }

    #[test]
    fn the_codes_of_the_profiles_never_travel() {
        let coded = |digits: &str| {
            let code = crate::player_code::Code { digits: digits.into(), ..Default::default() };
            let player = Player { id: OWNER.into(), name: "A".into(), code, ..Default::default() };
            PersistedState { players: vec![player], ..Default::default() }
        };
        let text = export(&coded("8642"), Page::new(), Vec::new(), "secret", 5).unwrap();
        assert!(!text.contains("8642"));
        let forged = text.replace("\"digits\": \"\"", "\"digits\": \"9753\"");
        assert_ne!(forged, text);
        for here in ["1234", ""] {
            let new = read(&forged).unwrap().settings_for(&coded(here), "", true, &[], |_| true).unwrap();
            assert_eq!(new.players[0].code.digits, here);
        }
    }

    #[test]
    fn without_the_keys_of_the_file_those_of_this_pc_stay() {
        let mut here = PersistedState::default();
        here.global_profile.steamgriddb_api_key = Some("ici".into());
        here.retro_account.user = "moi".into();
        here.retro_account.api_key = "ici aussi".into();
        here.igdb.client_secret = "seule".into();
        let new = adopt(&read(&exported(PASSWORD)).unwrap(), &here, "").unwrap();
        assert_eq!(new.global_profile.steamgriddb_api_key.as_deref(), Some("ici"));
        assert_eq!(new.retro_account, here.retro_account, "the name goes with its key");
        let new = adopt(&read(&exported(PASSWORD)).unwrap(), &PersistedState::default(), "").unwrap();
        assert_eq!((new.retro_account.user.as_str(), new.retro_account.api_key.as_str()), ("ailleurs", ""));
    }

    #[test]
    fn what_the_page_keeps_goes_with_the_settings() {
        let page = |pairs: &[(&str, &str)]| -> Page { pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect() };
        let mut there = PersistedState::default();
        there.page = page(&[("vesper.prefs", "there"), ("vesper.night", "there")]);
        let mut here = PersistedState::default();
        here.page = page(&[("vesper.prefs", "here"), ("vesper.searches", "here")]);
        let text = export_with(&there, page(&[("vesper.prefs", "there")]), Vec::new(), "", 0, |_| None).unwrap();
        let new = adopt(&read(&text).unwrap(), &here, "").unwrap();
        assert_eq!(new.page, page(&[("vesper.prefs", "there"), ("vesper.searches", "here")]));
    }

    #[test]
    fn programs_around_a_game_stay_those_of_this_pc() {
        let launch = |arguments: &str, before: &str| crate::game_launch::GameLaunch {
            arguments: arguments.into(),
            before: before.into(),
            after: String::new(),
        };
        let mut there = PersistedState::default();
        there.game_launch.insert("a".into(), launch("-there", "there.exe"));
        there.game_launch.insert("b".into(), launch("", "there.exe"));
        let mut here = PersistedState::default();
        here.game_launch.insert("a".into(), launch("-here", "here.exe"));
        let file = file_of(&there);
        let new = adopt(&file, &here, "").unwrap();
        assert_eq!(new.game_launch, [("a".to_string(), launch("-there", "here.exe"))].into());
    }

    #[test]
    fn arguments_of_the_file_wait_for_an_agreement() {
        let launch = |arguments: &str| crate::game_launch::GameLaunch { arguments: arguments.into(), ..Default::default() };
        let mut there = PersistedState::default();
        for (game, arguments) in [("steam:1", "-exec \\\\ailleurs\\a.cfg"), ("steam:2", "-same"), ("steam:3", "-gone"), ("steam:4", " ")] {
            there.game_launch.insert(game.into(), launch(arguments));
        }
        let mut here = PersistedState::default();
        here.game_launch.insert("steam:1".into(), launch("-mine"));
        here.game_launch.insert("steam:2".into(), launch("-same"));
        let file = file_of(&there);

        let name = |id: &str| (id == "steam:1").then(|| "Portal 2".to_string());
        let shown: Vec<_> = file.brings(&here, name, is_here).into_iter().map(|b| (b.title, b.path)).collect();
        let expected = [("Portal 2", r"-exec \\ailleurs\a.cfg"), ("steam:3", "-gone")];
        assert_eq!(shown, expected.map(|(title, path)| (title.to_string(), path.to_string())));

        let refused = file.settings_for(&here, "", false, &[], is_here).unwrap();
        assert_eq!(refused.game_launch, here.game_launch);
        let agreed = file.settings_for(&here, "", true, &[], is_here).unwrap();
        assert_eq!(agreed.game_launch["steam:1"], there.game_launch["steam:1"]);
        assert_eq!(agreed.game_launch["steam:3"], launch("-gone"));
        assert!(file.brings(&agreed, no_name, is_here).is_empty(), "the same file again asks nothing");
    }

    #[test]
    fn what_does_not_exist_here_gives_way() {
        let mut there = PersistedState::default();
        for (game, output) in [("a", "speakers"), ("b", "headset"), ("c", "keep")] {
            let chosen = GameTvOverride { audio_device_id: Some(output.into()), ..Default::default() };
            there.game_overrides.insert(game.into(), chosen);
        }
        for (system, path) in [("nes", HERE), ("snes", r"D:\gone.exe"), ("ps1", r"D:\gone.exe"), ("n64", "")] {
            there.emulation.emulators.insert(system.into(), path.into());
        }
        let mut here = PersistedState::default();
        here.emulation.emulators.insert("snes".into(), "mine.exe".into());
        here.emulation.emulators.insert("nes".into(), "mine.exe".into());
        let new = adopt(&file_of(&there), &here, "").unwrap();
        assert!(new.game_overrides.contains_key("a") && new.game_overrides.contains_key("c"));
        assert!(!new.game_overrides.contains_key("b"));
        let emulators: Vec<_> = new.emulation.emulators.iter().map(|(s, p)| (s.as_str(), p.as_str())).collect();
        assert_eq!(emulators, [("n64", ""), ("nes", HERE), ("snes", "mine.exe")]);
    }

    #[test]
    fn pictures_get_a_new_name_and_a_lost_one_is_forgotten() {
        let mut file = read(&exported("")).unwrap();
        file.pictures.remove("18f3b");
        assert_eq!(file.pictures.len(), 4, "the profile picture, the wallpaper and the banners travel too");
        let mut new = adopt(&file, &PersistedState::default(), "").unwrap();
        let saved = file.save_pictures_with(&mut new, |drawn| {
            Ok(drawn.poster.replace("image 18f3", "abc"))
        });
        assert_eq!(saved, ["abca", "abcc", "abcd", "abce"]);
        assert_eq!(new.layout.banner_picture, "abcd");
        assert_eq!(new.players[1].layout.banner_picture, "abce");
        assert_eq!(new.players[0].avatar.as_deref(), Some("own:abca"));
        assert_eq!(new.players[0].look.as_ref().unwrap().picture, "abcc");
        assert_eq!(new.media_sites[0].image, "");
    }

    #[test]
    fn another_file_or_a_later_version_is_refused() {
        for wrong in ["", "{", "{}", r#"{"app":"autre","version":"0.1.0"}"#, r#"{"app":"vesper-settings"}"#] {
            assert!(read(wrong).is_err(), "{wrong}");
        }
        let later = |version: &str| exported("").replacen(env!("CARGO_PKG_VERSION"), version, 1);
        assert!(read(&later("99.0.0")).is_err());
        assert!(read(&later("0.1.9")).is_ok());
    }
}
