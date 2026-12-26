//! Clip file naming, path confinement, listing, MP4 duration reading, Recycle Bin deletion, and Explorer reveal.

use crate::clips::protocol::clip_url;
use crate::clips::Clip;
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Component, Path, PathBuf};
use std::time::UNIX_EPOCH;

pub const THUMBS_DIR: &str = ".thumbs";
/// Safety margin kept free on the target volume when writing clips or screenshots.
pub const MIN_FREE_MARGIN_BYTES: u64 = 100 * 1024 * 1024;

const RESERVED_WINDOWS_NAMES: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// Sanitizes a game title into a safe single Windows directory name.
pub fn sanitize_game_name(title: &str) -> String {
    let mut out = String::with_capacity(title.len().min(80));
    let mut prev_space = false;

    for ch in title.chars() {
        let bad =
            matches!(ch, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') || ch.is_control();
        let c = if bad { ' ' } else { ch };
        if c.is_whitespace() {
            if !prev_space && !out.is_empty() {
                out.push(' ');
                prev_space = true;
            }
        } else {
            out.push(c);
            prev_space = false;
        }
        if out.len() >= 80 {
            break;
        }
    }

    let trimmed = out.trim_matches(|c: char| c.is_whitespace() || c == '.');
    if trimmed.is_empty() {
        return tr!("Jeu");
    }

    let stem = trimmed.split('.').next().unwrap_or(trimmed);
    if RESERVED_WINDOWS_NAMES
        .iter()
        .any(|r| r.eq_ignore_ascii_case(stem))
    {
        return format!("_{trimmed}");
    }

    trimmed.to_string()
}

pub fn format_timestamp_parts(
    year: u16,
    month: u16,
    day: u16,
    hour: u16,
    minute: u16,
    second: u16,
) -> String {
    format!("{year:04}-{month:02}-{day:02} {hour:02}-{minute:02}-{second:02}")
}

pub fn current_local_stem() -> String {
    #[cfg(windows)]
    {
        use windows::Win32::System::SystemInformation::GetLocalTime;
        let st = unsafe { GetLocalTime() };
        format_timestamp_parts(
            st.wYear, st.wMonth, st.wDay, st.wHour, st.wMinute, st.wSecond,
        )
    }
    #[cfg(not(windows))]
    {
        let secs = std::time::SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        format!("clip-{secs}")
    }
}

/// Picks a non-colliding `(final_path, temp_path)` inside `folder/<sanitized_game>/`.
/// The temp filename ends with `.tmp.<ext>` so Media Foundation still recognizes `.mp4`.
pub fn allocate_output_paths(
    folder: &Path,
    game_title: &str,
    stem: &str,
    ext: &str,
) -> Result<(PathBuf, PathBuf, String), String> {
    let game_dir_name = sanitize_game_name(game_title);
    let game_dir = folder.join(&game_dir_name);
    fs::create_dir_all(&game_dir)
        .map_err(|e| tr!("Impossible de créer le dossier des clips : {e}", e))?;

    for idx in 0u32..1000 {
        let name = if idx == 0 {
            format!("{stem}.{ext}")
        } else {
            format!("{stem} ({}).{ext}", idx + 1)
        };
        let final_path = game_dir.join(&name);
        if !final_path.exists() {
            let tmp_name = if idx == 0 {
                format!(".{stem}.tmp.{ext}")
            } else {
                format!(".{stem} ({}).tmp.{ext}", idx + 1)
            };
            let temp_path = game_dir.join(tmp_name);
            let rel_id = format!("{game_dir_name}/{name}");
            return Ok((final_path, temp_path, rel_id));
        }
    }

    Err(crate::lang::technical("Impossible de trouver un nom de fichier libre pour ce clip."))
}

/// Computes the relative path inside `folder` for a video clip's JPEG thumbnail.
pub fn thumb_rel_for_video_id(video_id: &str) -> Option<String> {
    let (dir, file) = match video_id.rsplit_once('/') {
        Some((d, f)) => (Some(d), f),
        None => (None, video_id),
    };
    let stem = file
        .strip_suffix(".mp4")
        .or_else(|| file.strip_suffix(".MP4"))?;
    Some(match dir {
        Some(d) => format!("{THUMBS_DIR}/{d}/{stem}.jpg"),
        None => format!("{THUMBS_DIR}/{stem}.jpg"),
    })
}

pub fn mime_for_clip_path(path: &Path) -> Option<&'static str> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    match ext.as_str() {
        "mp4" => Some("video/mp4"),
        "jpg" | "jpeg" => Some("image/jpeg"),
        "png" => Some("image/png"),
        _ => None,
    }
}

