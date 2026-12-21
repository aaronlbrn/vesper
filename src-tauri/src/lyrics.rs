//! Synced and plain lyrics lookup via LRCLIB (`https://lrclib.net`), with bounded in-memory caching.

use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

const LRCLIB_GET: &str = "https://lrclib.net/api/get";
const LRCLIB_SEARCH: &str = "https://lrclib.net/api/search";
const HTTP_TIMEOUT: Duration = Duration::from_secs(8);
const MAX_RESPONSE_BYTES: u64 = 512 * 1024;
const CACHE_MAX: usize = 100;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LyricLine {
    pub time_ms: u64,
    pub text: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct LyricsResult {
    pub found: bool,
    pub instrumental: bool,
    pub lines: Vec<LyricLine>,
    pub plain: Option<String>,
}

static CACHE: OnceLock<Mutex<HashMap<String, LyricsResult>>> = OnceLock::new();

fn cache() -> &'static Mutex<HashMap<String, LyricsResult>> {
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn cache_key(title: &str, artist: &str, album: &str) -> String {
    format!(
        "{}\0{}\0{}",
        normalize_match(artist),
        normalize_match(title),
        normalize_match(album)
    )
}

fn normalize_match(s: &str) -> String {
    s.trim()
        .to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn url_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for b in input.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

fn parse_timestamp_ms(tag: &str) -> Option<u64> {
    let (m_str, s_str) = tag.split_once(':')?;
    let mins: f64 = m_str.trim().parse().ok()?;
    let sec_norm = match s_str.split_once(':') {
        Some((s, frac)) => format!("{s}.{frac}"),
        None => s_str.to_string(),
    };
    let secs: f64 = sec_norm.trim().parse().ok()?;
    if mins < 0.0 || !(0.0..60.0).contains(&secs) || !mins.is_finite() || !secs.is_finite() {
        return None;
    }
    Some(((mins * 60.0 + secs) * 1000.0).round() as u64)
}

fn strip_word_tags(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('<') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        if let Some(end) = after.find('>') {
            if parse_timestamp_ms(&after[..end]).is_some() {
                rest = &after[end + 1..];
                continue;
            }
        }
        out.push('<');
        rest = after;
    }
    out.push_str(rest);
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Parses standard or enhanced LRC text into sorted `(time_ms, text)` lines.
pub fn parse_lrc(lrc: &str) -> Vec<LyricLine> {
    let mut offset_ms: i64 = 0;
    let mut out: Vec<LyricLine> = Vec::new();

    for raw in lrc.lines() {
        let mut rest = raw.trim();
        let mut times = Vec::new();
        while let Some(after_open) = rest.strip_prefix('[') {
            let Some(close) = after_open.find(']') else {
                break;
            };
            let tag = &after_open[..close];
            if let Some(ms_str) = tag.strip_prefix("offset:") {
                if let Ok(v) = ms_str.trim().parse::<i64>() {
                    offset_ms = v;
                }
            } else if let Some(ms) = parse_timestamp_ms(tag) {
                times.push(ms);
            }
            rest = after_open[close + 1..].trim_start();
        }
        if times.is_empty() {
            continue;
        }
        let text = strip_word_tags(rest);
        for t in times {
            out.push(LyricLine {
                time_ms: t,
                text: text.clone(),
            });
        }
    }

    if offset_ms != 0 {
        for line in &mut out {
            let adjusted = (line.time_ms as i64).saturating_sub(offset_ms).max(0);
            line.time_ms = adjusted as u64;
        }
    }
    out.sort_by_key(|l| l.time_ms);
    out
}

fn result_from_entry(entry: &Value) -> Option<LyricsResult> {
    if entry["instrumental"].as_bool().unwrap_or(false) {
        return Some(LyricsResult {
            found: true,
            instrumental: true,
            lines: Vec::new(),
            plain: None,
        });
    }
    let synced = entry["syncedLyrics"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let plain = entry["plainLyrics"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    if let Some(lrc) = synced {
        let lines = parse_lrc(lrc);
        if !lines.is_empty() {
            return Some(LyricsResult {
                found: true,
                instrumental: false,
                lines,
                plain,
            });
        }
    }
    plain.map(|p| LyricsResult {
        found: true,
        instrumental: false,
        lines: Vec::new(),
        plain: Some(p),
    })
}

fn artists_match(expected: &str, candidate: &str) -> bool {
    let a = normalize_match(expected);
    let b = normalize_match(candidate);
    if a.is_empty() || b.is_empty() {
        return false;
    }
    if a == b || a.contains(&b) || b.contains(&a) {
        return true;
    }
    // Compare primary artist (before comma / feat)
    let first_a = expected
        .split([',', '&'])
        .next()
        .map(normalize_match)
        .unwrap_or_default();
    let first_b = candidate
        .split([',', '&'])
        .next()
        .map(normalize_match)
        .unwrap_or_default();
    !first_a.is_empty() && !first_b.is_empty() && (first_a == first_b || first_a.contains(&first_b) || first_b.contains(&first_a))
}

fn pick_best_search_match(items: &[Value], artist: &str, duration_ms: u64) -> Option<LyricsResult> {
    let target_secs = if duration_ms > 0 {
        Some(duration_ms as f64 / 1000.0)
    } else {
        None
    };

    let mut best: Option<(i64, LyricsResult)> = None;
    for entry in items {
        let cand_artist = entry["artistName"].as_str().unwrap_or_default();
        if !artists_match(artist, cand_artist) {
            continue;
        }
        let Some(res) = result_from_entry(entry) else {
            continue;
        };
        let mut score: i64 = if !res.lines.is_empty() { 1000 } else if res.instrumental { 500 } else { 200 };
        if let (Some(target), Some(dur)) = (target_secs, entry["duration"].as_f64()) {
            let diff = (dur - target).abs();
            if diff > 15.0 {
                continue;
            }
            score -= (diff * 20.0) as i64;
        }
        if best.as_ref().is_none_or(|(b_score, _)| score > *b_score) {
            best = Some((score, res));
        }
    }
    best.map(|(_, r)| r)
}

fn http_get_json(url: &str) -> Option<Value> {
    let agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global(Some(HTTP_TIMEOUT))
        .build()
        .new_agent();
    let mut resp = agent
        .get(url)
        .header(
            "User-Agent",
            concat!("Vesper/", env!("CARGO_PKG_VERSION"), " (https://github.com/aaronlbrn/vesper)"),
        )
        .call()
        .ok()?;
    if resp.status().as_u16() != 200 {
        return None;
    }
    let body = resp
        .body_mut()
        .with_config()
        .limit(MAX_RESPONSE_BYTES)
        .read_to_string()
        .ok()?;
    serde_json::from_str(&body).ok()
}

/// Fetches lyrics for a track from LRCLIB (exact match first, then search fallback).
pub fn fetch(title: &str, artist: &str, album: &str, duration_ms: u64) -> LyricsResult {
    let title = title.trim();
    let artist = artist.trim();
    let album = album.trim();
    if title.is_empty() || artist.is_empty() {
        return LyricsResult::default();
    }

    let key = cache_key(title, artist, album);
    if let Ok(guard) = cache().lock() {
        if let Some(hit) = guard.get(&key) {
            return hit.clone();
        }
    }

    let mut found: Option<LyricsResult> = None;

    // 1. Exact lookup on LRCLIB
    let mut exact_url = format!(
        "{LRCLIB_GET}?artist_name={}&track_name={}",
        url_encode(artist),
        url_encode(title)
    );
    if !album.is_empty() {
        exact_url.push_str(&format!("&album_name={}", url_encode(album)));
    }
    if duration_ms >= 1000 {
        exact_url.push_str(&format!("&duration={}", (duration_ms + 500) / 1000));
    }
    if let Some(json) = http_get_json(&exact_url) {
        found = result_from_entry(&json);
    }

    // 2. Fallback to search if exact didn't return synced lyrics
    if found.as_ref().is_none_or(|r| r.lines.is_empty() && !r.instrumental) {
        let search_url = format!(
            "{LRCLIB_SEARCH}?artist_name={}&track_name={}",
            url_encode(artist),
            url_encode(title)
        );
        if let Some(Value::Array(items)) = http_get_json(&search_url) {
            if let Some(best) = pick_best_search_match(&items, artist, duration_ms) {
                if !best.lines.is_empty() || found.is_none() {
                    found = Some(best);
                }
            }
        }
    }

    let result = found.unwrap_or_default();
    if let Ok(mut guard) = cache().lock() {
        if guard.len() >= CACHE_MAX {
            guard.clear();
        }
        guard.insert(key, result.clone());
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_synced_lrc_with_offset_and_enhanced_word_tags() {
        let lrc = "\
[ti:Test]
[offset:500]
[00:12.50]Première ligne
[00:15.00][00:30.00]<00:15.00>Refrain <00:15.40>chanté
[00:20.00]
";
        let lines = parse_lrc(lrc);
        assert_eq!(
            lines,
            vec![
                LyricLine { time_ms: 12_000, text: "Première ligne".into() },
                LyricLine { time_ms: 14_500, text: "Refrain chanté".into() },
                LyricLine { time_ms: 19_500, text: String::new() },
                LyricLine { time_ms: 29_500, text: "Refrain chanté".into() },
            ]
        );
    }

    #[test]
    fn picks_synced_match_closest_in_duration_and_rejects_wrong_artist() {
        let items = vec![
            json!({
                "artistName": "Autre Artiste",
                "trackName": "Test",
                "duration": 200.0,
                "syncedLyrics": "[00:01.00]Mauvais artiste"
            }),
            json!({
                "artistName": "Daft Punk",
                "trackName": "Test",
                "duration": 200.0,
                "plainLyrics": "Texte simple"
            }),
            json!({
                "artistName": "Daft Punk",
                "trackName": "Test",
                "duration": 201.0,
                "syncedLyrics": "[00:05.00]Bonne version"
            }),
        ];
        let best = pick_best_search_match(&items, "Daft Punk, Pharrell", 200_000).unwrap();
        assert!(best.found);
        assert_eq!(best.lines.len(), 1);
        assert_eq!(best.lines[0].text, "Bonne version");
    }
}
