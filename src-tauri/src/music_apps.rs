//! Music applications installed on this PC, and the opening of the one the player chose. They are found by
//! their name in the Start menu, which holds those of the Microsoft Store as well as the others.

use crate::launch::stem;
use crate::running_game;
use serde::Serialize;
use std::sync::{Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

pub const SPOTIFY: &str = "spotify";

/// The music screen asks every second and a half; what is installed changes far less often.
const KEEP: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MusicApp {
    pub id: &'static str,
    pub name: String,
}

struct Known {
    id: &'static str,
    name: &'static str,
    /// Exact names in the Start menu, in lowercase: "Uninstall Deezer" is there too
    menu_names: &'static [&'static str],
    /// Start of its identifier in the Microsoft Store, for the names Windows translates
    package: Option<&'static str>,
}

const fn known(
    id: &'static str,
    name: &'static str,
    menu_names: &'static [&'static str],
    package: Option<&'static str>,
) -> Known {
    Known { id, name, menu_names, package }
}

/// In the order they are offered: the first one found opens until the player chooses. Spotify comes before
/// them all, see `installed`.
const CATALOG: &[Known] = &[
    known("apple_music", "Apple Music", &["apple music"], Some("appleinc.applemusic")),
    known("deezer", "Deezer", &["deezer", "deezer music"], Some("deezer.")),
    known("tidal", "TIDAL", &["tidal"], Some("wimpmusic.")),
    known("qobuz", "Qobuz", &["qobuz"], None),
    known("amazon_music", "Amazon Music", &["amazon music"], Some("amazonmobilellc.amazonmusic")),
    known("youtube_music", "YouTube Music", &["youtube music"], None),
    known("soundcloud", "SoundCloud", &["soundcloud"], None),
    known("plexamp", "Plexamp", &["plexamp"], None),
    known("cider", "Cider", &["cider"], None),
    known("itunes", "iTunes", &["itunes"], Some("appleinc.itunes")),
    known("musicbee", "MusicBee", &["musicbee"], None),
    known("foobar2000", "foobar2000", &["foobar2000", "foobar2000 (x64)"], None),
    known("aimp", "AIMP", &["aimp"], None),
    known("winamp", "Winamp", &["winamp"], None),
    known("dopamine", "Dopamine", &["dopamine"], None),
    known("vlc", "VLC", &["vlc media player", "vlc"], Some("videolan.vlc")),
    known("media_player", fr!("Lecteur multimédia"), &[], Some("microsoft.zunemusic")),
];

/// One line of the Start menu: its name, and the identifier that opens it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Entry {
    name: String,
    target: String,
}

impl Known {
    fn is(&self, entry: &Entry) -> bool {
        let name = entry.name.trim().to_lowercase();
        self.menu_names.contains(&name.as_str())
            || self.package.is_some_and(|package| {
                entry.target.contains('!') && entry.target.to_ascii_lowercase().starts_with(package)
            })
    }
}

fn find(id: &str, entries: &[Entry]) -> Option<(&'static Known, String)> {
    let app = CATALOG.iter().find(|app| app.id == id)?;
    let entry = entries.iter().find(|entry| app.is(entry))?;
    Some((app, entry.target.clone()))
}

fn list(spotify: bool, entries: &[Entry]) -> Vec<MusicApp> {
    let spotify = spotify.then(|| MusicApp { id: SPOTIFY, name: "Spotify".to_string() });
    let others = CATALOG
        .iter()
        .filter(|app| entries.iter().any(|entry| app.is(entry)))
        .map(|app| MusicApp { id: app.id, name: crate::lang::text(app.name).to_string() });
    spotify.into_iter().chain(others).collect()
}

#[derive(Default)]
struct Menu {
    /// `None` until Windows has answered once
    entries: Option<Vec<Entry>>,
    read_at: Option<Instant>,
    reading: bool,
}

static MENU: Mutex<Menu> = Mutex::new(Menu { entries: None, read_at: None, reading: false });

impl Menu {
    fn is_due(&self) -> bool {
        !self.reading && self.read_at.is_none_or(|at| at.elapsed() >= KEEP)
    }

    /// When Windows does not answer, what it said before stays.
    fn receive(&mut self, answer: Result<Vec<Entry>, String>) {
        match answer {
            Ok(entries) => self.entries = Some(entries),
            Err(e) => {
                crate::logs::error(format!("Menu Démarrer illisible : {e}"));
                self.entries.get_or_insert_default();
            }
        }
        self.read_at = Some(Instant::now());
        self.reading = false;
    }
}

