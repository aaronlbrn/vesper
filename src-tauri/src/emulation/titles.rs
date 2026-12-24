//! A readable title from the name of a file, and the same game found twice.

use super::*;

/// Produces a clean, human-readable game title suitable for display and cover lookup.
pub(super) fn clean_title(path: &Path) -> String {
    // Unpacked PS3 (`.../GameTitle/PS3_GAME/USRDIR/EBOOT.BIN`) and Wii U (`.../GameTitle/code/*.rpx`).
    let raw_name = if is_ps3_eboot(path) {
        path.parent()
            .and_then(|p| p.parent())
            .and_then(|p| p.parent())
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_string()
    } else if path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case("rpx"))
        .unwrap_or(false)
        && path
            .parent()
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .map(|s| s.eq_ignore_ascii_case("code"))
            .unwrap_or(false)
    {
        path.parent()
            .and_then(|p| p.parent())
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_string()
    } else {
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_string();
        if is_generic_dump_stem(&stem) {
            path.parent()
                .and_then(|p| p.file_name())
                .and_then(|n| n.to_str())
                .filter(|parent| !is_generic_container_folder(parent))
                .map(|s| s.to_string())
                .unwrap_or(stem)
        } else {
            stem
        }
    };

    clean_title_str(&raw_name)
}

pub(super) fn is_generic_dump_stem(stem: &str) -> bool {
    let trimmed = stem.trim();
    if trimmed.is_empty() {
        return true;
    }
    let upper = trimmed.to_ascii_uppercase();
    if upper.contains("CARTDUMP") || upper.contains("_CTR_") || upper.starts_with("CTR-") {
        return true;
    }
    // Pure hex title ID filename (e.g. `01006FE013472000`).
    if trimmed.len() >= 8 && trimmed.bytes().all(|b| b.is_ascii_hexdigit()) {
        return true;
    }
    matches!(
        upper.as_str(),
        "GAME" | "ROM" | "DUMP" | "IMAGE" | "DISC1" | "DISK1" | "CD1" | "EBOOT" | "MAIN"
    )
}

pub(super) fn is_generic_container_folder(name: &str) -> bool {
    let lower = name.trim().to_ascii_lowercase();
    system_from_folder_name(&lower).is_some()
        || matches!(
            lower.as_str(),
            "jeux" | "games" | "roms" | "rom" | "downloads" | "desktop"
        )
        || lower.starts_with("carte sd")
}

pub(super) fn clean_title_str(raw: &str) -> String {
    let mut s = raw.trim().to_string();

    // 1. Strip leading console tag like `[NDS]` or `[3DS]`.
    if s.starts_with('[') {
        if let Some(close) = s.find(']') {
            let inner = &s[1..close];
            if system_from_folder_name(inner).is_some() {
                s = s[close + 1..].trim_start().to_string();
            }
        }
    }

    // 2. Strip leading scene/catalog number with separator (e.g. `0451 - `, `3DS1773 - `, `5279 - `).
    s = strip_leading_release_number(&s);

    // 3. Remove 16-hex Switch title IDs even with mismatched delimiters like `(0100...]`!
    s = strip_delimited_title_ids(&s);

    // 4. Remove trailing dump markers attached with `-` / `_` / space before stripping tags.
    s = strip_trailing_dump_markers(&s);

    // 5. Strip bracketed `[...]` metadata tags (preserving single-letter infix like `Hub[K]iller`).
    s = strip_bracket_tags(&s);

    // 6. Strip parenthesized `(...)` release metadata (region, language, revision, group, CRC).
    s = strip_paren_metadata(&s);

    // 7. Replace underscores with spaces and clean dot-separated names that have no spaces.
    if s.contains('_') {
        s = s.replace('_', " ");
    }
    if !s.contains(' ') && s.matches('.').count() >= 2 {
        s = s.replace('.', " ");
    }

    // 8. Strip trailing region/dump/version suffixes left after tag removal.
    s = strip_trailing_dump_markers(&s);
    s = strip_trailing_region_suffix(&s);

    // 9. Remove stray unmatched trailing `]` and excessive trailing dots (`...`).
    while s.ends_with(']') && !s.contains('[') {
        s.pop();
    }
    if s.ends_with("..") {
        while s.ends_with('.') {
            s.pop();
        }
    }

    // 10. Collapse whitespace and trim stray edge punctuation.
    let collapsed: String = s.split_whitespace().collect::<Vec<_>>().join(" ");
    collapsed
        .trim_matches(|c: char| matches!(c, ' ' | '-' | '–' | '_' | ':' | ','))
        .trim()
        .to_string()
}