/// Strictly validates a relative clip ID and resolves it inside `folder`.
/// Rejects path traversal (`..`), absolute paths, drive prefixes, NUL bytes, symlinks escaping `folder`,
/// and disallowed file extensions.
pub fn resolve_inside_folder(
    folder: &Path,
    rel_id: &str,
    allow_thumbs: bool,
) -> Result<PathBuf, String> {
    if rel_id.is_empty() || rel_id.contains('\0') {
        return Err(crate::lang::technical("Identifiant de clip invalide."));
    }
    if rel_id.starts_with('/') || rel_id.starts_with('\\') {
        return Err(crate::lang::technical("Chemin hors du dossier des clips refusé."));
    }

    // Reject Windows drive letters or colon-based alternate data streams.
    if rel_id.contains(':') {
        return Err(crate::lang::technical("Chemin hors du dossier des clips refusé."));
    }

    let normalized = rel_id.replace('\\', "/");
    let mut depth = 0usize;
    let mut is_thumb = false;

    for (i, seg) in normalized.split('/').enumerate() {
        if seg.is_empty() || seg == "." || seg == ".." {
            return Err(crate::lang::technical("Chemin hors du dossier des clips refusé."));
        }
        if i == 0 && seg == THUMBS_DIR {
            if !allow_thumbs {
                return Err(crate::lang::technical("Accès direct aux miniatures refusé."));
            }
            is_thumb = true;
        } else if seg.starts_with('.') {
            return Err(crate::lang::technical("Fichier caché refusé."));
        }
        depth += 1;
    }

    let rel_path = Path::new(&normalized);
    for comp in rel_path.components() {
        if !matches!(comp, Component::Normal(_)) {
            return Err(crate::lang::technical("Chemin hors du dossier des clips refusé."));
        }
    }

    let max_depth = if is_thumb { 3 } else { 2 };
    if depth == 0 || depth > max_depth {
        return Err(crate::lang::technical("Chemin de clip invalide."));
    }

    let canonical_root =
        fs::canonicalize(folder).map_err(|_| tr!("Dossier des clips introuvable."))?;
    let candidate = canonical_root.join(rel_path);
    let canonical_file =
        fs::canonicalize(&candidate).map_err(|_| tr!("Clip introuvable."))?;

    if !canonical_file.starts_with(&canonical_root) || canonical_file == canonical_root {
        return Err(crate::lang::technical("Chemin hors du dossier des clips refusé."));
    }

    let meta = fs::metadata(&canonical_file).map_err(|_| tr!("Clip introuvable."))?;
    if !meta.is_file() {
        return Err(crate::lang::technical("Le chemin ne désigne pas un fichier."));
    }
    if mime_for_clip_path(&canonical_file).is_none() {
        return Err(crate::lang::technical("Type de fichier non autorisé."));
    }

    Ok(canonical_file)
}

/// Checks whether the volume containing `dir` has enough free space (`needed_bytes + safety margin`).
pub fn check_free_space(dir: &Path, needed_bytes: u64) -> Result<(), String> {
    let required = needed_bytes.saturating_add(MIN_FREE_MARGIN_BYTES);
    let available = free_disk_bytes(dir)?;
    if available < required {
        let need_mb = required.div_ceil(1024 * 1024);
        let free_mb = available / (1024 * 1024);
        return Err(tr!("Espace disque insuffisant ({free_mb} Mo libres, {need_mb} Mo nécessaires).", free_mb, need_mb));
    }
    Ok(())
}

fn nearest_existing_dir(path: &Path) -> PathBuf {
    let mut cur = path.to_path_buf();
    while !cur.exists() {
        if !cur.pop() {
            break;
        }
    }
    cur
}

#[cfg(windows)]
fn free_disk_bytes(dir: &Path) -> Result<u64, String> {
    use std::os::windows::ffi::OsStrExt;
    use windows::core::PCWSTR;
    use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;

    let check_dir = nearest_existing_dir(dir);
    let wide: Vec<u16> = check_dir
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();

    let mut free_for_caller = 0u64;
    unsafe {
        GetDiskFreeSpaceExW(
            PCWSTR(wide.as_ptr()),
            Some(&mut free_for_caller),
            None,
            None,
        )
    }
    .map_err(|e| crate::lang::technical(format!("Impossible de vérifier l’espace disque libre : {e}")))?;

    Ok(free_for_caller)
}

