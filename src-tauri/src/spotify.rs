//! Spotify Web API integration using Authorization Code with PKCE (no Client Secret).
//! Compliant with Spotify's 2026 Personal tier Web API and loopback Redirect URI rules.

use crate::secrets::dpapi;
use crate::settings::{data_dir, write_atomic};
use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::fs;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

mod api;
mod callback;
mod parse;

use api::*;
use callback::*;
use parse::*;

pub const REDIRECT_PORT: u16 = 43821;
/// Exact loopback Redirect URI to register in the Spotify Developer Dashboard.
pub const REDIRECT_URI: &str = "http://127.0.0.1:43821/callback";
/// Synthetic Spotify URI used by Vesper to represent and play the user's Liked Songs.
pub const LIKED_SONGS_URI: &str = "spotify:collection:tracks";

const ACCOUNTS_BASE: &str = "https://accounts.spotify.com";
const API_BASE: &str = "https://api.spotify.com/v1";
const SCOPES: &str = "playlist-read-private playlist-read-collaborative user-library-read user-read-playback-state user-modify-playback-state user-read-recently-played";

const CONNECT_TIMEOUT: Duration = Duration::from_secs(180);
const DEVICE_WAIT_TIMEOUT: Duration = Duration::from_secs(15);
const DEVICE_POLL_INTERVAL: Duration = Duration::from_millis(800);
const HTTP_TIMEOUT: Duration = Duration::from_secs(12);
const MAX_PLAYLISTS: usize = 200;
const MAX_CALLBACK_REQUEST_BYTES: usize = 8192;
const MAX_RESPONSE_BYTES: u64 = 4 * 1024 * 1024;
const MAX_RETRY_AFTER_SLEEP_SECS: u64 = 10;
const MAX_RETRY_AFTER_REPORT_SECS: u64 = 3600;
const TOKEN_REFRESH_MARGIN: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Account {
    pub client_id: String,
    pub connected: bool,
    pub name: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Playlist {
    pub uri: String,
    pub name: String,
    pub owner: String,
    pub image: Option<String>,
    pub tracks: u32,
}

/// On-disk format for `spotify.json`. Only the DPAPI-encrypted refresh token is persisted.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct StoredAccount {
    client_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    refresh_token_dpapi: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    display_name: Option<String>,
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    last_played_at: HashMap<String, u64>,
}

struct CachedAccessToken {
    client_id: String,
    token: String,
    expires_at: Instant,
}

#[derive(Debug, Clone)]
struct ApiEndpoints {
    accounts_base: String,
    api_base: String,
}