pub(super) fn strip_leading_release_number(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut i = 0;

    // Optional console prefix like `3DS`, `NDS`, `GBA`, `NSW`.
    const PREFIXES: &[&str] = &[
        "3DS", "NDS", "GBA", "GBC", "GB", "NSW", "SW", "GC", "WII", "PS1", "PS2", "PSP", "N64",
        "SNES", "NES",
    ];
    for pref in PREFIXES {
        let pref_bytes = pref.as_bytes();
        if bytes.len() > pref_bytes.len() && bytes[..pref_bytes.len()].eq_ignore_ascii_case(pref_bytes) {
            let next = bytes[pref_bytes.len()];
            if next.is_ascii_digit() || next == b' ' || next == b'#' {
                i = pref_bytes.len();
                break;
            }
        }
    }
    while i < bytes.len() && (bytes[i] == b' ' || bytes[i] == b'#') {
        i += 1;
    }

    let digit_start = i;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    let digit_count = i - digit_start;
    if !(3..=5).contains(&digit_count) {
        return s.to_string();
    }

    // Require an explicit dash separator so titles like `100 Classic Games` or `2048` stay intact.
    let mut j = i;
    while j < bytes.len() && bytes[j] == b' ' {
        j += 1;
    }
    if j < bytes.len() && bytes[j] == b'-' {
        j += 1;
        while j < bytes.len() && bytes[j] == b' ' {
            j += 1;
        }
        return s[j..].to_string();
    }
    s.to_string()
}