fn kept_menu() -> MutexGuard<'static, Menu> {
    MENU.lock().unwrap_or_else(|e| e.into_inner())
}

/// What the Start menu holds, as last read. Windows takes a second to list it, and up to twenty on a busy
/// PC: nobody waits for it, a new reading goes on aside.
fn menu() -> Option<Vec<Entry>> {
    let mut menu = kept_menu();
    if menu.is_due() {
        menu.reading = true;
        thread::spawn(|| {
            let answer = native::start_menu().map_err(|e| e.to_string());
            kept_menu().receive(answer);
        });
    }
    menu.entries.clone()
}

/// Spotify first, then the others in the order of the catalog, and whether the others are still
/// being looked for.
pub fn installed(spotify: bool) -> (Vec<MusicApp>, bool) {
    let entries = menu();
    (list(spotify, entries.as_deref().unwrap_or_default()), entries.is_none())
}

/// Opens an application other than Spotify in front of Vesper.
pub fn open(id: &str) -> Result<(), String> {
    let Some((app, target)) = find(id, &menu().unwrap_or_default()) else {
        return Err(tr!("Cette application de musique n’est plus installée sur ce PC."));
    };
    // Some, like VLC, would open a second window
    if let Some(window) = program_of(&target).and_then(|program| {
        running_game::main_window(&running_game::pids_where(|path| stem(path) == program))
    }) {
        if running_game::put_in_front(window.handle) {
            return Ok(());
        }
    }
    native::open(&target).map_err(|e| tr!("Impossible d’ouvrir {app} : {e}", app = crate::lang::text(app.name), e))
}

/// Program of a classic application, whose identifier is often its path.
fn program_of(target: &str) -> Option<String> {
    target.to_ascii_lowercase().ends_with(".exe").then(|| stem(target))
}

#[cfg(windows)]
mod native {
    use super::Entry;
    use std::os::windows::process::CommandExt;
    use std::process::Command;
    use windows::Win32::System::Com::{CoInitializeEx, CoTaskMemFree, CoUninitialize, COINIT_APARTMENTTHREADED};
    use windows::Win32::System::Threading::CREATE_NO_WINDOW;
    use windows::Win32::UI::Shell::{
        BHID_EnumItems, FOLDERID_AppsFolder, IEnumShellItems, IShellItem, SHGetKnownFolderItem, KF_FLAG_DEFAULT,
        SIGDN, SIGDN_NORMALDISPLAY, SIGDN_PARENTRELATIVEPARSING,
    };

    pub fn start_menu() -> windows::core::Result<Vec<Entry>> {
        unsafe {
            let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let entries = read_start_menu();
            if com.is_ok() {
                CoUninitialize();
            }
            entries
        }
    }

    unsafe fn read_start_menu() -> windows::core::Result<Vec<Entry>> {
        let folder: IShellItem = SHGetKnownFolderItem(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None)?;
        let items: IEnumShellItems = folder.BindToHandler(None, &BHID_EnumItems)?;
        let mut entries = Vec::new();
        loop {
            let mut next = [None];
            let mut count = 0;
            items.Next(&mut next, Some(&mut count))?;
            let [Some(item)] = next else {
                return Ok(entries);
            };
            if let (Some(name), Some(target)) =
                (text_of(&item, SIGDN_NORMALDISPLAY), text_of(&item, SIGDN_PARENTRELATIVEPARSING))
            {
                entries.push(Entry { name, target });
            }
        }
    }

    unsafe fn text_of(item: &IShellItem, kind: SIGDN) -> Option<String> {
        let raw = item.GetDisplayName(kind).ok()?;
        let text = raw.to_string().ok();
        CoTaskMemFree(Some(raw.0 as *const _));
        text
    }

    pub fn open(target: &str) -> std::io::Result<()> {
        Command::new("explorer.exe")
            .arg(format!(r"shell:AppsFolder\{target}"))
            .creation_flags(CREATE_NO_WINDOW.0)
            .spawn()
            .map(|_| ())
    }
}

#[cfg(not(windows))]
mod native {
    use super::Entry;

