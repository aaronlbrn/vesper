//! What someone needs to understand a problem met by a user: versions, screens, sound, controllers, last errors.
//! Never a name, an address or a key. The user reads it and sends it, Vesper sends nothing.

use crate::settings::GlobalTvProfile;
use crate::{stores, AppState};
use std::sync::atomic::Ordering;

const PAGE: &str = "https://github.com/aaronlbrn/vesper/issues/new?template=probleme.yml";
const LAST_ERRORS: usize = 25;
/// The trace of a crash goes on over many lines: the first ones tell where it happened
const LINES_PER_ERROR: usize = 12;
/// GitHub refuses longer texts
const MAX_CHARS: usize = 50_000;

pub fn open_page() -> Result<(), String> {
    crate::stores::open_uri(PAGE)
        .map_err(|err| crate::lang::logged(err, tr!("Windows n’a pas ouvert cette page.")))
}

/// Also left next to the journal, for a PC where nothing can be copied.
pub fn write(state: &AppState) -> String {
    let text = without_personal(&describe(state), &own_names()).chars().take(MAX_CHARS).collect::<String>();
    let _ = crate::settings::write_atomic(&crate::logs::folder().join("rapport.txt"), &text);
    text
}

fn describe(state: &AppState) -> String {
    let profile = state.persisted.lock().map(|p| p.global_profile.clone()).unwrap_or_default();
    let now = match () {
        _ if state.stream_mode_active.load(Ordering::SeqCst) => "streaming",
        _ if state.tv_mode_active.load(Ordering::SeqCst) => "TV",
        _ => "desktop",
    };
    let from_stores: String = [stores::rockstar::summary(), stores::hoyoplay::summary(), stores::own_launcher::summary()]
        .into_iter()
        .flatten()
        .map(|line| line + "\n")
        .collect();
    format!("{}Now: {now}\n{}{from_stores}\n{}", system(), choices(&profile), journal())
}

fn journal() -> String {
    let journal = std::fs::read_to_string(crate::logs::folder().join("vesper.log")).unwrap_or_default();
    format!("--- Last errors ---\n{}\n", last_errors(&journal).join("\n"))
}

/// The choices that change what happens on the TV.
fn choices(p: &GlobalTvProfile) -> String {
    let use_of = match () {
        _ if p.handheld_mode => "handheld",
        _ if p.desktop_only => "desktop only",
        _ => "TV",
    };
    let sound = match p.audio_device_id.as_str() {
        known @ ("tv_auto" | "keep") => known,
        _ => "chosen output",
    };
    format!(
        "Settings: {use_of}, {} at {} Hz, HDR {}, sound {sound}, screens {}\n",
        p.resolution, p.refresh_hz, p.hdr_mode, p.multi_monitor_mode
    )
}

/// This PC, without what is open on it.
fn system() -> String {
    let hardware = crate::hardware::probe_hardware();
    let mut out = format!(
        "Vesper {} ({})\n{}\n",
        env!("CARGO_PKG_VERSION"),
        crate::official::current_language(),
        windows_version()
    );
    for card in graphics_cards() {
        out += &format!("Graphics: {card}\n");
    }
    for d in &hardware.displays {
        let mode = if d.is_active {
            format!("{}x{} {} Hz", d.current_width, d.current_height, d.current_hz)
        } else {
            "off".to_string()
        };
        out += &format!("Screen: {}, {mode}{}\n", d.name, if d.is_primary { ", main" } else { "" });
    }
    for o in hardware.audio_outputs.iter().filter(|o| !o.is_unplugged) {
        out += &format!("Sound: {}{}\n", o.name, if o.is_default { ", in use" } else { "" });
    }
    out + &format!(
        "Controller: {}, XInput: {}\n",
        crate::gamepad::current_brand().unwrap_or("none"),
        hardware.xinput_controllers
    )
}

#[cfg(windows)]
fn windows_version() -> String {
    use crate::stores::win_reg::{read_dword, read_string};
    use windows::Win32::System::Registry::HKEY_LOCAL_MACHINE;
    const KEY: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
    let text = |name| read_string(HKEY_LOCAL_MACHINE, KEY, name).unwrap_or_default();
    let build = text("CurrentBuildNumber");
    // The registry still says "Windows 10" on Windows 11
    let name = if build.parse::<u32>().is_ok_and(|b| b >= 22000) { "Windows 11" } else { "Windows 10" };
    let update = read_dword(HKEY_LOCAL_MACHINE, KEY, "UBR").unwrap_or_default();
    format!("{name} {} ({build}.{update})", text("DisplayVersion"))
}

