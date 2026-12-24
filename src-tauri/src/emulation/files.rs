//! What a file is: console of a disc image, update or DLC of a Switch game…

use super::*;

/// Filenames of known console CFW/homebrew utilities that are never playable games.
pub(super) fn is_ignored_system_filename(lower_file_name: &str) -> bool {
    matches!(
        lower_file_name,
        "hbl.nsp"
            | "exefs.nsp"
            | "boot.3dsx"
            | "hbmenu.3dsx"
            | "safeb9sinstaller.nds"
            | "safeb9sinstaller.3dsx"
            | "nimdsphax.3dsx"
            | "godmode9.3dsx"
            | "fbi.3dsx"
            | "checkpoint.3dsx"
            | "moonshl2.nds"
    )
}

#[derive(Debug, Clone)]
pub(super) struct DiscoveredGameFile {
    pub(super) path: PathBuf,
    pub(super) system: &'static str,
    pub(super) title: String,
    pub(super) title_id: Option<String>,
    pub(super) size_bytes: u64,
    pub(super) folder_order: usize,
    pub(super) fulldex_exe: Option<String>,
}

/// Checks if a file path is `.../PS3_GAME/USRDIR/EBOOT.BIN`.
pub(super) fn is_ps3_eboot(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    if !name.eq_ignore_ascii_case("eboot.bin") {
        return false;
    }
    let parent_ok = path
        .parent()
        .and_then(|p| p.file_name())
        .and_then(|n| n.to_str())
        .map(|s| s.eq_ignore_ascii_case("usrdir"))
        .unwrap_or(false);
    let grand_ok = path
        .parent()
        .and_then(|p| p.parent())
        .and_then(|p| p.file_name())
        .and_then(|n| n.to_str())
        .map(|s| s.eq_ignore_ascii_case("ps3_game"))
        .unwrap_or(false);
    parent_ok && grand_ok
}

/// Extracts filenames referenced by `FILE "..." ...` directives inside a `.cue` sheet.
pub(super) fn parse_cue_referenced_files(cue_path: &Path) -> Vec<String> {
    let Ok(mut file) = File::open(cue_path) else {
        return Vec::new();
    };
    let mut buf = vec![0u8; MAX_CUE_BYTES];
    let Ok(n) = file.read(&mut buf) else {
        return Vec::new();
    };
    buf.truncate(n);
    let text = String::from_utf8_lossy(&buf);

    let mut out = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        let rest = if trimmed.as_bytes().len() >= 5
            && trimmed.as_bytes()[..5].eq_ignore_ascii_case(b"file ")
        {
            trimmed[5..].trim_start()
        } else {
            continue;
        };

        let target = if let Some(after_quote) = rest.strip_prefix('"') {
            after_quote.split('"').next().unwrap_or("")
        } else {
            rest.split_whitespace().next().unwrap_or("")
        };
        if let Some(name) = Path::new(target).file_name().and_then(|s| s.to_str()) {
            if !name.is_empty() {
                out.push(name.to_string());
            }
        }
    }
    out
}

/// Detects the console system implied by a directory name using word-level matching.
pub(super) fn system_from_folder_name(folder_name: &str) -> Option<&'static str> {
    let lower = folder_name.to_ascii_lowercase();
    let tokens: Vec<&str> = lower
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|t| !t.is_empty())
        .collect();
    if tokens.is_empty() {
        return None;
    }

    // Check multi-word phrases first so "playstation 2" does not match "playstation".
    let joined = tokens.join(" ");
    if joined.contains("playstation 3") {
        return Some("ps3");
    }
    if joined.contains("playstation 2") {
        return Some("ps2");
    }
    if joined.contains("playstation portable") {
        return Some("psp");
    }
    if joined.contains("playstation 1") || joined.contains("ps one") {
        return Some("ps1");
    }
    if joined.contains("wii u") {
        return Some("wiiu");
    }
    if joined.contains("nintendo 3ds") {
        return Some("3ds");
    }
    if joined.contains("nintendo ds") {
        return Some("ds");
    }
    if joined.contains("nintendo switch") && !joined.contains("switch 2") {
        return Some("switch");
    }
    if joined.contains("nintendo 64") {
        return Some("n64");
    }
    if joined.contains("super nintendo") || joined.contains("super famicom") {
        return Some("snes");
    }
    if joined.contains("game boy") || joined.contains("gameboy") {
        return Some("gb-gbc-gba");
    }
    if joined.contains("gamecube") || joined.contains("game cube") {
        return Some("gamecube-wii");
    }

    for &tok in &tokens {
        match tok {
            "3ds" => return Some("3ds"),
            "ds" | "nds" => return Some("ds"),
            "switch" | "nsw" => return Some("switch"),
            "wiiu" | "cemu" => return Some("wiiu"),
            "wii" | "gc" | "ngc" | "gamecube" | "dolphin" => return Some("gamecube-wii"),
            "gb" | "gbc" | "gba" => return Some("gb-gbc-gba"),
            "snes" | "sfc" => return Some("snes"),
            "nes" | "famicom" => return Some("nes"),
            "n64" => return Some("n64"),
            "ps3" => return Some("ps3"),
            "ps2" => return Some("ps2"),
            "psp" => return Some("psp"),
            "ps1" | "psx" | "psone" | "playstation" => return Some("ps1"),
            _ => {}
        }
    }

    None
}

