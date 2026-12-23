//! Pictures brought by the user: their profile picture, the cover of a website.
//!
//! The page draws them to size and sends the result: the original file is only read, never kept. Each one is
//! served as `vesper-art/mine/<name>`, under a name chosen here, so the page can never ask for another file.

use base64::Engine;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_BYTES: usize = 3 * 1024 * 1024;
const WIDE: &str = "-wide";
/// Marks a profile picture that is one of these: `own:<id>`
const OWN: &str = "own:";

/// WebP images drawn by the page, in base64
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Drawn {
    pub poster: String,
    /// Full screen background, only for websites
    pub wide: Option<String>,
}

fn dir() -> PathBuf {
    let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    base.join("com.vesper.tv").join("pictures")
}

pub fn is_id(id: &str) -> bool {
    (1..=16).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_hexdigit())
}

/// The file behind `<id>` or `<id>-wide`, and nothing else.
pub fn file_of(name: &str) -> Option<PathBuf> {
    is_id(name.strip_suffix(WIDE).unwrap_or(name)).then(|| dir().join(format!("{name}.webp")))
}

fn decode(image: &str) -> Result<Vec<u8>, String> {
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(image)
        .map_err(|_| tr!("L’image est illisible."))?;
    if bytes.len() > MAX_BYTES {
        return Err(tr!("L’image est trop volumineuse."));
    }
    if bytes.len() < 12 || &bytes[..4] != b"RIFF" || &bytes[8..12] != b"WEBP" {
        return Err(tr!("L’image est illisible."));
    }
    Ok(bytes)
}

pub fn save(drawn: &Drawn) -> Result<String, String> {
    save_in(&dir(), drawn)
}

fn save_in(dir: &Path, drawn: &Drawn) -> Result<String, String> {
    let poster = decode(&drawn.poster)?;
    let wide = drawn.wide.as_deref().map(decode).transpose()?;
    let failed = |e: std::io::Error| crate::lang::logged(e, tr!("Impossible d’enregistrer l’image."));
    fs::create_dir_all(dir).map_err(failed)?;
    let mut number = SystemTime::now().duration_since(UNIX_EPOCH).map_or(1, |d| d.as_millis());
    while dir.join(format!("{number:x}.webp")).exists() {
        number += 1;
    }
    let id = format!("{number:x}");
    fs::write(dir.join(format!("{id}.webp")), poster).map_err(failed)?;
    if let Some(wide) = wide {
        fs::write(dir.join(format!("{id}{WIDE}.webp")), wide).map_err(failed)?;
    }
    Ok(id)
}

/// A picture as the page had drawn it.
pub fn load(id: &str) -> Option<Drawn> {
    let read = |name: String| Some(base64::engine::general_purpose::STANDARD.encode(fs::read(file_of(&name)?).ok()?));
    Some(Drawn { poster: read(id.to_string())?, wide: read(format!("{id}{WIDE}")) })
}

/// Deletes a picture no longer used. An empty or unknown id does nothing.
pub fn forget(id: &str) {
    forget_in(&dir(), id);
}

fn forget_in(dir: &Path, id: &str) {
    if !is_id(id) {
        return;
    }
    for name in [format!("{id}.webp"), format!("{id}{WIDE}.webp")] {
        if let Err(err) = fs::remove_file(dir.join(name)) {
            if err.kind() != std::io::ErrorKind::NotFound {
                crate::logs::error(format!("Image remplacée, mais pas effacée : {err}"));
            }
        }
    }
}

/// The picture behind a profile picture, when it is not a drawing or a cover.
pub fn id_of_avatar(avatar: Option<&str>) -> Option<&str> {
    avatar?.strip_prefix(OWN)
}

pub fn avatar_of(id: &str) -> String {
    format!("{OWN}{id}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn webp(rest: &[u8]) -> String {
        let bytes = [b"RIFF\0\0\0\0WEBP".as_slice(), rest].concat();
        base64::engine::general_purpose::STANDARD.encode(bytes)
    }

    #[test]
    fn only_its_own_names_lead_to_a_file() {
        assert!(file_of("18f3a").unwrap().ends_with("18f3a.webp"));
        assert!(file_of("18f3a-wide").unwrap().ends_with("18f3a-wide.webp"));
        for wrong in ["", "-wide", "..", "../secret", "a/b", "a\\b", "C:", "xyz", "18f3a.webp", "18f3a-wide-wide", "12345678901234567"] {
            assert!(file_of(wrong).is_none(), "{wrong}");
        }
    }

    #[test]
    fn a_picture_is_kept_then_forgotten_with_its_background() {
        let dir = std::env::temp_dir().join(format!("vesper_pictures_{}", std::process::id()));
        let first = save_in(&dir, &Drawn { poster: webp(b"a"), wide: Some(webp(b"b")) }).unwrap();
        let second = save_in(&dir, &Drawn { poster: webp(b"c"), wide: None }).unwrap();
        assert_ne!(first, second);
        assert!(is_id(&first));
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 3);
        forget_in(&dir, "../autre");
        forget_in(&dir, "");
        forget_in(&dir, &first);
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        assert!(dir.join(format!("{second}.webp")).is_file());
        // Nothing is written when one of the two is wrong
        assert!(save_in(&dir, &Drawn { poster: webp(b"d"), wide: Some("%".into()) }).is_err());
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn only_webp_of_a_fair_size_is_kept() {
        let encode = |bytes: &[u8]| base64::engine::general_purpose::STANDARD.encode(bytes);
        assert!(decode(&webp(b"")).is_ok());
        assert!(decode(&encode(b"<html></html>")).is_err());
        assert!(decode("").is_err());
        assert!(decode(&webp(&vec![0; MAX_BYTES])).is_err());
    }

    #[test]
    fn a_drawing_or_a_cover_is_not_one_of_them() {
        assert_eq!(id_of_avatar(Some("own:18f3a")), Some("18f3a"));
        assert_eq!(id_of_avatar(Some("game:steam:1")), None);
        assert_eq!(id_of_avatar(Some("bear")), None);
        assert_eq!(id_of_avatar(None), None);
    }
}