#[cfg(windows)]
fn graphics_cards() -> Vec<String> {
    use crate::stores::win_reg::read_string;
    use windows::Win32::System::Registry::HKEY_LOCAL_MACHINE;
    const CARDS: &str = r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}";
    (0..10)
        .filter_map(|i| {
            let key = format!(r"{CARDS}\{i:04}");
            let name = read_string(HKEY_LOCAL_MACHINE, &key, "DriverDesc")?;
            let driver = read_string(HKEY_LOCAL_MACHINE, &key, "DriverVersion").unwrap_or_default();
            Some(format!("{name}, driver {driver}"))
        })
        .collect()
}

#[cfg(not(windows))]
fn windows_version() -> String {
    std::env::consts::OS.to_string()
}

#[cfg(not(windows))]
fn graphics_cards() -> Vec<String> {
    Vec::new()
}

/// Names of the Windows account and of the PC.
fn own_names() -> Vec<String> {
    ["USERNAME", "COMPUTERNAME", "USERDOMAIN"].iter().filter_map(|name| std::env::var(name).ok()).collect()
}

/// Errors of the journal, the most recent last. One that keeps coming back is written once.
fn last_errors(journal: &str) -> Vec<String> {
    let mut found: Vec<(&str, String, usize)> = Vec::new();
    let mut in_error = false;
    let mut lines = 0;
    for line in journal.lines() {
        if !line.starts_with("20") {
            if let (true, Some(last)) = (in_error && lines < LINES_PER_ERROR, found.last_mut()) {
                last.1 += &format!("\n{line}");
                lines += 1;
            }
            continue;
        }
        // Day, hour, level, message
        let mut parts = line.splitn(4, ' ');
        let (day, hour) = (parts.next().unwrap_or_default(), parts.next().unwrap_or_default());
        in_error = parts.next() == Some("ERREUR");
        if in_error {
            let when = &line[..day.len() + 1 + hour.len()];
            found.push((when, parts.next().unwrap_or_default().to_string(), 1));
            lines = 1;
        }
    }
    let mut once: Vec<(&str, String, usize)> = Vec::new();
    for (when, message, _) in found {
        let before = once.iter().position(|(_, m, _)| *m == message).map(|i| once.remove(i).2);
        once.push((when, message, before.unwrap_or(0) + 1));
    }
    once.iter()
        .skip(once.len().saturating_sub(LAST_ERRORS))
        .map(|(when, message, times)| match times {
            1 => format!("{when} {message}"),
            _ => format!("{when} {message} (×{times})"),
        })
        .collect()
}

fn without_personal(text: &str, names: &[String]) -> String {
    /// Too common to tell anything, and useful in a report
    const EVERYDAY: [&str; 4] = ["desktop", "laptop", "workgroup", "admin"];
    let names: Vec<String> = names
        .iter()
        .flat_map(|name| name.split(|c: char| !c.is_alphanumeric()))
        .map(str::to_lowercase)
        .filter(|part| part.chars().count() >= 3 && !EVERYDAY.contains(&part.as_str()))
        .collect();

    let text = without_user_folders(text);
    let text = rewrite(&text, |c| c.is_alphanumeric() || "@.+-_%".contains(c), |word| {
        let (before, after) = word.split_once('@')?;
        (!before.is_empty() && after.contains('.')).then_some("…@…")
    });
    let text = rewrite(&text, |c| c.is_ascii_alphanumeric() || c == '_' || c == '-', |word| {
        let digits = word.bytes().filter(u8::is_ascii_digit).count();
        let is_key = word.len() >= 24 && digits > 0;
        let is_account = word.len() >= 15 && digits == word.len();
        (is_key || is_account).then_some("…")
    });
    rewrite(&text, char::is_alphanumeric, |word| names.contains(&word.to_lowercase()).then_some("…"))
}