/// Walks up to 3 ancestor directories to infer a console system from folder names.
pub(super) fn system_from_ancestors(path: &Path) -> Option<&'static str> {
    let mut cur = path.parent();
    for _ in 0..3 {
        let dir = cur?;
        if let Some(name) = dir.file_name().and_then(|n| n.to_str()) {
            if let Some(sys) = system_from_folder_name(name) {
                return Some(sys);
            }
        }
        cur = dir.parent();
    }
    None
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum IsoHeaderProbe {
    System(&'static str),
    PlayStationDisc,
    SoftwareIso,
    Unknown,
}

/// Reads small fixed offsets of an ISO/BIN disc image to identify console headers.
pub(super) fn probe_iso_header(path: &Path) -> IsoHeaderProbe {
    let Ok(mut file) = File::open(path) else {
        return IsoHeaderProbe::Unknown;
    };

    // Check GameCube / Wii 4-byte magic words at 0x18 and 0x1C.
    let mut head = [0u8; 32];
    if file.read_exact(&mut head).is_ok() {
        if head[0x18..0x1C] == [0x5D, 0x1C, 0x9E, 0xA3]
            || head[0x1C..0x20] == [0xC2, 0x33, 0x9F, 0x3D]
        {
            return IsoHeaderProbe::System("gamecube-wii");
        }
    }

    // Check PS3 disc header marker at 0x800.
    let mut ps3_hdr = [0u8; 32];
    if file.seek(SeekFrom::Start(0x800)).is_ok()
        && file.read_exact(&mut ps3_hdr).is_ok()
        && ps3_hdr.windows(12).any(|w| w == b"PlayStation3")
    {
        return IsoHeaderProbe::System("ps3");
    }

    // Check ISO 9660 Primary Volume Descriptor in 2048-byte sector (0x8000) or raw 2352-byte CD sectors.
    for pvd_offset in [0x8000u64, 16 * 2352 + 24, 16 * 2352 + 16] {
        let mut pvd = [0u8; 128];
        if file.seek(SeekFrom::Start(pvd_offset)).is_err() || file.read_exact(&mut pvd).is_err() {
            continue;
        }
        if pvd[0] != 0x01 || &pvd[1..6] != b"CD001" {
            continue;
        }
        let sys_id = String::from_utf8_lossy(&pvd[8..40]).to_ascii_uppercase();
        let vol_id = String::from_utf8_lossy(&pvd[40..72]).to_ascii_uppercase();

        if sys_id.contains("PSP GAME") {
            return IsoHeaderProbe::System("psp");
        }
        if sys_id.contains("PLAYSTATION3") || vol_id.contains("PS3VOLUME") {
            return IsoHeaderProbe::System("ps3");
        }
        if sys_id.contains("PLAYSTATION") {
            return IsoHeaderProbe::PlayStationDisc;
        }

        // Known non-console software / OS ISO signatures.
        const SOFTWARE_MARKERS: &[&str] = &[
            "LINUX",
            "WIN32",
            "WINDOWS",
            "APPLE",
            "MACOS",
            "FREEBSD",
            "UBUNTU",
            "DEBIAN",
            "FEDORA",
            "ARCH",
            "CCCOMA",
            "ESD-ISO",
            "IR5_",
            "OFFICE",
            "MEMTEST",
            "HIREN",
            "VBOX",
            "VIRTUALBOX",
            "GPARTED",
            "KALI",
            "MINT",
        ];
        if SOFTWARE_MARKERS
            .iter()
            .any(|m| sys_id.contains(m) || vol_id.contains(m))
        {
            return IsoHeaderProbe::SoftwareIso;
        }
        return IsoHeaderProbe::Unknown;
    }

    IsoHeaderProbe::Unknown
}

pub(super) fn resolve_playstation_disc(path: &Path, size_bytes: u64) -> &'static str {
    if let Some(sys) = system_from_ancestors(path) {
        if sys == "ps1" || sys == "ps2" || sys == "psp" || sys == "ps3" {
            return sys;
        }
    }
    // PS1 CD-ROM images fit under ~740 MiB; DVD images belong to PS2.
    if size_bytes > 750 * 1024 * 1024 {
        "ps2"
    } else {
        "ps1"
    }
}