impl Default for ApiEndpoints {
    fn default() -> Self {
        Self {
            accounts_base: ACCOUNTS_BASE.to_string(),
            api_base: API_BASE.to_string(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PlayTarget<'a> {
    Context(&'a str),
    Track(&'a str),
    LikedSongs,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ConnectDevice {
    id: String,
    name: String,
    kind: String,
    is_active: bool,
    is_restricted: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ApiError {
    Unauthorized,
    NotFound(String),
    RateLimited { retry_after_secs: Option<u64>, quota_exceeded: bool },
    Message(String),
}

impl ApiError {
    fn into_user_message(self) -> String {
        match self {
            ApiError::Unauthorized => {
                tr!("La session Spotify a expiré : reconnectez votre compte.")
            }
            ApiError::NotFound(msg) => msg,
            ApiError::RateLimited {
                retry_after_secs,
                quota_exceeded,
            } => format_rate_limit_error(retry_after_secs, quota_exceeded),
            ApiError::Message(msg) => msg,
        }
    }
}

static STORAGE_LOCK: Mutex<()> = Mutex::new(());
static ACCESS_TOKENS: Mutex<Vec<CachedAccessToken>> = Mutex::new(Vec::new());
static CONNECTING: AtomicBool = AtomicBool::new(false);
static CONNECT_CANCELLED: AtomicBool = AtomicBool::new(false);

struct ConnectGuard;

impl ConnectGuard {
    fn acquire() -> Result<Self, String> {
        if CONNECTING
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return Err(tr!("Une connexion Spotify est déjà en cours."));
        }
        CONNECT_CANCELLED.store(false, Ordering::SeqCst);
        Ok(Self)
    }
}

impl Drop for ConnectGuard {
    fn drop(&mut self) {
        CONNECTING.store(false, Ordering::SeqCst);
    }
}

fn storage_path() -> PathBuf {
    data_dir().join("spotify.json")
}

fn clear_memory_token_for(client_id: &str) {
    if let Ok(mut guard) = ACCESS_TOKENS.lock() {
        guard.retain(|c| c.client_id != client_id);
    }
}

fn store_memory_token(client_id: &str, token: String, expires_in_secs: u64) {
    if let Ok(mut guard) = ACCESS_TOKENS.lock() {
        guard.retain(|c| c.client_id != client_id);
        guard.push(CachedAccessToken {
            client_id: client_id.to_string(),
            token,
            expires_at: Instant::now() + Duration::from_secs(expires_in_secs.max(30)),
        });
    }
}

fn get_valid_memory_token(client_id: &str) -> Option<String> {
    let guard = ACCESS_TOKENS.lock().ok()?;
    let cached = guard.iter().find(|c| c.client_id == client_id)?;
    if Instant::now() + TOKEN_REFRESH_MARGIN < cached.expires_at {
        Some(cached.token.clone())
    } else {
        None
    }
}

fn load_stored_from(path: &Path) -> StoredAccount {
    fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

fn save_stored_to(path: &Path, stored: &StoredAccount) -> Result<(), String> {
    if stored.client_id.is_empty() && stored.refresh_token_dpapi.is_none() {
        if path.exists() {
            fs::remove_file(path)
                .map_err(|_| tr!("Impossible d’enregistrer les réglages Spotify."))?;
        }
        return Ok(());
    }
    let json = serde_json::to_string_pretty(stored)
        .map_err(|_| tr!("Impossible d’enregistrer les réglages Spotify."))?;
    write_atomic(path, &json)
        .map_err(|_| tr!("Impossible d’enregistrer les réglages Spotify."))
}

/// Changing it would disconnect every account
const DPAPI_PURPOSE: &[u8] = b"vesper.spotify.refresh.v1";

fn encrypt_refresh_token(token: &str) -> Result<String, String> {
    let encrypted = dpapi::encrypt(token.as_bytes(), DPAPI_PURPOSE)?;
    Ok(base64::engine::general_purpose::STANDARD.encode(encrypted))
}

fn decrypt_refresh_token(encoded: &str) -> Result<String, String> {
    let raw = base64::engine::general_purpose::STANDARD
        .decode(encoded.trim())
        .map_err(|_| tr!("La session Spotify a expiré : reconnectez votre compte."))?;
    let plain = dpapi::decrypt(&raw, DPAPI_PURPOSE)
        .map_err(|_| tr!("La session Spotify a expiré : reconnectez votre compte."))?;
    String::from_utf8(plain)
        .map_err(|_| tr!("La session Spotify a expiré : reconnectez votre compte."))
}

/* ---------- Validation & Pure Helpers ---------- */

/// Validates a Spotify Client ID (32 ASCII hexadecimal characters) and normalizes it to lowercase.
fn validate_client_id(raw: &str) -> Result<Option<String>, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if trimmed.len() == 32 && trimmed.bytes().all(|b| b.is_ascii_hexdigit()) {
        Ok(Some(trimmed.to_ascii_lowercase()))
    } else {
        Err(tr!("L’identifiant client Spotify doit contenir exactement 32 caractères hexadécimaux."))
    }
}

/// Strictly validates a playable Spotify URI (`spotify:playlist:...`, `spotify:album:...`,
/// `spotify:track:...`, or Vesper's Liked Songs URI `spotify:collection:tracks`).
fn parse_play_target(uri: &str) -> Result<PlayTarget<'_>, String> {
    let trimmed = uri.trim();
    if trimmed == LIKED_SONGS_URI {
        return Ok(PlayTarget::LikedSongs);
    }
    let mut parts = trimmed.split(':');
    let scheme = parts.next();
    let kind = parts.next();
    let id = parts.next();
    let extra = parts.next();
    if scheme != Some("spotify") || extra.is_some() {
        return Err(crate::lang::technical("Adresse Spotify invalide."));
    }
    let Some(id) = id else {
        return Err(crate::lang::technical("Adresse Spotify invalide."));
    };
    // Spotify base62 IDs are alphanumeric (typically 22 chars).
    if id.is_empty() || id.len() > 64 || !id.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return Err(crate::lang::technical("Adresse Spotify invalide."));
    }
    match kind {
        Some("playlist") | Some("album") => Ok(PlayTarget::Context(trimmed)),
        Some("track") => Ok(PlayTarget::Track(trimmed)),
        _ => Err(crate::lang::technical("Type de contenu Spotify non pris en charge.")),
    }
}

/// Validates that a Spotify image URL is HTTPS and hosted on an official Spotify CDN domain.
fn sanitize_image_url(url: &str) -> Option<String> {
    let trimmed = url.trim();
    let rest = trimmed.strip_prefix("https://")?;
    if rest.is_empty() || rest.bytes().any(|b| b.is_ascii_control() || b == b' ') {
        return None;
    }
    let authority = rest.split(['/', '?', '#']).next()?;
    if authority.is_empty() || authority.contains('@') || authority.contains(':') {
        return None;
    }
    let host = authority.to_ascii_lowercase();
    if host == "scdn.co"
        || host.ends_with(".scdn.co")
        || host == "spotifycdn.com"
        || host.ends_with(".spotifycdn.com")
    {
        Some(trimmed.to_string())
    } else {
        None
    }
}

fn pick_best_image(images: Option<&Value>) -> Option<String> {
    images?
        .as_array()?
        .iter()
        .filter_map(|img| img["url"].as_str())
        .find_map(sanitize_image_url)
}

fn url_encode_form(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for byte in input.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{:02X}", byte));
        }
    }
    out
}

fn url_decode_query(input: &str) -> Option<String> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).ok()?;
                let val = u8::from_str_radix(hex, 16).ok()?;
                out.push(val);
                i += 3;
            }
            b'%' => return None,
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8(out).ok()
}

fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

/* ---------- SHA-256 & PKCE (RFC 7636) ---------- */

/// Standard FIPS 180-4 SHA-256 used for PKCE S256 code challenge derivation.
fn sha256(data: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];

    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];

    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut padded = Vec::with_capacity((data.len() + 9 + 63) & !63);
    padded.extend_from_slice(data);
    padded.push(0x80);
    while (padded.len() % 64) != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in padded.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for (i, word) in chunk.as_chunks::<4>().0.iter().enumerate() {
            w[i] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }

        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }

        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }

    let mut digest = [0u8; 32];
    for (i, word) in h.iter().enumerate() {
        digest[i * 4..(i + 1) * 4].copy_from_slice(&word.to_be_bytes());
    }
    digest
}

fn pkce_code_challenge(verifier: &str) -> String {
    let hash = sha256(verifier.as_bytes());
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(hash)
}

fn generate_random_base64url(num_bytes: usize) -> Result<String, String> {
    let mut buf = vec![0u8; num_bytes];
    crypto::fill_random(&mut buf)?;
    Ok(base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(buf))
}

fn build_authorize_url(
    accounts_base: &str,
    client_id: &str,
    redirect_uri: &str,
    state: &str,
    challenge: &str,
) -> String {
    format!(
        "{accounts_base}/authorize?client_id={}&response_type=code&redirect_uri={}&state={}&scope={}&code_challenge_method=S256&code_challenge={}",
        url_encode_form(client_id),
        url_encode_form(redirect_uri),
        url_encode_form(state),
        url_encode_form(SCOPES),
        url_encode_form(challenge),
    )
}

/* ---------- Local Callback HTTP Parsing ---------- */

/* ---------- HTTP Client & Error Classification ---------- */

/* ---------- Response Parsing ---------- */

/* ---------- Core Operations (testable with custom path/endpoints) ---------- */

fn account_at(path: &Path) -> Account {
    let _lock = STORAGE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let stored = load_stored_from(path);
    if stored.client_id.is_empty() {
        return Account::default();
    }
    match stored.refresh_token_dpapi.as_deref() {
        None => Account {
            client_id: stored.client_id,
            connected: false,
            name: None,
            error: None,
        },
        Some(enc) => match decrypt_refresh_token(enc) {
            Ok(_) => Account {
                client_id: stored.client_id,
                connected: true,
                name: stored.display_name,
                error: None,
            },
            Err(err) => Account {
                client_id: stored.client_id,
                connected: false,
                name: None,
                error: Some(err),
            },
        },
    }
}

