//! The settings in one file, to find them again on another PC.
//!
//! The keys are encrypted with a password of the user: those of the settings file only open on this PC. The
//! screens, the sound outputs and the start with Windows belong to a PC, and never come from the file.

use crate::password_lock::Locked;
use crate::pictures::{self, Drawn};
use crate::settings::{GlobalTvProfile, PersistedState};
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
        settings.igdb.client_secret = self.igdb;
        if settings.igdb.client_secret.is_empty() && here.igdb.is_complete() {
            settings.igdb = here.igdb.clone();
        }
    }
}

/// Without a password, the keys are left out.
pub fn export(settings: &PersistedState, page: Page, password: &str, now: u64) -> Result<String, String> {
    export_with(settings, page, password, now, pictures::load)
}

fn export_with(
    settings: &PersistedState,
    page: Page,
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
    serde_json::from_value(value).map_err(|e| crate::lang::logged(e, unknown()))
}

impl Transfer {
    pub fn has_keys(&self) -> bool {
        self.keys.is_some()
    }

    /// The settings to use on this PC, which has those of `here`. Pictures still have the names of the file.
    /// Without a password, the keys of the file are left aside.
    pub fn settings_for(
        &self,
        here: &PersistedState,
        password: &str,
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
        // A file from elsewhere never chooses what runs on this PC
        for launch in new.game_launch.values_mut() {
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
        let is_here = |path: &String| path.is_empty() || exists(path);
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
        }
        for site in &mut settings.media_sites {
            site.image = names.get(&site.image).cloned().unwrap_or_default();
        }
        names.into_values().collect()
    }
}

/// Pictures brought by the user that these settings show.
pub fn picture_ids(settings: &PersistedState) -> HashSet<String> {
    let avatars = settings.players.iter().filter_map(|p| pictures::id_of_avatar(p.avatar.as_deref()));
    let covers = settings.media_sites.iter().map(|s| s.image.as_str());
    avatars.chain(covers).filter(|id| pictures::is_id(id)).map(str::to_string).collect()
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
    use crate::settings::{GameTvOverride, MediaSite, Player, OWNER};

    const PASSWORD: &str = "canapé et manette";

    fn from_another_pc() -> PersistedState {
        let mut s = PersistedState::default();
        s.global_profile.target_display = "other-tv".into();
        s.global_profile.start_with_windows = true;
        s.global_profile.clips_seconds = 120;
        s.global_profile.steamgriddb_api_key = Some("clé-sgdb".into());
        s.retro_account.user = "ailleurs".into();
        s.retro_account.api_key = "clé-retro".into();
        s.favorite_game_ids = vec!["steam:1".into()];
        s.players = vec![Player { id: OWNER.into(), name: "A".into(), avatar: Some("own:18f3a".into()), ..Default::default() }];
        s.media_sites = vec![
            MediaSite { id: "a".into(), name: "Arte".into(), url: "https://arte.tv".into(), image: "18f3b".into() },
            MediaSite { id: "b".into(), name: "X".into(), url: "file:///c:/x".into(), image: String::new() },
        ];
        s
    }

    fn exported(password: &str) -> String {
        let page = Page::from([("vesper.prefs".into(), "{}".into())]);
        let picture = |id: &str| Some(Drawn { poster: format!("image {id}"), wide: None });
        export_with(&from_another_pc(), page, password, 42, picture).unwrap()
    }

    fn adopt(file: &Transfer, here: &PersistedState, password: &str) -> Result<PersistedState, String> {
        file.settings_for(here, password, &["speakers".into()], |path| path == "here.exe")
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
        let text = export_with(&there, page(&[("vesper.prefs", "there")]), "", 0, |_| None).unwrap();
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
        let file = read(&export_with(&there, Page::new(), "", 0, |_| None).unwrap()).unwrap();
        let new = adopt(&file, &here, "").unwrap();
        assert_eq!(new.game_launch, [("a".to_string(), launch("-there", "here.exe"))].into());
    }

    #[test]
    fn what_does_not_exist_here_gives_way() {
        let mut there = PersistedState::default();
        for (game, output) in [("a", "speakers"), ("b", "headset"), ("c", "keep")] {
            let chosen = GameTvOverride { audio_device_id: Some(output.into()), ..Default::default() };
            there.game_overrides.insert(game.into(), chosen);
        }
        for (system, path) in [("nes", "here.exe"), ("snes", "gone.exe"), ("ps1", "gone.exe"), ("n64", "")] {
            there.emulation.emulators.insert(system.into(), path.into());
        }
        let mut here = PersistedState::default();
        here.emulation.emulators.insert("snes".into(), "mine.exe".into());
        here.emulation.emulators.insert("nes".into(), "mine.exe".into());
        let file = read(&export_with(&there, Page::new(), "", 0, |_| None).unwrap()).unwrap();
        let new = adopt(&file, &here, "").unwrap();
        assert!(new.game_overrides.contains_key("a") && new.game_overrides.contains_key("c"));
        assert!(!new.game_overrides.contains_key("b"));
        let emulators: Vec<_> = new.emulation.emulators.iter().map(|(s, p)| (s.as_str(), p.as_str())).collect();
        assert_eq!(emulators, [("n64", ""), ("nes", "here.exe"), ("snes", "mine.exe")]);
    }

    #[test]
    fn pictures_get_a_new_name_and_a_lost_one_is_forgotten() {
        let mut file = read(&exported("")).unwrap();
        file.pictures.remove("18f3b");
        let mut new = adopt(&file, &PersistedState::default(), "").unwrap();
        let saved = file.save_pictures_with(&mut new, |drawn| {
            assert_eq!(drawn.poster, "image 18f3a");
            Ok("abc".into())
        });
        assert_eq!(saved, ["abc"]);
        assert_eq!(new.players[0].avatar.as_deref(), Some("own:abc"));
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
