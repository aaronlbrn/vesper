//! Journal of what Vesper did, to understand afterwards what went wrong on the TV.
//! Never give it a key, a token or a full web address.

use std::backtrace::Backtrace;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const MAX_BYTES: u64 = 1024 * 1024;
/// A message repeated in a loop must not push everything else out
const MAX_MESSAGE: usize = 4000;

static WRITING: Mutex<()> = Mutex::new(());

pub fn folder() -> PathBuf {
    crate::settings::data_dir().join("logs")
}

pub fn info(message: impl AsRef<str>) {
    write("INFO", message.as_ref());
}

pub fn error(message: impl AsRef<str>) {
    write("ERREUR", message.as_ref());
}

fn write(level: &str, message: &str) {
    // The tests must not write in the journal of the real application
    if cfg!(test) {
        return;
    }
    let _guard = WRITING.lock().unwrap_or_else(|e| e.into_inner());
    let _ = append(&folder(), level, message);
}

fn append(folder: &Path, level: &str, message: &str) -> std::io::Result<()> {
    fs::create_dir_all(folder)?;
    let path = folder.join("vesper.log");
    if fs::metadata(&path).is_ok_and(|m| m.len() >= MAX_BYTES) {
        fs::rename(&path, folder.join("vesper.ancien.log"))?;
    }
    let message: String = without_queries(message).chars().take(MAX_MESSAGE).collect();
    let mut file = OpenOptions::new().create(true).append(true).open(path)?;
    // One write per line: two lines never mix
    file.write_all(format!("{} {level} {message}\n", local_time()).as_bytes())
}

/// The web addresses of some services hold the key of the user after the `?`.
fn without_queries(message: &str) -> String {
    let mut out = String::with_capacity(message.len());
    let mut rest = message;
    while let Some(start) = rest.find("http") {
        let address = &rest[start..];
        let end = address
            .find(|c: char| c.is_whitespace() || matches!(c, '"' | ')' | '>'))
            .unwrap_or(address.len());
        out.push_str(&rest[..start]);
        match address[..end].split_once('?') {
            Some((page, _)) => {
                out.push_str(page);
                out.push_str("?…");
            }
            None => out.push_str(&address[..end]),
        }
        rest = &address[end..];
    }
    out + rest
}

#[cfg(windows)]
fn local_time() -> String {
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}.{:03}",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond, t.wMilliseconds
    )
}

#[cfg(not(windows))]
fn local_time() -> String {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or_else(|_| "0".to_string(), |d| d.as_secs().to_string())
}

/// Keeps a trace of every crash, including those of the background threads.
pub fn record_panics() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic| {
        error(format!("Plantage : {panic}\n{}", Backtrace::force_capture()));
        previous(panic);
    }));
}

/// Opens the folder of the journal in the Explorer.
pub fn reveal() -> Result<(), String> {
    let folder = folder();
    fs::create_dir_all(&folder).map_err(|e| tr!("Impossible d’ouvrir le dossier des journaux : {e}", e))?;
    std::process::Command::new("explorer.exe")
        .arg(folder)
        .spawn()
        .map(|_| ())
        .map_err(|e| tr!("Impossible d’ouvrir le dossier des journaux : {e}", e))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_in_web_addresses_are_not_written() {
        assert_eq!(
            without_queries("échec (https://ra.org/API.php?u=moi&y=SECRET) : délai, voir http://a.b/c"),
            "échec (https://ra.org/API.php?…) : délai, voir http://a.b/c"
        );
        assert_eq!(without_queries("rien à cacher ?"), "rien à cacher ?");
    }

    #[test]
    fn lines_are_added_and_a_full_journal_is_set_aside() {
        let dir = std::env::temp_dir().join(format!("vesper_logs_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        append(&dir, "INFO", "un").unwrap();
        append(&dir, "ERREUR", "deux").unwrap();
        let path = dir.join("vesper.log");
        let text = fs::read_to_string(&path).unwrap();
        assert_eq!(text.lines().count(), 2);
        assert!(text.contains("INFO un") && text.contains("ERREUR deux"));

        fs::write(&path, vec![b'x'; MAX_BYTES as usize]).unwrap();
        append(&dir, "INFO", "trois").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap().lines().count(), 1);
        assert!(dir.join("vesper.ancien.log").is_file());
        let _ = fs::remove_dir_all(&dir);
    }
}