#[cfg(not(windows))]
fn free_disk_bytes(_dir: &Path) -> Result<u64, String> {
    Ok(u64::MAX)
}

/// Atomically replaces `final_path` with `temp_path`, removing `temp_path` on error.
pub fn commit_temp_file(temp_path: &Path, final_path: &Path) -> Result<(), String> {
    fs::rename(temp_path, final_path).map_err(|e| {
        let _ = fs::remove_file(temp_path);
        tr!("Impossible d’enregistrer le clip : {e}", e)
    })
}

/// Two spellings of the same Windows folder.
pub fn same_folder(a: &Path, b: &Path) -> bool {
    let plain = |p: &Path| p.to_string_lossy().trim_end_matches(['\\', '/']).replace('/', "\\").to_lowercase();
    plain(a) == plain(b)
}

/// Where clips go once `picked` is chosen. The gallery shows, and can delete, everything in its folder: among other
/// files, clips get a folder of their own.
pub fn folder_for(picked: &Path, known: &[PathBuf]) -> PathBuf {
    let named = picked.file_name().is_some_and(|n| n.eq_ignore_ascii_case("vesper"));
    let empty = || picked.parent().is_some() && fs::read_dir(picked).is_ok_and(|mut files| files.next().is_none());
    if named || known.iter().any(|k| same_folder(k, picked)) || empty() {
        return picked.to_path_buf();
    }
    picked.join("Vesper")
}

/// Creates the folder, and tries a file in it.
pub fn is_writable(folder: &Path) -> bool {
    let trial = folder.join(".vesper-essai.tmp");
    let written = fs::create_dir_all(folder).and_then(|()| fs::write(&trial, b"ok")).is_ok();
    let _ = fs::remove_file(&trial);
    written
}

/// Lists all videos and screenshots in `folder` (newest first).
pub fn list_clips(folder: &Path) -> Vec<Clip> {
    let mut clips = Vec::new();
    let Ok(entries) = fs::read_dir(folder) else {
        return clips;
    };

    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with('.') {
            continue;
        }

        let Ok(ft) = entry.file_type() else {
            continue;
        };

        if ft.is_dir() {
            let Ok(sub_entries) = fs::read_dir(&path) else {
                continue;
            };
            for sub in sub_entries.flatten() {
                let sub_name = sub.file_name().to_string_lossy().to_string();
                if sub_name.starts_with('.') || sub_name.contains(".tmp.") {
                    continue;
                }
                if let Some(clip) =
                    build_clip_entry(folder, &name, &sub.path(), &format!("{name}/{sub_name}"))
                {
                    clips.push(clip);
                }
            }
        } else if ft.is_file() && !name.contains(".tmp.") {
            if let Some(clip) = build_clip_entry(folder, &tr!("Jeu"), &path, &name) {
                clips.push(clip);
            }
        }
    }

    clips.sort_by(|a, b| b.created.cmp(&a.created).then_with(|| b.id.cmp(&a.id)));
    clips
}

fn build_clip_entry(folder: &Path, game: &str, file_path: &Path, rel_id: &str) -> Option<Clip> {
    let ext = file_path.extension()?.to_str()?.to_ascii_lowercase();
    let kind = match ext.as_str() {
        "mp4" => "video",
        "png" | "jpg" | "jpeg" => "image",
        _ => return None,
    };

    let meta = fs::metadata(file_path).ok()?;
    if !meta.is_file() || meta.len() == 0 {
        return None;
    }

    let created = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);

    let url = clip_url(rel_id);
    let (duration_ms, thumb) = if kind == "video" {
        let dur = read_mp4_duration_ms(file_path);
        let thumb_url = thumb_rel_for_video_id(rel_id).and_then(|t_rel| {
            let t_path = folder.join(t_rel.replace('/', std::path::MAIN_SEPARATOR_STR));
            t_path.is_file().then(|| clip_url(&t_rel))
        });
        (dur, thumb_url)
    } else {
        (None, Some(url.clone()))
    };

    Some(Clip {
        id: rel_id.to_string(),
        game: game.to_string(),
        kind: kind.to_string(),
        path: url,
        created,
        duration_ms,
        size: meta.len(),
        thumb,
    })
}