/// `C:\Users\Jean Dupont\Jeux` becomes `C:\Users\…\Jeux`.
fn without_user_folders(text: &str) -> String {
    const USERS: &str = "users";
    // Same length in bytes, so that the places are the same in both
    let lower = text.to_ascii_lowercase();
    let mut out = String::with_capacity(text.len());
    let mut done = 0;
    while let Some(at) = lower[done..].find(USERS).map(|i| i + done) {
        let name = at + USERS.len();
        let is_separator = |c: Option<char>| matches!(c, Some('\\' | '/'));
        if !is_separator(text[..at].chars().next_back()) || !is_separator(text[name..].chars().next()) {
            out.push_str(&text[done..name]);
            done = name;
            continue;
        }
        let name = name + text[name..].len() - text[name..].trim_start_matches(['\\', '/']).len();
        let end = text[name..]
            .find(['\\', '/', '"', '\'', '\n', ':', ';', ')'])
            .map_or(text.len(), |i| i + name);
        out.push_str(&text[done..name]);
        out.push('…');
        done = end;
    }
    out + &text[done..]
}

/// Replaces the words, made of the characters that `belongs` accepts, for which `change` gives something else.
fn rewrite(text: &str, belongs: impl Fn(char) -> bool, change: impl Fn(&str) -> Option<&'static str>) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find(&belongs) {
        let word = &rest[start..];
        let word = &word[..word.find(|c| !belongs(c)).unwrap_or(word.len())];
        out.push_str(&rest[..start]);
        out.push_str(change(word).unwrap_or(word));
        rest = &rest[start + word.len()..];
    }
    out + rest
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cleaned(text: &str) -> String {
        without_personal(text, &["Jean Dupont".into(), "DESKTOP-J4N9Q".into()])
    }

    #[test]
    fn folders_and_names_of_the_user_disappear() {
        assert_eq!(
            cleaned(r#"introuvable : "C:\Users\Jean Dupont\Jeux\a.exe" et d:/users/autre/b"#),
            r#"introuvable : "C:\Users\…\Jeux\a.exe" et d:/users/…/b"#
        );
        assert_eq!(cleaned(r"C:\Users\Jean"), r"C:\Users\…");
        assert_eq!(cleaned("Casque de JEAN sur j4n9q, désert"), "Casque de … sur …, désert");
        assert_eq!(cleaned("on Desktop"), "on Desktop", "an everyday word in the name of the PC");
    }

    #[test]
    fn addresses_keys_and_accounts_disappear() {
        assert_eq!(cleaned("compte jean.d@mail.fr refusé"), "compte …@… refusé");
        assert_eq!(cleaned("clé=0123456789abcdef0123456789abcdef."), "clé=….");
        assert_eq!(cleaned("profil 76561198000000000"), "profil …");
        let kept = "LG TV SSCR2 3840×2160 à 120 Hz, NVIDIA GeForce RTX 5090, src\\lib.rs:968:10, HRESULT(0x8007139F)";
        assert_eq!(cleaned(kept), kept);
        assert_eq!(cleaned("DwmExtendFrameIntoClientArea"), "DwmExtendFrameIntoClientArea", "a long word is not a key");
    }

    #[test]
    fn last_errors_come_with_their_details_and_once_each() {
        let mut journal = String::from(
            "2026-12-01 10:00:00.000 ERREUR refusé\n\
             2026-12-01 10:00:01.000 INFO Vesper démarre\n\
             2026-12-01 10:00:02.000 ERREUR Plantage : ici\n   0: std::one\n   1: std::two\n\
             2026-12-01 10:00:03.000 ERREUR refusé\n\
             2026-12-01 10:00:04.000 INFO le mot ERREUR ne suffit pas\n",
        );
        assert_eq!(
            last_errors(&journal),
            [
                "2026-12-01 10:00:02.000 Plantage : ici\n   0: std::one\n   1: std::two",
                "2026-12-01 10:00:03.000 refusé (×2)"
            ]
        );
        for i in 0..100 {
            journal += &format!("2026-12-02 10:00:00.000 ERREUR numéro {i}\n");
        }
        let last = last_errors(&journal);
        assert_eq!(last.len(), LAST_ERRORS);
        assert!(last.last().unwrap().ends_with("numéro 99"));
        let long = format!("2026-12-01 10:00:00.000 ERREUR Plantage\n{}", "   at x\n".repeat(200));
        assert_eq!(last_errors(&long)[0].lines().count(), LINES_PER_ERROR);
    }

    #[test]
    #[ignore = "prints the report of this PC, to check that nothing personal is left; read-only"]
    fn real_report() {
        println!("{}", without_personal(&(system() + &journal()), &own_names()));
    }
}