/// Checks if a `.cso` file is a valid compressed ISO (`CISO` magic), rejecting DirectX shaders.
pub(super) fn is_valid_cso_image(path: &Path) -> bool {
    let Ok(mut file) = File::open(path) else {
        return false;
    };
    let mut hdr = [0u8; 24];
    if file.read_exact(&mut hdr).is_err() {
        return false;
    }
    if &hdr[0..4] != b"CISO" {
        return false;
    }
    let total_bytes = u64::from_le_bytes(hdr[8..16].try_into().unwrap_or([0; 8]));
    let block_size = u32::from_le_bytes(hdr[16..20].try_into().unwrap_or([0; 4]));
    total_bytes > 0 && block_size == 2048
}

/// Checks if a `.chd` file starts with the MAME CHD magic (`MComprHD`).
pub(super) fn is_valid_chd_image(path: &Path) -> bool {
    let Ok(mut file) = File::open(path) else {
        return false;
    };
    let mut magic = [0u8; 8];
    file.read_exact(&mut magic).is_ok() && &magic == b"MComprHD"
}

/// Extracts a 16-hex Switch title ID enclosed in `[` or `(` and `]` or `)`.
pub(super) fn extract_switch_title_id_from_name(name: &str) -> Option<String> {
    let bytes = name.as_bytes();
    for i in 0..bytes.len() {
        if bytes[i] != b'[' && bytes[i] != b'(' {
            continue;
        }
        let start = i + 1;
        if start + 16 >= bytes.len() {
            continue;
        }
        let close = bytes[start + 16];
        if close != b']' && close != b')' {
            continue;
        }
        let candidate = &bytes[start..start + 16];
        if candidate.iter().all(|b| b.is_ascii_hexdigit()) {
            let s = std::str::from_utf8(candidate).ok()?.to_ascii_lowercase();
            // Switch application/update/DLC title IDs start with 01 or 05 (homebrew/forwarders).
            if s.starts_with("01") || s.starts_with("05") {
                return Some(s);
            }
        }
    }
    None
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SwitchRole {
    Base,
    Update,
    Dlc,
}

pub(super) fn classify_switch_title_id(title_id: &str) -> SwitchRole {
    if title_id.ends_with("000") {
        SwitchRole::Base
    } else if title_id.ends_with("800") {
        SwitchRole::Update
    } else {
        SwitchRole::Dlc
    }
}

/// Reads a Switch NSP PFS0 header without decrypting anything.
/// Looks first at `*.tik` / `*.cert` filenames, then at plaintext `*.cnmt.xml`.
pub(super) fn inspect_nsp_pfs0(path: &Path) -> Option<(Option<String>, SwitchRole)> {
    let mut file = File::open(path).ok()?;
    let mut hdr = [0u8; 16];
    file.read_exact(&mut hdr).ok()?;
    if &hdr[0..4] != b"PFS0" {
        return None;
    }

    let file_count = u32::from_le_bytes(hdr[4..8].try_into().ok()?) as usize;
    let string_table_size = u32::from_le_bytes(hdr[8..12].try_into().ok()?) as usize;
    if file_count == 0 || file_count > MAX_PFS0_FILES || string_table_size > MAX_PFS0_STRING_TABLE {
        return None;
    }

    let entries_bytes_len = file_count.checked_mul(24)?;
    let mut table_buf = vec![0u8; entries_bytes_len.checked_add(string_table_size)?];
    file.read_exact(&mut table_buf).ok()?;

    let str_table = &table_buf[entries_bytes_len..];
    let data_start = 16u64 + entries_bytes_len as u64 + string_table_size as u64;
    let mut cnmt_xml_loc: Option<(u64, usize)> = None;

    for idx in 0..file_count {
        let base = idx * 24;
        let data_offset = u64::from_le_bytes(table_buf[base..base + 8].try_into().ok()?);
        let data_size = u64::from_le_bytes(table_buf[base + 8..base + 16].try_into().ok()?);
        let name_offset =
            u32::from_le_bytes(table_buf[base + 16..base + 20].try_into().ok()?) as usize;
        if name_offset >= str_table.len() {
            continue;
        }
        let end = str_table[name_offset..]
            .iter()
            .position(|&b| b == 0)
            .map(|rel| name_offset + rel)
            .unwrap_or(str_table.len());
        let entry_name = String::from_utf8_lossy(&str_table[name_offset..end]).to_ascii_lowercase();

        if entry_name.ends_with(".tik") || entry_name.ends_with(".cert") {
            if let Some(prefix) = entry_name.as_bytes().get(..16) {
                if prefix.iter().all(|b| b.is_ascii_hexdigit()) {
                    let tid = std::str::from_utf8(prefix).ok()?.to_string();
                    let role = classify_switch_title_id(&tid);
                    return Some((Some(tid), role));
                }
            }
        } else if entry_name.ends_with(".cnmt.xml")
            && data_size > 0
            && (data_size as usize) <= MAX_CNMT_XML_BYTES
            && cnmt_xml_loc.is_none()
        {
            cnmt_xml_loc = Some((data_start.checked_add(data_offset)?, data_size as usize));
        }
    }

    // Fallback: inspect plaintext `.cnmt.xml` inside the PFS0 container.
    if let Some((offset, size)) = cnmt_xml_loc {
        file.seek(SeekFrom::Start(offset)).ok()?;
        let mut xml_buf = vec![0u8; size];
        file.read_exact(&mut xml_buf).ok()?;
        let xml = String::from_utf8_lossy(&xml_buf);

        let tid = extract_xml_tag(&xml, "Id").and_then(|raw| {
            let clean = raw
                .trim()
                .trim_start_matches("0x")
                .trim_start_matches("0X")
                .to_ascii_lowercase();
            if clean.len() == 16 && clean.bytes().all(|b| b.is_ascii_hexdigit()) {
                Some(clean)
            } else {
                None
            }
        });
        if let Some(ref id) = tid {
            return Some((Some(id.clone()), classify_switch_title_id(id)));
        }
        if let Some(kind) = extract_xml_tag(&xml, "Type") {
            let role = match kind.trim().to_ascii_lowercase().as_str() {
                "application" => SwitchRole::Base,
                "patch" => SwitchRole::Update,
                "addoncontent" => SwitchRole::Dlc,
                _ => return None,
            };
            return Some((None, role));
        }
    }

    None
}

pub(super) fn extract_xml_tag<'a>(xml: &'a str, tag: &str) -> Option<&'a str> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = xml.find(&open)? + open.len();
    let end = xml[start..].find(&close)? + start;
    Some(&xml[start..end])
}