fn set_client_id_at(path: &Path, id: &str) -> Result<Account, String> {
    let validated = validate_client_id(id)?;
    let _lock = STORAGE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut stored = load_stored_from(path);
    match validated {
        None => {
            clear_memory_token_for(&stored.client_id);
            stored = StoredAccount::default();
            save_stored_to(path, &stored)?;
            Ok(Account::default())
        }
        Some(new_id) => {
            if stored.client_id != new_id {
                clear_memory_token_for(&stored.client_id);
                stored.client_id = new_id;
                stored.refresh_token_dpapi = None;
                stored.display_name = None;
                save_stored_to(path, &stored)?;
            }
            let connected = stored.refresh_token_dpapi.is_some();
            Ok(Account {
                client_id: stored.client_id,
                connected,
                name: if connected { stored.display_name } else { None },
                error: None,
            })
        }
    }
}

fn disconnect_at(path: &Path) -> Account {
    CONNECT_CANCELLED.store(true, Ordering::SeqCst);
    let _lock = STORAGE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut stored = load_stored_from(path);
    clear_memory_token_for(&stored.client_id);
    stored.refresh_token_dpapi = None;
    stored.display_name = None;
    let _ = save_stored_to(path, &stored);
    Account {
        client_id: stored.client_id,
        connected: false,
        name: None,
        error: None,
    }
}

fn finish_connect_with_code(
    path: &Path,
    endpoints: &ApiEndpoints,
    client_id: &str,
    redirect_uri: &str,
    code: &str,
    code_verifier: &str,
) -> Result<Account, String> {
    let token_res = post_token_form(
        endpoints,
        &[
            ("grant_type", "authorization_code"),
            ("code", code),
            ("redirect_uri", redirect_uri),
            ("client_id", client_id),
            ("code_verifier", code_verifier),
        ],
    )?;
    let refresh_token = token_res
        .refresh_token
        .ok_or_else(|| tr!("Échec de la connexion à Spotify. Réessayez."))?;

    // Verify allowlist access immediately via GET /v1/me (Spotify checks allowlist on API calls).
    let agent = http_agent();
    let me_url = format!("{}/me", endpoints.api_base);
    let (_, me_body) = call_api_once(&agent, "GET", &me_url, &token_res.access_token, None)
        .map_err(ApiError::into_user_message)?;
    let display_name = parse_profile_name(&me_body);

    let encrypted_rt = encrypt_refresh_token(&refresh_token)?;
    store_memory_token(client_id, token_res.access_token, token_res.expires_in);
    {
        let _lock = STORAGE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let prev = load_stored_from(path);
        let stored = StoredAccount {
            client_id: client_id.to_string(),
            refresh_token_dpapi: Some(encrypted_rt),
            display_name: display_name.clone(),
            last_played_at: prev.last_played_at,
        };
        save_stored_to(path, &stored)?;
    }

    Ok(Account {
        client_id: client_id.to_string(),
        connected: true,
        name: display_name,
        error: None,
    })
}

fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Parses an ISO-8601 UTC timestamp like `2026-12-19T17:45:12.345Z` into Unix seconds.
fn parse_iso8601_unix(ts: &str) -> Option<u64> {
    let s = ts.trim();
    if s.len() < 19 {
        return None;
    }
    let bytes = s.as_bytes();
    if bytes[4] != b'-' || bytes[7] != b'-' || (bytes[10] != b'T' && bytes[10] != b't')
        || bytes[13] != b':' || bytes[16] != b':'
    {
        return None;
    }
    let year: i64 = s[0..4].parse().ok()?;
    let month: i64 = s[5..7].parse().ok()?;
    let day: i64 = s[8..10].parse().ok()?;
    let hour: i64 = s[11..13].parse().ok()?;
    let minute: i64 = s[14..16].parse().ok()?;
    let second: i64 = s[17..19].parse().ok()?;
    if !(1970..=2999).contains(&year)
        || !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || !(0..=23).contains(&hour)
        || !(0..=59).contains(&minute)
        || !(0..=60).contains(&second)
    {
        return None;
    }
    // Howard Hinnant's civil-from-days inverse (days since 1970-01-01).
    let y = year - if month <= 2 { 1 } else { 0 };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = month + if month > 2 { -3 } else { 9 };
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    let secs = days * 86_400 + hour * 3_600 + minute * 60 + second;
    u64::try_from(secs).ok()
}