pub(super) fn strip_delimited_title_ids(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < bytes.len() {
        if (bytes[i] == b'[' || bytes[i] == b'(')
            && i + 17 < bytes.len()
            && (bytes[i + 17] == b']' || bytes[i + 17] == b')')
            && bytes[i + 1..i + 17].iter().all(|b| b.is_ascii_hexdigit())
        {
            i += 18;
            continue;
        }
        let ch = s[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

pub(super) fn strip_bracket_tags(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '[' {
            if let Some(rel_end) = chars[i + 1..].iter().position(|&c| c == ']') {
                let end = i + 1 + rel_end;
                let inner: String = chars[i + 1..end].iter().collect();
                // Keep single-char stylized letters inside words like `Hub[K]iller`.
                let infix_letter = inner.len() == 1
                    && i > 0
                    && end + 1 < chars.len()
                    && chars[i - 1].is_ascii_alphabetic()
                    && chars[end + 1].is_ascii_alphabetic();
                if !infix_letter {
                    i = end + 1;
                    continue;
                }
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

pub(super) fn strip_paren_metadata(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '(' {
            if let Some(rel_end) = chars[i + 1..].iter().position(|&c| c == ')') {
                let end = i + 1 + rel_end;
                let inner: String = chars[i + 1..end].iter().collect();
                if is_metadata_paren(&inner) {
                    i = end + 1;
                    continue;
                }
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

pub(super) fn is_metadata_paren(inner: &str) -> bool {
    let trimmed = inner.trim();
    if trimmed.is_empty() {
        return true;
    }
    let lower = trimmed.to_ascii_lowercase();

    // 8-hex CRC32 or 16-hex title ID.
    if (lower.len() == 8 || lower.len() == 16) && lower.bytes().all(|b| b.is_ascii_hexdigit()) {
        return true;
    }

    // Known domains or release groups/tags.
    if lower.contains(".com")
        || lower.contains(".net")
        || lower.contains(".org")
        || lower.starts_with("rev ")
        || lower.starts_with("v0")
        || lower.starts_with("v1.")
        || lower.starts_with("v2.")
        || lower.starts_with("multi")
        || lower.starts_with("ndsi ")
        || lower.starts_with("dsi ")
        || lower.starts_with("disc ")
        || lower.starts_with("disk ")
    {
        return true;
    }

    // Multi-language notation like `M8`, `M5`, `En,Ja,Fr,De,Es,It,Ko`.
    if lower.starts_with('m')
        && lower.len() >= 2
        && lower.len() <= 3
        && lower[1..].bytes().all(|b| b.is_ascii_digit())
    {
        return true;
    }

    let parts: Vec<&str> = lower
        .split(|c: char| matches!(c, ',' | '+' | '/' | '-' | ' '))
        .filter(|p| !p.is_empty())
        .collect();
    if parts.is_empty() {
        return true;
    }

    const META_TOKENS: &[&str] = &[
        "europe",
        "eur",
        "eu",
        "e",
        "usa",
        "us",
        "u",
        "france",
        "fra",
        "fr",
        "f",
        "japan",
        "jpn",
        "jp",
        "j",
        "ja",
        "world",
        "w",
        "uk",
        "germany",
        "ger",
        "de",
        "spain",
        "spa",
        "es",
        "italy",
        "ita",
        "it",
        "korea",
        "kor",
        "ko",
        "china",
        "chn",
        "zh",
        "nl",
        "sv",
        "no",
        "da",
        "fi",
        "pt",
        "ru",
        "pl",
        "en",
        "australia",
        "aus",
        "pal",
        "ntsc",
        "rf",
        "region",
        "free",
        "decrypted",
        "encrypted",
        "trimmed",
        "untrimmed",
        "eshop",
        "nsp",
        "xci",
        "cia",
        "3ds",
        "nds",
        "switch",
        "beta",
        "proto",
        "demo",
        "sample",
        "unl",
        "virtual",
        "console",
        "clean",
        "rev",
        "enhanced",
        "ndsi",
        "dsi",
    ];

    parts.iter().all(|p| META_TOKENS.contains(p))
}

pub(super) fn strip_trailing_dump_markers(s: &str) -> String {
    let mut cur = s.trim_end().to_string();
    const SUFFIXES: &[&str] = &[
        "-decrypted",
        "_decrypted",
        " decrypted",
        "-encrypted",
        "_encrypted",
        "-trimmed",
        "_trimmed",
        " trimmed",
        " v0",
        "_v0",
    ];
    loop {
        let lower = cur.to_ascii_lowercase();
        let mut changed = false;
        for suf in SUFFIXES {
            if lower.ends_with(suf) {
                cur.truncate(cur.len() - suf.len());
                cur = cur.trim_end().to_string();
                changed = true;
                break;
            }
        }
        if !changed {
            break;
        }
    }
    cur
}

pub(super) fn strip_trailing_region_suffix(s: &str) -> String {
    let mut cur = s.trim_end().to_string();
    const SUFFIXES: &[&str] = &[
        "-euro-multi-ind",
        "- eur multi6",
        "- eur multi5",
        "- eur multi",
        " eur multi6",
        " eur multi5",
        " eur",
        " fra",
        " usa",
        " jpn",
    ];
    let lower = cur.to_ascii_lowercase();
    for suf in SUFFIXES {
        if lower.ends_with(suf) && cur.len() > suf.len() + 2 {
            cur.truncate(cur.len() - suf.len());
            break;
        }
    }
    cur
}

/// Folds common accented Latin characters to ASCII for deduplication comparisons.
pub(super) fn fold_latin_char(c: char) -> &'static str {
    match c {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'À' | 'Á' | 'Â' | 'Ã' | 'Ä' | 'Å' => "a",
        'ç' | 'Ç' => "c",
        'è' | 'é' | 'ê' | 'ë' | 'È' | 'É' | 'Ê' | 'Ë' => "e",
        'ì' | 'í' | 'î' | 'ï' | 'Ì' | 'Í' | 'Î' | 'Ï' => "i",
        'ñ' | 'Ñ' => "n",
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'Ò' | 'Ó' | 'Ô' | 'Õ' | 'Ö' => "o",
        'ù' | 'ú' | 'û' | 'ü' | 'Ù' | 'Ú' | 'Û' | 'Ü' => "u",
        'ý' | 'ÿ' | 'Ý' => "y",
        'œ' | 'Œ' => "oe",
        'æ' | 'Æ' => "ae",
        _ => "",
    }
}

/// Returns true when a title or path denotes a modified/hacked edition that must stay distinct.
pub(super) fn has_mod_edition_marker(title: &str) -> bool {
    let lower = title.to_ascii_lowercase();
    const MARKERS: &[&str] = &[
        "randomiz",
        "nuzlocke",
        "shiny",
        "kaizo",
        "renegade",
        "hack",
        "romhack",
        "modded",
        "100%",
        "port with",
    ];
    MARKERS.iter().any(|m| lower.contains(m))
}

pub(super) fn dedup_title_key(title: &str) -> String {
    let mut out = String::with_capacity(title.len());
    for ch in title.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if ch == '%' {
            out.push('%');
        } else {
            let folded = fold_latin_char(ch);
            if !folded.is_empty() {
                out.push_str(folded);
            }
        }
    }
    out
}

/// Scores two duplicate candidates so the cleanest copy wins deterministically.
pub(super) fn candidate_quality_score(c: &DiscoveredGameFile) -> (u8, u8, u8, u8, u64) {
    let in_fulldex = u8::from(c.fulldex_exe.is_some());
    let name_lower = c
        .path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let not_trimmed = u8::from(!name_lower.contains("trimmed"));
    let format_pref = match c
        .path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .as_deref()
    {
        Some("nsp") => 2,
        Some("xci") => 1,
        _ => 1,
    };
    let has_mixed_case = u8::from(
        c.title.chars().any(|ch| ch.is_uppercase()) && c.title.chars().any(|ch| ch.is_lowercase()),
    );
    (in_fulldex, not_trimmed, format_pref, has_mixed_case, c.size_bytes)
}

/// Deduplicates games by Switch Title ID (for unmodified base games) and by `(system, title)`.
pub(super) fn deduplicate_games(candidates: Vec<DiscoveredGameFile>) -> Vec<DiscoveredGameFile> {
    // 1. Deduplicate Switch games sharing the same 16-hex Title ID (unless modified edition).
    let mut by_tid: HashMap<(&'static str, String), DiscoveredGameFile> = HashMap::new();
    let mut no_tid: Vec<DiscoveredGameFile> = Vec::new();

    for cand in candidates {
        if let Some(ref tid) = cand.title_id {
            if !has_mod_edition_marker(&cand.title) {
                let key = (cand.system, tid.clone());
                match by_tid.get(&key) {
                    Some(existing) if !should_replace_candidate(existing, &cand) => continue,
                    _ => {
                        by_tid.insert(key, cand);
                        continue;
                    }
                }
            }
        }
        no_tid.push(cand);
    }

    let mut stage1: Vec<DiscoveredGameFile> = by_tid.into_values().collect();
    stage1.extend(no_tid);

    // 2. Deduplicate by `(system, normalized_title_key)`.
    let mut by_title: HashMap<(&'static str, String), DiscoveredGameFile> = HashMap::new();
    for cand in stage1 {
        let key = (cand.system, dedup_title_key(&cand.title));
        match by_title.get(&key) {
            Some(existing) if !should_replace_candidate(existing, &cand) => continue,
            _ => {
                by_title.insert(key, cand);
            }
        }
    }

    by_title.into_values().collect()
}

pub(super) fn should_replace_candidate(existing: &DiscoveredGameFile, incoming: &DiscoveredGameFile) -> bool {
    let s_old = candidate_quality_score(existing);
    let s_new = candidate_quality_score(incoming);
    if s_new != s_old {
        return s_new > s_old;
    }
    if incoming.folder_order != existing.folder_order {
        return incoming.folder_order < existing.folder_order;
    }
    normalized_path_key(&incoming.path) < normalized_path_key(&existing.path)
}