/// Conservative filename/size heuristic when a Switch file has neither filename nor PFS0 title ID.
pub(super) fn switch_heuristic_is_non_base(file_name: &str, size_bytes: u64, has_larger_sibling: bool) -> bool {
    let lower = file_name.to_ascii_lowercase();
    let tokens: Vec<&str> = lower
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|t| !t.is_empty())
        .collect();

    if tokens.iter().any(|&t| {
        matches!(
            t,
            "update" | "upd" | "patch" | "dlc" | "addon" | "unlock" | "unlocker"
        )
    }) {
        return true;
    }

    // Version tags like [v65536] or [v131072] (non-zero version) denote updates.
    for tok in &tokens {
        if let Some(rest) = tok.strip_prefix('v') {
            if !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit()) {
                if let Ok(ver) = rest.parse::<u64>() {
                    if ver >= 65536 {
                        return true;
                    }
                }
            }
        }
    }

    // Tiny DLC unlock tickets (< 512 KiB) sitting next to a full game file.
    if has_larger_sibling && size_bytes < 512 * 1024 {
        return true;
    }

    false
}

/// Evaluates whether a Switch file is a base game and returns its optional title ID.
pub(super) fn classify_switch_file(
    path: &Path,
    size_bytes: u64,
    has_larger_sibling: bool,
) -> Option<Option<String>> {
    let name = path.file_name()?.to_str()?;

    if let Some(tid) = extract_switch_title_id_from_name(name) {
        return match classify_switch_title_id(&tid) {
            SwitchRole::Base => Some(Some(tid)),
            SwitchRole::Update | SwitchRole::Dlc => None,
        };
    }

    let is_nsp = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case("nsp"))
        .unwrap_or(false);
    if is_nsp {
        if let Some((tid, role)) = inspect_nsp_pfs0(path) {
            return match role {
                SwitchRole::Base => Some(tid),
                SwitchRole::Update | SwitchRole::Dlc => None,
            };
        }
    }

    if switch_heuristic_is_non_base(name, size_bytes, has_larger_sibling) {
        return None;
    }

    Some(None)
}