/// Normalizes a Spotify playback context URI (maps user collection URIs to `LIKED_SONGS_URI`).
fn normalize_context_uri(uri: &str) -> Option<String> {
    let trimmed = uri.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed == LIKED_SONGS_URI
        || (trimmed.starts_with("spotify:user:") && trimmed.ends_with(":collection"))
        || trimmed == "spotify:collection"
    {
        return Some(LIKED_SONGS_URI.to_string());
    }
    if trimmed.starts_with("spotify:playlist:") {
        return Some(trimmed.to_string());
    }
    None
}

/// Extracts the most recent `played_at` Unix timestamp per playlist/collection URI from
/// `GET /v1/me/player/recently-played`.
fn parse_recently_played_contexts(body: &str) -> HashMap<String, u64> {
    let mut map: HashMap<String, u64> = HashMap::new();
    let Ok(json) = serde_json::from_str::<Value>(body) else {
        return map;
    };
    let Some(items) = json["items"].as_array() else {
        return map;
    };
    for item in items {
        let Some(uri) = item["context"]["uri"].as_str().and_then(normalize_context_uri) else {
            continue;
        };
        let Some(played_at) = item["played_at"].as_str().and_then(parse_iso8601_unix) else {
            continue;
        };
        map.entry(uri)
            .and_modify(|prev| {
                if played_at > *prev {
                    *prev = played_at;
                }
            })
            .or_insert(played_at);
    }
    map
}

/// Extracts the currently playing playlist/collection URI from `GET /v1/me/player`.
fn parse_current_playback_context(body: &str) -> Option<String> {
    if body.trim().is_empty() {
        return None;
    }
    let json: Value = serde_json::from_str(body).ok()?;
    json["context"]["uri"]
        .as_str()
        .and_then(normalize_context_uri)
}

/// Sorts playlists from most recently played to least recently played while preserving
/// Spotify's original relative order for playlists without playback history.
fn sort_playlists_by_recency(
    playlists: &mut [Playlist],
    recency: &HashMap<String, u64>,
    current_uri: Option<&str>,
) {
    playlists.sort_by(|a, b| {
        let score = |uri: &str| -> u64 {
            if current_uri.is_some_and(|cur| cur == uri) {
                u64::MAX
            } else {
                recency.get(uri).copied().unwrap_or(0)
            }
        };
        score(&b.uri).cmp(&score(&a.uri))
    });
}

fn record_playlist_played_at(path: &Path, uri: &str, now_unix: u64) {
    let Some(norm) = normalize_context_uri(uri) else {
        return;
    };
    let _lock = STORAGE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut stored = load_stored_from(path);
    if stored.client_id.is_empty() && stored.refresh_token_dpapi.is_none() {
        return;
    }
    stored.last_played_at.insert(norm, now_unix);
    let _ = save_stored_to(path, &stored);
}

fn playlists_at(path: &Path, endpoints: &ApiEndpoints) -> Result<Vec<Playlist>, String> {
    let mut results = Vec::new();
    let (owner_name, mut recency) = {
        let _lock = STORAGE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let stored = load_stored_from(path);
        (stored.display_name.unwrap_or_default(), stored.last_played_at)
    };

    // Include Liked Songs first if the API still allows GET /v1/me/tracks.
    let liked_url = format!("{}/me/tracks?limit=1", endpoints.api_base);
    if let Ok((_, body)) = api_request_at(path, endpoints, "GET", &liked_url, None) {
        if let Some(liked) = parse_liked_songs_summary(&body, &owner_name) {
            results.push(liked);
        }
    }

    let mut next_url = Some(format!("{}/me/playlists?limit=50", endpoints.api_base));
    let mut playlist_count = 0usize;
    let mut pages = 0usize;

    while let Some(url) = next_url.take() {
        // Never send the Bearer token to a URL outside the configured API origin.
        if !url.starts_with(&endpoints.api_base) {
            break;
        }
        pages += 1;
        if pages > 10 {
            break;
        }
        let (_, body) = api_request_at(path, endpoints, "GET", &url, None)
            .map_err(ApiError::into_user_message)?;
        let (page_items, next) = parse_playlists_page(&body)?;
        for pl in page_items {
            if playlist_count >= MAX_PLAYLISTS {
                break;
            }
            results.push(pl);
            playlist_count += 1;
        }
        if playlist_count >= MAX_PLAYLISTS {
            break;
        }
        next_url = next;
    }

    // Best-effort recency signals from Spotify: recently played tracks + active playback context.
    let recent_url = format!("{}/me/player/recently-played?limit=50", endpoints.api_base);
    if let Ok((_, body)) = api_request_at(path, endpoints, "GET", &recent_url, None) {
        for (uri, ts) in parse_recently_played_contexts(&body) {
            recency
                .entry(uri)
                .and_modify(|prev| {
                    if ts > *prev {
                        *prev = ts;
                    }
                })
                .or_insert(ts);
        }
    }

    let player_url = format!("{}/me/player", endpoints.api_base);
    let current_uri = api_request_at(path, endpoints, "GET", &player_url, None)
        .ok()
        .and_then(|(_, body)| parse_current_playback_context(&body));

    sort_playlists_by_recency(&mut results, &recency, current_uri.as_deref());

    Ok(results)
}