/// Sends a clip inside `folder` to the Windows Recycle Bin and removes its cached thumbnail if any.
pub fn delete_clip(folder: &Path, id: &str) -> Result<(), String> {
    let target = resolve_inside_folder(folder, id, false)?;
    send_to_recycle_bin(&target)?;

    if let Some(thumb_rel) = thumb_rel_for_video_id(id) {
        if let Ok(thumb_path) = resolve_inside_folder(folder, &thumb_rel, true) {
            let _ = fs::remove_file(thumb_path);
        }
    }
    Ok(())
}

/// Reveals a clip in Windows File Explorer.
pub fn reveal_clip(folder: &Path, id: &str) -> Result<(), String> {
    let target = resolve_inside_folder(folder, id, false)?;
    let display_path = strip_verbatim_prefix(&target);

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        std::process::Command::new("explorer.exe")
            .raw_arg(format!("/select,\"{}\"", display_path.display()))
            .spawn()
            .map_err(|e| tr!("Impossible d’ouvrir l’Explorateur Windows : {e}", e))?;
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = display_path;
        Err(crate::lang::technical("Non pris en charge hors de Windows."))
    }
}

pub(crate) fn strip_verbatim_prefix(path: &Path) -> PathBuf {
    let s = path.to_string_lossy();
    if let Some(stripped) = s.strip_prefix(r"\\?\UNC\") {
        PathBuf::from(format!(r"\\{stripped}"))
    } else if let Some(stripped) = s.strip_prefix(r"\\?\") {
        PathBuf::from(stripped)
    } else {
        path.to_path_buf()
    }
}

#[cfg(windows)]
fn send_to_recycle_bin(path: &Path) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    use windows::core::PCWSTR;
    use windows::Win32::UI::Shell::{
        SHFileOperationW, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, FO_DELETE,
        SHFILEOPSTRUCTW,
    };

    let clean_path = strip_verbatim_prefix(path);
    // SHFileOperationW requires a double-NUL-terminated string list.
    let wide: Vec<u16> = clean_path
        .as_os_str()
        .encode_wide()
        .chain([0u16, 0u16])
        .collect();

    let mut op = SHFILEOPSTRUCTW {
        wFunc: FO_DELETE,
        pFrom: PCWSTR(wide.as_ptr()),
        fFlags: (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_SILENT | FOF_NOERRORUI).0 as u16,
        ..Default::default()
    };

    let rc = unsafe { SHFileOperationW(&mut op) };
    if rc != 0 || op.fAnyOperationsAborted.as_bool() {
        return Err(tr!("Impossible d’envoyer le clip dans la Corbeille (code {rc}).", rc));
    }
    Ok(())
}

#[cfg(not(windows))]
fn send_to_recycle_bin(path: &Path) -> Result<(), String> {
    fs::remove_file(path).map_err(|e| tr!("Impossible de supprimer le fichier : {e}", e))
}

/// Fast pure-Rust parser for MP4 `moov/mvhd` duration in milliseconds.
/// Avoids starting Media Foundation when listing large clip folders.
pub fn read_mp4_duration_ms(path: &Path) -> Option<u64> {
    let mut file = fs::File::open(path).ok()?;
    let file_len = file.metadata().ok()?.len();
    find_mvhd_duration(&mut file, 0, file_len)
}