    pub fn start_menu() -> Result<Vec<Entry>, String> {
        Ok(Vec::new())
    }
    pub fn open(_target: &str) -> Result<(), String> {
        Err("Disponible uniquement sous Windows.".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str, target: &str) -> Entry {
        Entry { name: name.to_string(), target: target.to_string() }
    }

    fn a_menu() -> Vec<Entry> {
        vec![
            entry("Uninstall Deezer", r"{6D809377}\Deezer\Uninstall Deezer.exe"),
            entry("VLC media player skinned", "Microsoft.AutoGenerated.{4CD87F53}"),
            entry("VLC media player", r"{7C5A40EF}\VideoLAN\VLC\vlc.exe"),
            entry("Reproductor multimedia", "Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic"),
            entry("Apple Music", "AppleInc.AppleMusicWin_nzyj5cx40ttqa!App"),
            entry("Films et TV", "Microsoft.ZuneVideo_8wekyb3d8bbwe!Microsoft.ZuneVideo"),
        ]
    }

    fn ids(spotify: bool, entries: &[Entry]) -> Vec<&'static str> {
        list(spotify, entries).iter().map(|app| app.id).collect()
    }

    #[test]
    fn only_installed_applications_are_offered_spotify_first() {
        assert_eq!(ids(true, &a_menu()), ["spotify", "apple_music", "vlc", "media_player"]);
        assert_eq!(ids(false, &a_menu()), ["apple_music", "vlc", "media_player"]);
        assert!(ids(false, &[]).is_empty());
    }

    #[test]
    fn an_uninstaller_or_another_shortcut_is_not_the_application() {
        assert!(find("deezer", &a_menu()).is_none());
        assert_eq!(find("vlc", &a_menu()).unwrap().1, r"{7C5A40EF}\VideoLAN\VLC\vlc.exe");
    }

    #[test]
    fn deezer_is_found_from_its_site_and_from_the_store() {
        for target in ["com.deezer.deezer-desktop", "Deezer.62021768415AF_q7m17pa7q8kj0!Deezer.Music"] {
            assert_eq!(ids(false, &[entry("Deezer", target)]), ["deezer"]);
        }
    }

    #[test]
    fn an_unknown_choice_opens_nothing() {
        assert!(find("", &a_menu()).is_none());
        assert!(find(r"..\cmd.exe", &a_menu()).is_none());
    }

    #[test]
    fn only_a_path_names_the_program() {
        assert_eq!(program_of(r"{7C5A40EF}\VideoLAN\VLC\vlc.exe").as_deref(), Some("vlc"));
        assert_eq!(program_of("Apple.iTunes"), None);
        assert_eq!(program_of("AppleInc.AppleMusicWin_nzyj5cx40ttqa!App"), None);
    }

    #[test]
    fn each_application_appears_once_in_the_catalog() {
        let mut ids: Vec<_> = CATALOG.iter().map(|app| app.id).collect();
        ids.push(SPOTIFY);
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), CATALOG.len() + 1);
    }

    #[test]
    fn a_failed_reading_keeps_the_previous_one_and_waits_before_the_next() {
        let mut menu = Menu::default();
        assert!(menu.is_due());
        menu.reading = true;
        assert!(!menu.is_due(), "one reading at a time");
        menu.receive(Err("occupé".to_string()));
        assert_eq!(menu.entries, Some(Vec::new()), "no longer looked for");
        assert!(!menu.is_due());
        menu.receive(Ok(a_menu()));
        menu.receive(Err("occupé".to_string()));
        assert_eq!(menu.entries, Some(a_menu()));
    }

    #[cfg(windows)]
    fn wait_for_the_menu() -> Vec<MusicApp> {
        while installed(false).1 {
            thread::sleep(Duration::from_millis(20));
        }
        installed(crate::media::is_installed()).0
    }

    #[cfg(windows)]
    #[test]
    #[ignore = "reads the real Start menu; read-only"]
    fn reads_the_applications_of_this_pc() {
        let start = Instant::now();
        assert!(installed(false).1, "the first answer comes before the reading");
        println!("first answer in {:?}", start.elapsed());
        println!("{:?} in {:?}", wait_for_the_menu(), start.elapsed());
    }

    #[cfg(windows)]
    #[test]
    #[ignore = "opens the application named in VESPER_MUSIC_APP"]
    fn opens_an_application_of_this_pc() {
        println!("{:?}", wait_for_the_menu());
        open(&std::env::var("VESPER_MUSIC_APP").unwrap()).unwrap();
    }
}