fn play_at(
    path: &Path,
    endpoints: &ApiEndpoints,
    uri: &str,
    computer_name: Option<&str>,
    wait_timeout: Duration,
    poll_interval: Duration,
) -> Result<(), String> {
    let target = parse_play_target(uri)?;

    // Build payload upfront so invalid/empty Liked Songs fail immediately without waiting 15s.
    let payload = match target {
        PlayTarget::Context(ctx) => json!({ "context_uri": ctx }).to_string(),
        PlayTarget::Track(track) => json!({ "uris": [track] }).to_string(),
        PlayTarget::LikedSongs => {
            let url = format!("{}/me/tracks?limit=50", endpoints.api_base);
            let (_, body) = api_request_at(path, endpoints, "GET", &url, None)
                .map_err(ApiError::into_user_message)?;
            let uris = parse_saved_track_uris(&body)?;
            if uris.is_empty() {
                return Err(tr!("Aucun titre aimé à lancer."));
            }
            json!({ "uris": uris }).to_string()
        }
    };

    let devices_url = format!("{}/me/player/devices", endpoints.api_base);
    let deadline = Instant::now() + wait_timeout;

    loop {
        let (_, dev_body) = api_request_at(path, endpoints, "GET", &devices_url, None)
            .map_err(ApiError::into_user_message)?;
        let devices = parse_devices(&dev_body)?;
        if let Some(device_id) = pick_local_device(&devices, computer_name) {
            let play_url = format!(
                "{}/me/player/play?device_id={}",
                endpoints.api_base,
                url_encode_form(&device_id)
            );
            match api_request_at(path, endpoints, "PUT", &play_url, Some(&payload)) {
                Ok(_) => {
                    record_playlist_played_at(path, uri, now_unix_secs());
                    return Ok(());
                }
                Err(ApiError::NotFound(_)) if Instant::now() < deadline => {
                    // Device just registered and may need a moment before accepting playback.
                    thread::sleep(poll_interval);
                    continue;
                }
                Err(err) => return Err(err.into_user_message()),
            }
        }
        if Instant::now() >= deadline {
            return Err(
                tr!("Spotify est fermé ou n’apparaît pas encore sur ce PC. Ouvrez Spotify puis réessayez."),
            );
        }
        thread::sleep(poll_interval);
    }
}

/* ---------- Public API ---------- */

/// Returns the current Spotify account status without exposing any tokens.
pub fn account() -> Account {
    account_at(&storage_path())
}

/// Validates and stores the user's Spotify Client ID (32 hex chars), or clears everything if empty.
pub fn set_client_id(id: &str) -> Result<Account, String> {
    set_client_id_at(&storage_path(), id)
}

/// Runs the Authorization Code with PKCE flow in the default browser using a local 127.0.0.1 callback.
pub fn connect() -> Result<Account, String> {
    let _guard = ConnectGuard::acquire()?;
    let path = storage_path();
    let client_id = {
        let _lock = STORAGE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        load_stored_from(&path).client_id
    };
    if validate_client_id(&client_id)?.is_none() {
        return Err(tr!("Renseignez d’abord votre identifiant client Spotify."));
    }

    let verifier = generate_random_base64url(64)?;
    let challenge = pkce_code_challenge(&verifier);
    let state = generate_random_base64url(32)?;

    let addr = SocketAddr::from(([127, 0, 0, 1], REDIRECT_PORT));
    let listener = TcpListener::bind(addr).map_err(|_| {
        tr!("Un autre programme empêche la connexion à Spotify (port {REDIRECT_PORT}) : fermez-le puis réessayez.", REDIRECT_PORT)
    })?;

    let endpoints = ApiEndpoints::default();
    let auth_url = build_authorize_url(
        &endpoints.accounts_base,
        &client_id,
        REDIRECT_URI,
        &state,
        &challenge,
    );
    platform::open_browser(&auth_url)?;

    let code = wait_for_callback(listener, &state, CONNECT_TIMEOUT, &CONNECT_CANCELLED)?;
    finish_connect_with_code(&path, &endpoints, &client_id, REDIRECT_URI, &code, &verifier)
}