fn find_mvhd_duration(file: &mut fs::File, start: u64, end: u64) -> Option<u64> {
    let mut pos = start;
    let mut header = [0u8; 8];

    while pos + 8 <= end {
        file.seek(SeekFrom::Start(pos)).ok()?;
        file.read_exact(&mut header).ok()?;

        let size32 = u32::from_be_bytes([header[0], header[1], header[2], header[3]]) as u64;
        let box_type = &header[4..8];

        let (box_size, header_len) = if size32 == 1 {
            let mut ext = [0u8; 8];
            file.read_exact(&mut ext).ok()?;
            (u64::from_be_bytes(ext), 16u64)
        } else if size32 == 0 {
            (end - pos, 8u64)
        } else {
            (size32, 8u64)
        };

        if box_size < header_len || pos + box_size > end {
            break;
        }

        let payload_start = pos + header_len;
        let payload_end = pos + box_size;

        if box_type == b"moov" {
            return find_mvhd_duration(file, payload_start, payload_end);
        } else if box_type == b"mvhd" {
            let mut version_flags = [0u8; 4];
            file.read_exact(&mut version_flags).ok()?;
            let version = version_flags[0];
            if version == 0 {
                // creation(4) + modification(4) + timescale(4) + duration(4)
                let mut buf = [0u8; 16];
                file.read_exact(&mut buf).ok()?;
                let timescale = u32::from_be_bytes([buf[8], buf[9], buf[10], buf[11]]) as u64;
                let duration = u32::from_be_bytes([buf[12], buf[13], buf[14], buf[15]]) as u64;
                return (timescale > 0).then(|| duration.saturating_mul(1000) / timescale);
            } else if version == 1 {
                // creation(8) + modification(8) + timescale(4) + duration(8)
                let mut buf = [0u8; 28];
                file.read_exact(&mut buf).ok()?;
                let timescale = u32::from_be_bytes([buf[16], buf[17], buf[18], buf[19]]) as u64;
                let duration = u64::from_be_bytes([
                    buf[20], buf[21], buf[22], buf[23], buf[24], buf[25], buf[26], buf[27],
                ]);
                return (timescale > 0).then(|| duration.saturating_mul(1000) / timescale);
            }
            return None;
        }

        pos = payload_end;
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(tag: &str) -> Self {
            static N: AtomicU64 = AtomicU64::new(0);
            let id = N.fetch_add(1, Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!(
                "vesper_clips_storage_{}_{}_{}",
                std::process::id(),
                tag,
                id
            ));
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn among_other_files_clips_get_their_own_folder() {
        let dir = TempDir::new("choose");
        let empty = dir.0.join("Mes clips");
        let full = dir.0.join("Films");
        let ours = dir.0.join("vesper");
        for d in [&empty, &full, &ours] {
            fs::create_dir_all(d).unwrap();
        }
        fs::write(full.join("vacances.mp4"), b"x").unwrap();
        fs::write(ours.join("a.txt"), b"x").unwrap();
        assert_eq!(folder_for(&empty, &[]), empty);
        assert_eq!(folder_for(&full, &[]), full.join("Vesper"));
        assert_eq!(folder_for(&ours, &[]), ours);
        // Chosen again once it holds clips: still the same
        assert_eq!(folder_for(&full, std::slice::from_ref(&full)), full);
        // A whole drive, even empty
        assert_eq!(folder_for(Path::new(r"Q:\"), &[]), Path::new(r"Q:\Vesper"));
    }

    #[test]
    fn a_folder_is_tried_before_it_is_kept() {
        let dir = TempDir::new("write");
        let deep = dir.0.join("a").join("Vesper");
        assert!(is_writable(&deep) && fs::read_dir(&deep).unwrap().next().is_none());
        fs::write(dir.0.join("file"), b"x").unwrap();
        assert!(!is_writable(&dir.0.join("file").join("Vesper")));
        assert!(same_folder(Path::new(r"E:\Clips\"), Path::new("e:/clips")) && !same_folder(Path::new("E:/a"), Path::new("E:/b")));
    }

    #[test]
    fn sanitizes_game_names_and_formats_timestamps() {
        assert_eq!(sanitize_game_name("Hades II: Olympus?"), "Hades II Olympus");
        assert_eq!(sanitize_game_name("  ...   "), "Jeu");
        assert_eq!(sanitize_game_name("CON"), "_CON");
        assert_eq!(sanitize_game_name("a/b\\c*d"), "a b c d");
        assert_eq!(
            format_timestamp_parts(2026, 12, 19, 9, 5, 3),
            "2026-12-19 09-05-03"
        );
    }

    #[test]
    fn allocates_non_colliding_names_with_tmp_mp4_extension() {
        let dir = TempDir::new("alloc");
        let (final1, tmp1, id1) =
            allocate_output_paths(&dir.0, "Cyberpunk: 2077", "2026-12-19 20-00-00", "mp4").unwrap();
        assert_eq!(id1, "Cyberpunk 2077/2026-12-19 20-00-00.mp4");
        assert!(tmp1.to_string_lossy().ends_with(".tmp.mp4"));
        fs::write(&final1, b"mp4").unwrap();

        let (final2, tmp2, id2) =
            allocate_output_paths(&dir.0, "Cyberpunk: 2077", "2026-12-19 20-00-00", "mp4").unwrap();
        assert_eq!(id2, "Cyberpunk 2077/2026-12-19 20-00-00 (2).mp4");
        assert!(final2
            .file_name()
            .unwrap()
            .to_string_lossy()
            .contains("(2)"));
        assert!(tmp2.to_string_lossy().ends_with(".tmp.mp4"));
    }

    #[test]
    fn rejects_path_traversal_absolute_and_disallowed_files() {
        let outer = TempDir::new("outer");
        let root = outer.0.join("clips");
        let game = root.join("Hades");
        let thumbs = root.join(THUMBS_DIR).join("Hades");
        fs::create_dir_all(&game).unwrap();
        fs::create_dir_all(&thumbs).unwrap();

        let secret = outer.0.join("secret.mp4");
        fs::write(&secret, b"secret").unwrap();
        fs::write(game.join("ok.mp4"), b"video").unwrap();
        fs::write(game.join("script.exe"), b"nope").unwrap();
        fs::write(thumbs.join("ok.jpg"), b"thumb").unwrap();

        assert!(resolve_inside_folder(&root, "Hades/ok.mp4", false).is_ok());
        assert!(resolve_inside_folder(&root, ".thumbs/Hades/ok.jpg", true).is_ok());
        assert!(resolve_inside_folder(&root, ".thumbs/Hades/ok.jpg", false).is_err());

        let rejected = [
            "",
            "../secret.mp4",
            "..\\secret.mp4",
            "Hades/../../secret.mp4",
            "/Hades/ok.mp4",
            "\\Hades\\ok.mp4",
            "C:/Windows/win.ini",
            "Hades/ok.mp4:stream",
            "Hades/script.exe",
            "Hades/./ok.mp4",
            "Hades/ok.mp4\0.jpg",
            "Hades/sub/deep/ok.mp4",
        ];
        for bad in rejected {
            assert!(
                resolve_inside_folder(&root, bad, true).is_err(),
                "must reject path: {bad}"
            );
        }
    }

    #[test]
    fn lists_clips_newest_first_ignoring_thumbs_and_tmp_files() {
        let dir = TempDir::new("list");
        let game = dir.0.join("Elden Ring");
        let thumb_dir = dir.0.join(THUMBS_DIR).join("Elden Ring");
        fs::create_dir_all(&game).unwrap();
        fs::create_dir_all(&thumb_dir).unwrap();

        let clip1 = game.join("2026-12-19 10-00-00.mp4");
        let clip2 = game.join("2026-12-19 10-05-00.png");
        let tmp = game.join(".2026-12-19 10-06-00.tmp.mp4");
        let thumb1 = thumb_dir.join("2026-12-19 10-00-00.jpg");

        fs::write(&clip1, b"fake-mp4").unwrap();
        fs::write(&clip2, b"fake-png").unwrap();
        fs::write(&tmp, b"incomplete").unwrap();
        fs::write(&thumb1, b"fake-jpg").unwrap();

        let older = std::time::SystemTime::now() - std::time::Duration::from_secs(60);
        fs::OpenOptions::new()
            .write(true)
            .open(&clip1)
            .unwrap()
            .set_modified(older)
            .unwrap();

        let listed = list_clips(&dir.0);
        assert_eq!(listed.len(), 2);
        assert_eq!(listed[0].id, "Elden Ring/2026-12-19 10-05-00.png");
        assert_eq!(listed[0].kind, "image");
        assert_eq!(listed[1].id, "Elden Ring/2026-12-19 10-00-00.mp4");
        assert_eq!(listed[1].kind, "video");
        assert!(listed[1].thumb.as_deref().unwrap().contains(".thumbs"));
    }

    #[test]
    fn parses_mp4_mvhd_duration_v0() {
        let dir = TempDir::new("mvhd");
        let path = dir.0.join("sample.mp4");

        // Build a minimal moov -> mvhd (version 0, timescale 1000, duration 3500ms).
        let mut mvhd = Vec::new();
        mvhd.extend_from_slice(&28u32.to_be_bytes());
        mvhd.extend_from_slice(b"mvhd");
        mvhd.extend_from_slice(&0u32.to_be_bytes()); // version 0 + flags
        mvhd.extend_from_slice(&0u32.to_be_bytes()); // creation
        mvhd.extend_from_slice(&0u32.to_be_bytes()); // modification
        mvhd.extend_from_slice(&1000u32.to_be_bytes()); // timescale
        mvhd.extend_from_slice(&3500u32.to_be_bytes()); // duration

        let mut moov = Vec::new();
        moov.extend_from_slice(&((8 + mvhd.len()) as u32).to_be_bytes());
        moov.extend_from_slice(b"moov");
        moov.extend_from_slice(&mvhd);

        fs::write(&path, &moov).unwrap();
        assert_eq!(read_mp4_duration_ms(&path), Some(3500));
    }
}