/// Cancels an in-progress `connect()` flow.
pub fn cancel_connect() {
    CONNECT_CANCELLED.store(true, Ordering::SeqCst);
}

/// Removes the stored refresh token and clears in-memory credentials while keeping the Client ID.
pub fn disconnect() -> Account {
    disconnect_at(&storage_path())
}

/// Lists the user's playlists (following pagination up to 200) plus Liked Songs when available.
pub fn playlists() -> Result<Vec<Playlist>, String> {
    playlists_at(&storage_path(), &ApiEndpoints::default())
}

/// Starts playback of a strictly validated Spotify URI on THIS PC's Spotify Connect device,
/// waiting up to 15 seconds for the device to appear if Spotify was just opened.
pub fn play(uri: &str) -> Result<(), String> {
    let host = platform::computer_name();
    play_at(
        &storage_path(),
        &ApiEndpoints::default(),
        uri,
        host.as_deref(),
        DEVICE_WAIT_TIMEOUT,
        DEVICE_POLL_INTERVAL,
    )
}

/* ---------- Platform Helpers (DPAPI, CSPRNG, Browser, Hostname) ---------- */

#[cfg(windows)]
mod crypto {
    use windows::Win32::Security::Cryptography::{
        BCryptGenRandom, BCRYPT_USE_SYSTEM_PREFERRED_RNG,
    };

    pub fn fill_random(buf: &mut [u8]) -> Result<(), String> {
        let status = unsafe { BCryptGenRandom(None, buf, BCRYPT_USE_SYSTEM_PREFERRED_RNG) };
        if status.is_ok() {
            Ok(())
        } else {
            Err(crate::lang::technical("Impossible de générer des données aléatoires sécurisées."))
        }
    }
}

#[cfg(not(windows))]
mod crypto {
    pub fn fill_random(_buf: &mut [u8]) -> Result<(), String> {
        Err(crate::lang::technical("Chiffrement Windows indisponible sur cette plateforme."))
    }
}

#[cfg(windows)]
mod platform {
    use windows::core::{w, PCWSTR, PWSTR};
    use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
    use windows::Win32::System::SystemInformation::{
        ComputerNameDnsHostname, GetComputerNameExW,
    };
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    pub fn open_browser(url: &str) -> Result<(), String> {
        if !url.starts_with("https://accounts.spotify.com/authorize?") {
            return Err(crate::lang::technical("Adresse de connexion Spotify invalide."));
        }
        let url_w: Vec<u16> = url.encode_utf16().chain(std::iter::once(0)).collect();
        let code = unsafe {
            let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let res = ShellExecuteW(
                None,
                w!("open"),
                PCWSTR(url_w.as_ptr()),
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            );
            if com.is_ok() {
                CoUninitialize();
            }
            res.0 as isize
        };
        if code > 32 {
            Ok(())
        } else {
            Err(tr!("Impossible d’ouvrir le navigateur pour connecter Spotify."))
        }
    }

    pub fn computer_name() -> Option<String> {
        let mut size = 0u32;
        let _ = unsafe { GetComputerNameExW(ComputerNameDnsHostname, None, &mut size) };
        if size > 0 {
            let mut buf = vec![0u16; size as usize];
            if unsafe {
                GetComputerNameExW(
                    ComputerNameDnsHostname,
                    Some(PWSTR(buf.as_mut_ptr())),
                    &mut size,
                )
            }
            .is_ok()
            {
                let name = String::from_utf16_lossy(&buf[..size as usize]);
                let trimmed = name.trim();
                if !trimmed.is_empty() {
                    return Some(trimmed.to_string());
                }
            }
        }
        std::env::var("COMPUTERNAME")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
    }
}

#[cfg(not(windows))]
mod platform {
    pub fn open_browser(_url: &str) -> Result<(), String> {
        Err("Connexion Spotify disponible uniquement sous Windows.".to_string())
    }
    pub fn computer_name() -> Option<String> {
        None
    }
}

#[cfg(test)]
mod tests;
