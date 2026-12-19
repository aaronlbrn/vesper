//! Spotify Web API integration using Authorization Code with PKCE (no Client Secret).
//! Compliant with Spotify's 2026 Personal tier Web API and loopback Redirect URI rules.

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
                "La session Spotify a expiré : reconnectez votre compte.".to_string()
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
            return Err("Une connexion Spotify est déjà en cours.".to_string());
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
                .map_err(|_| "Impossible de supprimer le fichier de session Spotify.".to_string())?;
        }
        return Ok(());
    }
    let json = serde_json::to_string_pretty(stored)
        .map_err(|_| "Impossible de sérialiser le compte Spotify.".to_string())?;
    write_atomic(path, &json)
        .map_err(|_| "Impossible d’enregistrer les réglages Spotify.".to_string())
}

fn encrypt_refresh_token(token: &str) -> Result<String, String> {
    let encrypted = crypto::dpapi_encrypt(token.as_bytes())?;
    Ok(base64::engine::general_purpose::STANDARD.encode(encrypted))
}

fn decrypt_refresh_token(encoded: &str) -> Result<String, String> {
    let raw = base64::engine::general_purpose::STANDARD
        .decode(encoded.trim())
        .map_err(|_| "Session Spotify illisible : reconnectez votre compte.".to_string())?;
    let plain = crypto::dpapi_decrypt(&raw)?;
    String::from_utf8(plain)
        .map_err(|_| "Session Spotify illisible : reconnectez votre compte.".to_string())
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
        Err("L’identifiant client Spotify doit contenir exactement 32 caractères hexadécimaux.".to_string())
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
        return Err("Adresse Spotify invalide.".to_string());
    }
    let Some(id) = id else {
        return Err("Adresse Spotify invalide.".to_string());
    };
    // Spotify base62 IDs are alphanumeric (typically 22 chars).
    if id.is_empty() || id.len() > 64 || !id.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return Err("Adresse Spotify invalide.".to_string());
    }
    match kind {
        Some("playlist") | Some("album") => Ok(PlayTarget::Context(trimmed)),
        Some("track") => Ok(PlayTarget::Track(trimmed)),
        _ => Err("Type de contenu Spotify non pris en charge.".to_string()),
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

    for chunk in padded.chunks_exact(64) {
        let mut w = [0u32; 64];
        for (i, word) in chunk.chunks_exact(4).enumerate() {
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

#[derive(Debug, PartialEq, Eq)]
enum CallbackOutcome {
    Ignore,
    Code(String),
    Denied,
    InvalidState,
    BadRequest,
}

/// Parses the first line of an HTTP request sent to the local OAuth callback listener.
fn parse_callback_request(request: &str, expected_state: &str) -> CallbackOutcome {
    let Some(first_line) = request.lines().next() else {
        return CallbackOutcome::BadRequest;
    };
    let mut parts = first_line.split_whitespace();
    let method = parts.next().unwrap_or_default();
    let target = parts.next().unwrap_or_default();
    if method != "GET" {
        return CallbackOutcome::Ignore;
    }
    let (path, query) = match target.split_once('?') {
        Some((p, q)) => (p, q),
        None => (target, ""),
    };
    if path != "/callback" {
        return CallbackOutcome::Ignore;
    }

    let mut code: Option<String> = None;
    let mut state: Option<String> = None;
    let mut error: Option<String> = None;

    for pair in query.split('&').filter(|s| !s.is_empty()) {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        let Some(val) = url_decode_query(v) else {
            return CallbackOutcome::BadRequest;
        };
        match k {
            "code" => code = Some(val),
            "state" => state = Some(val),
            "error" => error = Some(val),
            _ => {}
        }
    }

    let Some(got_state) = state else {
        return CallbackOutcome::InvalidState;
    };
    if expected_state.is_empty() || !ct_eq(got_state.as_bytes(), expected_state.as_bytes()) {
        return CallbackOutcome::InvalidState;
    }
    if error.is_some() {
        return CallbackOutcome::Denied;
    }
    match code {
        Some(c) if !c.is_empty() && !c.bytes().any(|b| b.is_ascii_control()) => {
            CallbackOutcome::Code(c)
        }
        _ => CallbackOutcome::BadRequest,
    }
}

fn callback_html(title: &str, body: &str) -> String {
    format!(
        "<!doctype html><html lang=\"fr\"><head><meta charset=\"utf-8\"><title>{title}</title>\
         <style>body{{font-family:system-ui,sans-serif;background:#0b0d11;color:#f3f4f6;\
         display:flex;align-items:center;justify-content:center;min-height:100vh;margin:0;\
         text-align:center;padding:24px}}main{{max-width:420px}}h1{{font-size:1.35rem;margin:0 0 12px}}\
         p{{color:#cbd5e1;line-height:1.5;margin:0}}</style></head>\
         <body><main><h1>{title}</h1><p>{body}</p></main></body></html>"
    )
}

fn write_http_response(stream: &mut TcpStream, status: &str, html: &str) {
    let response = format!(
        "HTTP/1.1 {status}\r\n\
         Content-Type: text/html; charset=utf-8\r\n\
         Content-Length: {}\r\n\
         Cache-Control: no-store\r\n\
         Referrer-Policy: no-referrer\r\n\
         Connection: close\r\n\r\n{html}",
        html.len()
    );
    let _ = stream.write_all(response.as_bytes());
    let _ = stream.flush();
}

fn read_bounded_request(stream: &mut TcpStream) -> Option<String> {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
    let mut buf = Vec::with_capacity(1024);
    let mut chunk = [0u8; 1024];
    while buf.len() < MAX_CALLBACK_REQUEST_BYTES {
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                let take = n.min(MAX_CALLBACK_REQUEST_BYTES - buf.len());
                buf.extend_from_slice(&chunk[..take]);
                if buf.windows(4).any(|w| w == b"\r\n\r\n")
                    || buf.windows(2).any(|w| w == b"\n\n")
                {
                    break;
                }
            }
            Err(_) => break,
        }
    }
    String::from_utf8(buf).ok()
}

/// Waits for a single valid OAuth callback on `listener`, ignoring stray requests (e.g. favicon).
fn wait_for_callback(
    listener: TcpListener,
    expected_state: &str,
    timeout: Duration,
    cancelled: &AtomicBool,
) -> Result<String, String> {
    listener
        .set_nonblocking(true)
        .map_err(|_| "Impossible de préparer le serveur local de connexion Spotify.".to_string())?;
    let deadline = Instant::now() + timeout;

    loop {
        if cancelled.load(Ordering::SeqCst) {
            return Err("Connexion Spotify annulée.".to_string());
        }
        if Instant::now() >= deadline {
            return Err("Délai de connexion Spotify dépassé (3 minutes).".to_string());
        }
        match listener.accept() {
            Ok((mut stream, _)) => {
                let _ = stream.set_nonblocking(false);
                let Some(req) = read_bounded_request(&mut stream) else {
                    write_http_response(
                        &mut stream,
                        "400 Bad Request",
                        &callback_html("Requête invalide", "Vous pouvez fermer cet onglet."),
                    );
                    continue;
                };
                match parse_callback_request(&req, expected_state) {
                    CallbackOutcome::Ignore => {
                        write_http_response(
                            &mut stream,
                            "404 Not Found",
                            &callback_html("Page introuvable", "Retournez sur Vesper."),
                        );
                    }
                    CallbackOutcome::Code(code) => {
                        write_http_response(
                            &mut stream,
                            "200 OK",
                            &callback_html(
                                "Spotify connecté",
                                "Vous pouvez fermer cet onglet et revenir sur Vesper.",
                            ),
                        );
                        return Ok(code);
                    }
                    CallbackOutcome::Denied => {
                        write_http_response(
                            &mut stream,
                            "200 OK",
                            &callback_html(
                                "Connexion annulée",
                                "L’autorisation a été refusée. Vous pouvez fermer cet onglet.",
                            ),
                        );
                        return Err("Connexion Spotify refusée ou annulée.".to_string());
                    }
                    CallbackOutcome::InvalidState => {
                        write_http_response(
                            &mut stream,
                            "400 Bad Request",
                            &callback_html(
                                "Réponse invalide",
                                "La vérification de sécurité a échoué. Fermez cet onglet et réessayez depuis Vesper.",
                            ),
                        );
                        return Err(
                            "Réponse de connexion Spotify invalide (état de sécurité incorrect)."
                                .to_string(),
                        );
                    }
                    CallbackOutcome::BadRequest => {
                        write_http_response(
                            &mut stream,
                            "400 Bad Request",
                            &callback_html(
                                "Réponse incomplète",
                                "Fermez cet onglet et réessayez depuis Vesper.",
                            ),
                        );
                        return Err("Réponse de connexion Spotify incomplète.".to_string());
                    }
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(50));
            }
            Err(_) => {
                return Err("Erreur du serveur local de connexion Spotify.".to_string());
            }
        }
    }
}

/* ---------- HTTP Client & Error Classification ---------- */

fn http_agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global(Some(HTTP_TIMEOUT))
        .build()
        .new_agent()
}

fn parse_retry_after(header_value: Option<&str>) -> Option<u64> {
    let raw = header_value?.trim();
    let secs = raw.parse::<u64>().ok()?;
    Some(secs.clamp(1, MAX_RETRY_AFTER_REPORT_SECS))
}

fn format_rate_limit_error(retry_after_secs: Option<u64>, quota_exceeded: bool) -> String {
    if quota_exceeded {
        return "Trop de demandes envoyées à Spotify : quota atteint, réessayez plus tard."
            .to_string();
    }
    match retry_after_secs {
        Some(s) if s <= 60 => {
            format!("Trop de demandes envoyées à Spotify : réessayez dans {s} s.")
        }
        _ => "Trop de demandes envoyées à Spotify : réessayez plus tard.".to_string(),
    }
}

/// Maps HTTP status + response body + `Retry-After` to distinct, simple French errors.
fn classify_api_error(status: u16, body: &str, retry_after: Option<&str>) -> ApiError {
    let parsed: Option<Value> = serde_json::from_str(body).ok();
    let reason = parsed
        .as_ref()
        .and_then(|v| v["error"]["reason"].as_str())
        .unwrap_or_default();
    let msg = parsed
        .as_ref()
        .and_then(|v| v["error"]["message"].as_str())
        .unwrap_or(body);
    let msg_lower = msg.to_ascii_lowercase();

    match status {
        401 => ApiError::Unauthorized,
        403 => {
            if reason.eq_ignore_ascii_case("PREMIUM_REQUIRED") || msg_lower.contains("premium") {
                ApiError::Message(
                    "Un abonnement Spotify Premium est nécessaire pour piloter la lecture."
                        .to_string(),
                )
            } else if msg_lower.contains("insufficient client scope") {
                ApiError::Message(
                    "Autorisation Spotify insuffisante : déconnectez puis reconnectez votre compte."
                        .to_string(),
                )
            } else {
                ApiError::Message(
                    "Accès refusé par Spotify : vérifiez que votre compte est ajouté dans « User Management » sur developer.spotify.com."
                        .to_string(),
                )
            }
        }
        404 => {
            if reason.eq_ignore_ascii_case("NO_ACTIVE_DEVICE")
                || msg_lower.contains("device")
                || msg_lower.contains("active")
            {
                ApiError::NotFound(
                    "Spotify est fermé ou n’apparaît pas encore sur ce PC. Ouvrez Spotify puis réessayez."
                        .to_string(),
                )
            } else {
                ApiError::NotFound("Contenu introuvable sur Spotify.".to_string())
            }
        }
        429 => {
            let quota_exceeded = reason.eq_ignore_ascii_case("QUOTA_EXCEEDED");
            ApiError::RateLimited {
                retry_after_secs: parse_retry_after(retry_after),
                quota_exceeded,
            }
        }
        500..=599 => ApiError::Message(
            "Le service Spotify rencontre une erreur temporaire : réessayez dans un instant."
                .to_string(),
        ),
        _ => ApiError::Message(format!("Erreur Spotify (HTTP {status}).")),
    }
}

fn classify_transport_error(_err: &ureq::Error) -> ApiError {
    ApiError::Message(
        "Impossible de joindre Spotify : vérifiez votre connexion Internet.".to_string(),
    )
}

struct TokenResponse {
    access_token: String,
    refresh_token: Option<String>,
    expires_in: u64,
}

fn parse_token_response(status: u16, body: &str) -> Result<TokenResponse, String> {
    let json: Value = serde_json::from_str(body).unwrap_or(Value::Null);
    if status == 200 {
        let access_token = json["access_token"]
            .as_str()
            .filter(|s| !s.is_empty())
            .ok_or_else(|| "Réponse d’authentification Spotify incomplète.".to_string())?
            .to_string();
        let refresh_token = json["refresh_token"]
            .as_str()
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let expires_in = json["expires_in"].as_u64().unwrap_or(3600);
        return Ok(TokenResponse {
            access_token,
            refresh_token,
            expires_in,
        });
    }

    let err_code = json["error"].as_str().unwrap_or_default();
    if err_code == "invalid_grant" {
        Err("La session Spotify a expiré : reconnectez votre compte.".to_string())
    } else if err_code == "invalid_client" {
        Err("Identifiant client Spotify invalide : vérifiez-le dans developer.spotify.com.".to_string())
    } else if status == 429 {
        Err("Trop de demandes envoyées à Spotify : réessayez plus tard.".to_string())
    } else {
        Err(format!("Échec de l’authentification Spotify (HTTP {status})."))
    }
}

fn post_token_form(endpoints: &ApiEndpoints, form: &[(&str, &str)]) -> Result<TokenResponse, String> {
    let body = form
        .iter()
        .map(|(k, v)| format!("{}={}", url_encode_form(k), url_encode_form(v)))
        .collect::<Vec<_>>()
        .join("&");
    let url = format!("{}/api/token", endpoints.accounts_base);
    let agent = http_agent();
    let mut resp = agent
        .post(&url)
        .header("Content-Type", "application/x-www-form-urlencoded")
        .send(body.as_str())
        .map_err(|e| classify_transport_error(&e).into_user_message())?;
    let status = resp.status().as_u16();
    let text = resp
        .body_mut()
        .with_config()
        .limit(MAX_RESPONSE_BYTES)
        .read_to_string()
        .unwrap_or_default();
    parse_token_response(status, &text)
}

fn refresh_access_token_at(
    path: &Path,
    endpoints: &ApiEndpoints,
) -> Result<String, String> {
    let (client_id, refresh_token) = {
        let _lock = STORAGE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let stored = load_stored_from(path);
        if stored.client_id.is_empty() {
            return Err("Aucun compte Spotify connecté.".to_string());
        }
        let Some(enc) = stored.refresh_token_dpapi.as_deref() else {
            return Err("Aucun compte Spotify connecté.".to_string());
        };
        let rt = decrypt_refresh_token(enc)?;
        (stored.client_id, rt)
    };

    let result = post_token_form(
        endpoints,
        &[
            ("grant_type", "refresh_token"),
            ("refresh_token", &refresh_token),
            ("client_id", &client_id),
        ],
    );

    match result {
        Ok(tok) => {
            store_memory_token(&client_id, tok.access_token.clone(), tok.expires_in);
            // Persist rotated refresh token whenever Spotify issues a new one.
            if let Some(new_rt) = tok.refresh_token {
                let enc = encrypt_refresh_token(&new_rt)?;
                let _lock = STORAGE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
                let mut stored = load_stored_from(path);
                if stored.client_id == client_id {
                    stored.refresh_token_dpapi = Some(enc);
                    save_stored_to(path, &stored)?;
                }
            }
            Ok(tok.access_token)
        }
        Err(msg) => {
            if msg.contains("expiré") {
                clear_memory_token_for(&client_id);
                let _lock = STORAGE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
                let mut stored = load_stored_from(path);
                if stored.client_id == client_id {
                    stored.refresh_token_dpapi = None;
                    stored.display_name = None;
                    let _ = save_stored_to(path, &stored);
                }
            }
            Err(msg)
        }
    }
}

fn ensure_access_token_at(path: &Path, endpoints: &ApiEndpoints) -> Result<String, String> {
    let client_id = {
        let _lock = STORAGE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let stored = load_stored_from(path);
        if stored.client_id.is_empty() || stored.refresh_token_dpapi.is_none() {
            return Err("Aucun compte Spotify connecté.".to_string());
        }
        stored.client_id
    };
    if let Some(token) = get_valid_memory_token(&client_id) {
        return Ok(token);
    }
    refresh_access_token_at(path, endpoints)
}

fn call_api_once(
    agent: &ureq::Agent,
    method: &str,
    url: &str,
    token: &str,
    json_body: Option<&str>,
) -> Result<(u16, String), ApiError> {
    let resp_res = match method {
        "GET" => agent
            .get(url)
            .header("Authorization", &format!("Bearer {token}"))
            .call(),
        "PUT" => agent
            .put(url)
            .header("Authorization", &format!("Bearer {token}"))
            .header("Content-Type", "application/json")
            .send(json_body.unwrap_or("{}")),
        _ => return Err(ApiError::Message("Méthode HTTP interne invalide.".to_string())),
    };
    let mut resp = resp_res.map_err(|e| classify_transport_error(&e))?;
    let status = resp.status().as_u16();
    let retry_after = resp
        .headers()
        .get("retry-after")
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);
    let body = resp
        .body_mut()
        .with_config()
        .limit(MAX_RESPONSE_BYTES)
        .read_to_string()
        .unwrap_or_default();
    if (200..300).contains(&status) {
        Ok((status, body))
    } else {
        Err(classify_api_error(status, &body, retry_after.as_deref()))
    }
}

/// Calls a Spotify Web API endpoint with automatic 401 token refresh and bounded 429 Retry-After.
fn api_request_at(
    path: &Path,
    endpoints: &ApiEndpoints,
    method: &str,
    url: &str,
    json_body: Option<&str>,
) -> Result<(u16, String), ApiError> {
    let agent = http_agent();
    let mut token = ensure_access_token_at(path, endpoints).map_err(ApiError::Message)?;
    let mut refreshed = false;
    let mut retried_rate_limit = false;

    loop {
        match call_api_once(&agent, method, url, &token, json_body) {
            Ok(res) => return Ok(res),
            Err(ApiError::Unauthorized) if !refreshed => {
                refreshed = true;
                token = refresh_access_token_at(path, endpoints).map_err(ApiError::Message)?;
            }
            Err(ApiError::RateLimited {
                retry_after_secs,
                quota_exceeded,
            }) if !retried_rate_limit && !quota_exceeded => {
                if let Some(secs) = retry_after_secs {
                    if secs <= MAX_RETRY_AFTER_SLEEP_SECS {
                        retried_rate_limit = true;
                        thread::sleep(Duration::from_secs(secs));
                        continue;
                    }
                }
                return Err(ApiError::RateLimited {
                    retry_after_secs,
                    quota_exceeded,
                });
            }
            Err(err) => return Err(err),
        }
    }
}

/* ---------- Response Parsing ---------- */

fn parse_profile_name(body: &str) -> Option<String> {
    let json: Value = serde_json::from_str(body).ok()?;
    json["display_name"]
        .as_str()
        .or_else(|| json["id"].as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

/// Parses a `GET /v1/me/playlists` page, handling both the Feb 2026 `items.total` field
/// and the legacy `tracks.total` field.
fn parse_playlists_page(body: &str) -> Result<(Vec<Playlist>, Option<String>), String> {
    let json: Value = serde_json::from_str(body)
        .map_err(|_| "Réponse Spotify illisible (playlists).".to_string())?;
    let mut out = Vec::new();
    if let Some(items) = json["items"].as_array() {
        for item in items {
            if item.is_null() {
                continue;
            }
            let Some(uri) = item["uri"].as_str().map(str::trim) else {
                continue;
            };
            if parse_play_target(uri).is_err() {
                continue;
            }
            let name = item["name"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("Playlist sans nom")
                .to_string();
            let owner = item["owner"]["display_name"]
                .as_str()
                .or_else(|| item["owner"]["id"].as_str())
                .map(str::trim)
                .unwrap_or_default()
                .to_string();
            let image = pick_best_image(item.get("images"));
            // Spotify's February 2026 update renamed `tracks` to `items` on playlist objects.
            let tracks = item["items"]["total"]
                .as_u64()
                .or_else(|| item["tracks"]["total"].as_u64())
                .unwrap_or(0)
                .min(u32::MAX as u64) as u32;

            out.push(Playlist {
                uri: uri.to_string(),
                name,
                owner,
                image,
                tracks,
            });
        }
    }
    let next = json["next"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    Ok((out, next))
}

fn parse_liked_songs_summary(body: &str, owner: &str) -> Option<Playlist> {
    let json: Value = serde_json::from_str(body).ok()?;
    let total = json["total"].as_u64()?.min(u32::MAX as u64) as u32;
    if total == 0 {
        return None;
    }
    let image = json["items"]
        .as_array()
        .and_then(|arr| arr.first())
        .and_then(|first| pick_best_image(first["track"]["album"].get("images")));
    Some(Playlist {
        uri: LIKED_SONGS_URI.to_string(),
        name: "Titres aimés".to_string(),
        owner: owner.to_string(),
        image,
        tracks: total,
    })
}

fn parse_saved_track_uris(body: &str) -> Result<Vec<String>, String> {
    let json: Value = serde_json::from_str(body)
        .map_err(|_| "Réponse Spotify illisible (titres aimés).".to_string())?;
    let mut uris = Vec::new();
    if let Some(items) = json["items"].as_array() {
        for item in items {
            if let Some(uri) = item["track"]["uri"].as_str().map(str::trim) {
                if matches!(parse_play_target(uri), Ok(PlayTarget::Track(_))) {
                    uris.push(uri.to_string());
                }
            }
        }
    }
    Ok(uris)
}

fn parse_devices(body: &str) -> Result<Vec<ConnectDevice>, String> {
    let json: Value = serde_json::from_str(body)
        .map_err(|_| "Réponse Spotify illisible (appareils).".to_string())?;
    let mut devices = Vec::new();
    if let Some(list) = json["devices"].as_array() {
        for dev in list {
            let Some(id) = dev["id"].as_str().map(str::trim).filter(|s| !s.is_empty()) else {
                continue;
            };
            devices.push(ConnectDevice {
                id: id.to_string(),
                name: dev["name"].as_str().unwrap_or_default().trim().to_string(),
                kind: dev["type"].as_str().unwrap_or_default().trim().to_string(),
                is_active: dev["is_active"].as_bool().unwrap_or(false),
                is_restricted: dev["is_restricted"].as_bool().unwrap_or(false),
            });
        }
    }
    Ok(devices)
}

fn matches_host_name(device_name: &str, computer_name: &str) -> bool {
    let d = device_name.trim().to_ascii_lowercase();
    let c = computer_name.trim().to_ascii_lowercase();
    if d.is_empty() || c.is_empty() {
        return false;
    }
    d == c || (c.len() == 15 && d.starts_with(&c)) || (d.len() == 15 && c.starts_with(&d))
}

/// Selects the Spotify Connect device belonging to THIS PC only (never phones, speakers, or TVs).
fn pick_local_device(devices: &[ConnectDevice], computer_name: Option<&str>) -> Option<String> {
    let usable: Vec<&ConnectDevice> = devices
        .iter()
        .filter(|d| !d.id.is_empty() && !d.is_restricted)
        .collect();

    if let Some(host) = computer_name.filter(|s| !s.trim().is_empty()) {
        // 1. Computer device whose name matches this PC's hostname.
        let matching_computers: Vec<&ConnectDevice> = usable
            .iter()
            .copied()
            .filter(|d| {
                d.kind.eq_ignore_ascii_case("computer") && matches_host_name(&d.name, host)
            })
            .collect();
        if let Some(best) = matching_computers
            .iter()
            .find(|d| d.is_active)
            .or_else(|| matching_computers.first())
        {
            return Some(best.id.clone());
        }
        // 2. Any usable device with this exact PC name.
        if let Some(best) = usable
            .iter()
            .find(|d| matches_host_name(&d.name, host))
        {
            return Some(best.id.clone());
        }
    }

    // 3. Fallback: if there is a single desktop computer device (not a browser Web Player), use it.
    let desktop_computers: Vec<&ConnectDevice> = usable
        .iter()
        .copied()
        .filter(|d| {
            d.kind.eq_ignore_ascii_case("computer")
                && !d.name.to_ascii_lowercase().starts_with("web player")
        })
        .collect();
    if desktop_computers.len() == 1 {
        return Some(desktop_computers[0].id.clone());
    }
    None
}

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
        .ok_or_else(|| "Spotify n’a pas renvoyé de jeton de renouvellement.".to_string())?;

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
                return Err("Aucun titre aimé à lancer.".to_string());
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
                "Spotify est fermé ou n’apparaît pas encore sur ce PC. Ouvrez Spotify puis réessayez."
                    .to_string(),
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
        return Err("Renseignez d’abord votre identifiant client Spotify.".to_string());
    }

    let verifier = generate_random_base64url(64)?;
    let challenge = pkce_code_challenge(&verifier);
    let state = generate_random_base64url(32)?;

    let addr = SocketAddr::from(([127, 0, 0, 1], REDIRECT_PORT));
    let listener = TcpListener::bind(addr).map_err(|_| {
        format!(
            "Le port local {REDIRECT_PORT} est déjà occupé : fermez l’autre programme puis réessayez."
        )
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
    use windows::Win32::Foundation::{LocalFree, HLOCAL};
    use windows::Win32::Security::Cryptography::{
        BCryptGenRandom, CryptProtectData, CryptUnprotectData, BCRYPT_USE_SYSTEM_PREFERRED_RNG,
        CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    const DPAPI_ENTROPY: &[u8] = b"vesper.spotify.refresh.v1";

    pub fn fill_random(buf: &mut [u8]) -> Result<(), String> {
        let status = unsafe { BCryptGenRandom(None, buf, BCRYPT_USE_SYSTEM_PREFERRED_RNG) };
        if status.is_ok() {
            Ok(())
        } else {
            Err("Impossible de générer des données aléatoires sécurisées.".to_string())
        }
    }

    pub fn dpapi_encrypt(plain: &[u8]) -> Result<Vec<u8>, String> {
        let in_blob = CRYPT_INTEGER_BLOB {
            cbData: plain.len() as u32,
            pbData: plain.as_ptr() as *mut u8,
        };
        let entropy = CRYPT_INTEGER_BLOB {
            cbData: DPAPI_ENTROPY.len() as u32,
            pbData: DPAPI_ENTROPY.as_ptr() as *mut u8,
        };
        let mut out_blob = CRYPT_INTEGER_BLOB::default();
        let ok = unsafe {
            CryptProtectData(
                &in_blob,
                None,
                Some(&entropy),
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out_blob,
            )
        };
        if ok.is_err() || out_blob.pbData.is_null() {
            return Err("Impossible de chiffrer la session Spotify (DPAPI).".to_string());
        }
        let result = unsafe {
            let slice = std::slice::from_raw_parts(out_blob.pbData, out_blob.cbData as usize);
            let vec = slice.to_vec();
            let _ = LocalFree(Some(HLOCAL(out_blob.pbData as *mut _)));
            vec
        };
        Ok(result)
    }

    pub fn dpapi_decrypt(cipher: &[u8]) -> Result<Vec<u8>, String> {
        let in_blob = CRYPT_INTEGER_BLOB {
            cbData: cipher.len() as u32,
            pbData: cipher.as_ptr() as *mut u8,
        };
        let entropy = CRYPT_INTEGER_BLOB {
            cbData: DPAPI_ENTROPY.len() as u32,
            pbData: DPAPI_ENTROPY.as_ptr() as *mut u8,
        };
        let mut out_blob = CRYPT_INTEGER_BLOB::default();
        let ok = unsafe {
            CryptUnprotectData(
                &in_blob,
                None,
                Some(&entropy),
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out_blob,
            )
        };
        if ok.is_err() || out_blob.pbData.is_null() {
            return Err("Session Spotify illisible : reconnectez votre compte.".to_string());
        }
        let result = unsafe {
            let slice = std::slice::from_raw_parts_mut(out_blob.pbData, out_blob.cbData as usize);
            let vec = slice.to_vec();
            // Wipe decrypted token bytes before releasing the Windows heap buffer.
            slice.fill(0);
            let _ = LocalFree(Some(HLOCAL(out_blob.pbData as *mut _)));
            vec
        };
        Ok(result)
    }
}

#[cfg(not(windows))]
mod crypto {
    pub fn fill_random(_buf: &mut [u8]) -> Result<(), String> {
        Err("Chiffrement Windows indisponible sur cette plateforme.".to_string())
    }
    pub fn dpapi_encrypt(_plain: &[u8]) -> Result<Vec<u8>, String> {
        Err("DPAPI disponible uniquement sous Windows.".to_string())
    }
    pub fn dpapi_decrypt(_cipher: &[u8]) -> Result<Vec<u8>, String> {
        Err("DPAPI disponible uniquement sous Windows.".to_string())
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
            return Err("Adresse de connexion Spotify invalide.".to_string());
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
            Err("Impossible d’ouvrir le navigateur pour connecter Spotify.".to_string())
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
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;
    use std::sync::Arc;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_spotify_file(label: &str) -> PathBuf {
        static COUNTER: AtomicUsize = AtomicUsize::new(0);
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir()
            .join(format!("vesper_spotify_test_{}_{}_{}_{}", label, std::process::id(), ts, n))
            .join("spotify.json")
    }

    #[test]
    fn pkce_matches_rfc7636_appendix_b_vector() {
        // Exact test vector from RFC 7636 Appendix B.
        let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
        let expected = "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM";
        assert_eq!(pkce_code_challenge(verifier), expected);
    }

    #[test]
    fn redirect_uri_uses_explicit_loopback_ip_and_fixed_port() {
        assert!(REDIRECT_URI.starts_with("http://127.0.0.1:"));
        assert!(REDIRECT_URI.ends_with("/callback"));
        assert!(!REDIRECT_URI.contains("localhost"));
        assert_eq!(REDIRECT_URI, format!("http://127.0.0.1:{REDIRECT_PORT}/callback"));
    }

    #[test]
    fn validates_client_id_strictly() {
        let valid = "0123456789abcdefABCDEF0123456789";
        assert_eq!(
            validate_client_id(valid).unwrap().as_deref(),
            Some("0123456789abcdefabcdef0123456789")
        );
        assert_eq!(validate_client_id("   ").unwrap(), None);
        assert!(validate_client_id("too_short").is_err());
        assert!(validate_client_id("0123456789abcdef0123456789abcdeg").is_err());
        assert!(validate_client_id("0123456789abcdef0123456789abcdef0").is_err());
    }

    #[test]
    fn validates_spotify_uris_strictly() {
        assert_eq!(
            parse_play_target("spotify:playlist:37i9dQZF1DXcBWIGoYBM5M"),
            Ok(PlayTarget::Context("spotify:playlist:37i9dQZF1DXcBWIGoYBM5M"))
        );
        assert_eq!(
            parse_play_target("spotify:album:2noRn2Aes5aoNVsU6iWThc"),
            Ok(PlayTarget::Context("spotify:album:2noRn2Aes5aoNVsU6iWThc"))
        );
        assert_eq!(
            parse_play_target("spotify:track:4iV5W9uYEdYUVa79Axb7Rh"),
            Ok(PlayTarget::Track("spotify:track:4iV5W9uYEdYUVa79Axb7Rh"))
        );
        assert_eq!(
            parse_play_target(LIKED_SONGS_URI),
            Ok(PlayTarget::LikedSongs)
        );

        assert!(parse_play_target("").is_err());
        assert!(parse_play_target("https://open.spotify.com/playlist/123").is_err());
        assert!(parse_play_target("spotify:user:alice:collection").is_err());
        assert!(parse_play_target("spotify:playlist:abc?evil=1").is_err());
        assert!(parse_play_target("spotify:playlist:abc:extra").is_err());
        assert!(parse_play_target("spotify:playlist:").is_err());
        assert!(parse_play_target("spotify:episode:4iV5W9uYEdYUVa79Axb7Rh").is_err());
    }

    #[test]
    fn parses_callback_requests_and_rejects_bad_state() {
        assert_eq!(
            parse_callback_request(
                "GET /callback?code=AUTH_CODE_123&state=EXPECTED HTTP/1.1\r\nHost: 127.0.0.1\r\n",
                "EXPECTED"
            ),
            CallbackOutcome::Code("AUTH_CODE_123".to_string())
        );
        assert_eq!(
            parse_callback_request(
                "GET /callback?code=AUTH_CODE_123&state=WRONG HTTP/1.1\r\n",
                "EXPECTED"
            ),
            CallbackOutcome::InvalidState
        );
        assert_eq!(
            parse_callback_request("GET /callback?code=AUTH_CODE_123 HTTP/1.1\r\n", "EXPECTED"),
            CallbackOutcome::InvalidState
        );
        assert_eq!(
            parse_callback_request(
                "GET /callback?error=access_denied&state=EXPECTED HTTP/1.1\r\n",
                "EXPECTED"
            ),
            CallbackOutcome::Denied
        );
        assert_eq!(
            parse_callback_request("GET /favicon.ico HTTP/1.1\r\n", "EXPECTED"),
            CallbackOutcome::Ignore
        );
        assert_eq!(
            parse_callback_request("POST /callback?code=x&state=EXPECTED HTTP/1.1\r\n", "EXPECTED"),
            CallbackOutcome::Ignore
        );
    }

    #[test]
    fn sanitizes_only_https_spotify_cdn_images() {
        assert_eq!(
            sanitize_image_url("https://i.scdn.co/image/ab67616d00001e02ff9ca10b").as_deref(),
            Some("https://i.scdn.co/image/ab67616d00001e02ff9ca10b")
        );
        assert_eq!(
            sanitize_image_url("https://mosaic.scdn.co/640/abc").as_deref(),
            Some("https://mosaic.scdn.co/640/abc")
        );
        assert_eq!(
            sanitize_image_url("https://image-cdn-ak.spotifycdn.com/image/ab67706c").as_deref(),
            Some("https://image-cdn-ak.spotifycdn.com/image/ab67706c")
        );
        assert_eq!(sanitize_image_url("http://i.scdn.co/image/insecure"), None);
        assert_eq!(sanitize_image_url("https://evil.example.com/track.png"), None);
        assert_eq!(sanitize_image_url("https://i.scdn.co@evil.com/x.jpg"), None);
        assert_eq!(sanitize_image_url("javascript:alert(1)"), None);
    }

    #[test]
    fn parses_playlists_for_both_2026_items_and_legacy_tracks_fields() {
        let payload = json!({
            "next": "https://api.spotify.com/v1/me/playlists?offset=50&limit=50",
            "items": [
                {
                    "uri": "spotify:playlist:1111111111111111111111",
                    "name": "Salon Chill",
                    "owner": { "display_name": "Alice" },
                    "images": [
                        { "url": "http://i.scdn.co/ignored-http" },
                        { "url": "https://i.scdn.co/image/ok1" }
                    ],
                    "items": { "total": 42 }
                },
                {
                    "uri": "spotify:playlist:2222222222222222222222",
                    "name": "Legacy Format",
                    "owner": { "display_name": null, "id": "bob" },
                    "images": [
                        { "url": "https://image-cdn-fa.spotifycdn.com/image/ok2" }
                    ],
                    "tracks": { "total": 15 }
                },
                null,
                {
                    "uri": "spotify:invalid:bad",
                    "name": "Ignored"
                }
            ]
        })
        .to_string();

        let (list, next) = parse_playlists_page(&payload).unwrap();
        assert_eq!(
            next.as_deref(),
            Some("https://api.spotify.com/v1/me/playlists?offset=50&limit=50")
        );
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].name, "Salon Chill");
        assert_eq!(list[0].owner, "Alice");
        assert_eq!(list[0].tracks, 42);
        assert_eq!(list[0].image.as_deref(), Some("https://i.scdn.co/image/ok1"));
        assert_eq!(list[1].owner, "bob");
        assert_eq!(list[1].tracks, 15);
        assert_eq!(
            list[1].image.as_deref(),
            Some("https://image-cdn-fa.spotifycdn.com/image/ok2")
        );
    }

    #[test]
    fn distinguishes_french_api_errors_and_bounds_retry_after() {
        let premium = classify_api_error(
            403,
            r#"{"error":{"status":403,"message":"Player command failed: Premium required","reason":"PREMIUM_REQUIRED"}}"#,
            None,
        );
        assert!(premium.into_user_message().contains("Premium"));

        let allowlist = classify_api_error(
            403,
            "Check settings on https://developer.spotify.com/dashboard, the user may not be registered.",
            None,
        );
        assert!(allowlist.into_user_message().contains("User Management"));

        let closed = classify_api_error(
            404,
            r#"{"error":{"status":404,"message":"Player command failed: No active device found","reason":"NO_ACTIVE_DEVICE"}}"#,
            None,
        );
        assert!(closed.into_user_message().contains("Spotify est fermé"));

        let rate = classify_api_error(429, "", Some("12"));
        assert_eq!(
            rate,
            ApiError::RateLimited {
                retry_after_secs: Some(12),
                quota_exceeded: false
            }
        );
        assert!(rate.into_user_message().contains("12 s"));

        let quota = classify_api_error(
            429,
            r#"{"error":{"status":429,"message":"Too many requests","reason":"QUOTA_EXCEEDED"}}"#,
            Some("999999"),
        );
        assert_eq!(
            quota,
            ApiError::RateLimited {
                retry_after_secs: Some(MAX_RETRY_AFTER_REPORT_SECS),
                quota_exceeded: true
            }
        );
        assert!(quota.into_user_message().contains("quota"));
    }

    #[test]
    fn picks_this_pc_device_and_never_phones_or_speakers() {
        let devices = vec![
            ConnectDevice {
                id: "phone".into(),
                name: "iPhone".into(),
                kind: "Smartphone".into(),
                is_active: true,
                is_restricted: false,
            },
            ConnectDevice {
                id: "other-pc".into(),
                name: "WORK-LAPTOP".into(),
                kind: "Computer".into(),
                is_active: false,
                is_restricted: false,
            },
            ConnectDevice {
                id: "this-pc".into(),
                name: "SALON-PC".into(),
                kind: "Computer".into(),
                is_active: false,
                is_restricted: false,
            },
        ];
        assert_eq!(
            pick_local_device(&devices, Some("salon-pc")).as_deref(),
            Some("this-pc")
        );
        // Never falls back to Smartphone when PC is absent.
        assert_eq!(pick_local_device(&devices[0..1], Some("salon-pc")), None);
        // Restricted PC is skipped.
        let restricted = vec![ConnectDevice {
            id: "this-pc".into(),
            name: "SALON-PC".into(),
            kind: "Computer".into(),
            is_active: true,
            is_restricted: true,
        }];
        assert_eq!(pick_local_device(&restricted, Some("SALON-PC")), None);
    }

    #[cfg(windows)]
    #[test]
    fn dpapi_round_trip_and_temp_storage_never_saves_plaintext() {
        let path = temp_spotify_file("dpapi");
        let secret = "rt_super_secret_refresh_token_value";
        let encrypted = encrypt_refresh_token(secret).expect("dpapi encrypt");
        assert!(!encrypted.contains(secret));
        let decrypted = decrypt_refresh_token(&encrypted).expect("dpapi decrypt");
        assert_eq!(decrypted, secret);

        // Tampered ciphertext must fail cleanly.
        let mut tampered = base64::engine::general_purpose::STANDARD
            .decode(&encrypted)
            .unwrap();
        tampered[0] ^= 0xFF;
        let tampered_b64 = base64::engine::general_purpose::STANDARD.encode(tampered);
        assert!(decrypt_refresh_token(&tampered_b64).is_err());

        // Account CRUD in temp file only.
        let cid = "0123456789abcdef0123456789abcdef";
        let acc = set_client_id_at(&path, cid).unwrap();
        assert_eq!(acc.client_id, cid);
        assert!(!acc.connected);

        let stored = StoredAccount {
            client_id: cid.to_string(),
            refresh_token_dpapi: Some(encrypted),
            display_name: Some("Tester".to_string()),
            ..Default::default()
        };
        save_stored_to(&path, &stored).unwrap();
        let disk_raw = fs::read_to_string(&path).unwrap();
        assert!(!disk_raw.contains(secret));

        let loaded = account_at(&path);
        assert!(loaded.connected);
        assert_eq!(loaded.name.as_deref(), Some("Tester"));

        let after_disconnect = disconnect_at(&path);
        assert!(!after_disconnect.connected);
        assert_eq!(after_disconnect.client_id, cid);

        let after_forget = set_client_id_at(&path, "").unwrap();
        assert_eq!(after_forget, Account::default());
        assert!(!path.exists());

        if let Some(dir) = path.parent() {
            let _ = fs::remove_dir_all(dir);
        }
    }

    #[test]
    fn callback_server_ignores_favicon_and_accepts_valid_callback() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let cancelled = Arc::new(AtomicBool::new(false));
        let cancelled_bg = Arc::clone(&cancelled);

        let handle = thread::spawn(move || {
            wait_for_callback(listener, "STATE_OK", Duration::from_secs(5), &cancelled_bg)
        });

        // 1. Stray favicon request should receive 404 and keep server listening.
        let mut s1 = TcpStream::connect(("127.0.0.1", port)).unwrap();
        s1.write_all(b"GET /favicon.ico HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n")
            .unwrap();
        let mut r1 = String::new();
        s1.read_to_string(&mut r1).unwrap();
        assert!(r1.starts_with("HTTP/1.1 404"));

        // 2. Real callback with matching state succeeds without leaking code in HTML.
        let mut s2 = TcpStream::connect(("127.0.0.1", port)).unwrap();
        s2.write_all(
            b"GET /callback?code=SECRET_CODE_99&state=STATE_OK HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n",
        )
        .unwrap();
        let mut r2 = String::new();
        s2.read_to_string(&mut r2).unwrap();
        assert!(r2.starts_with("HTTP/1.1 200"));
        assert!(!r2.contains("SECRET_CODE_99"));
        assert!(!r2.contains("STATE_OK"));

        let code = handle.join().unwrap().unwrap();
        assert_eq!(code, "SECRET_CODE_99");
    }

    #[test]
    fn callback_server_can_be_cancelled() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let cancelled = Arc::new(AtomicBool::new(false));
        let cancelled_bg = Arc::clone(&cancelled);

        let handle = thread::spawn(move || {
            wait_for_callback(listener, "S", Duration::from_secs(10), &cancelled_bg)
        });
        thread::sleep(Duration::from_millis(80));
        cancelled.store(true, Ordering::SeqCst);

        let err = handle.join().unwrap().unwrap_err();
        assert!(err.contains("annulée"));
    }

    fn read_test_http_request(stream: &mut TcpStream) -> (String, String, String) {
        let _ = stream.set_nonblocking(false);
        let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
        let mut raw = Vec::new();
        let mut chunk = [0u8; 1024];
        let mut header_end = None;
        let mut content_len = 0usize;

        while let Ok(n) = stream.read(&mut chunk) {
            if n == 0 {
                break;
            }
            raw.extend_from_slice(&chunk[..n]);
            if header_end.is_none() {
                if let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
                    header_end = Some(pos + 4);
                    let headers = String::from_utf8_lossy(&raw[..pos]);
                    for line in headers.lines() {
                        if let Some((k, v)) = line.split_once(':') {
                            if k.trim().eq_ignore_ascii_case("content-length") {
                                content_len = v.trim().parse().unwrap_or(0);
                            }
                        }
                    }
                }
            }
            if let Some(end) = header_end {
                if raw.len() >= end + content_len {
                    break;
                }
            }
        }

        let end = header_end.unwrap_or(raw.len());
        let headers = String::from_utf8_lossy(&raw[..end]);
        let first_line = headers.lines().next().unwrap_or_default();
        let mut parts = first_line.split_whitespace();
        let method = parts.next().unwrap_or_default().to_string();
        let target = parts.next().unwrap_or_default().to_string();
        let body = String::from_utf8_lossy(&raw[end..raw.len().min(end + content_len)]).to_string();
        (method, target, body)
    }

    #[cfg(windows)]
    #[test]
    fn mock_server_end_to_end_refresh_rotation_playlists_and_play_wait() {
        let path = temp_spotify_file("mock_api");
        let cid = "abcdef0123456789abcdef0123456789";

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let base = format!("http://127.0.0.1:{port}");
        let endpoints = ApiEndpoints {
            accounts_base: base.clone(),
            api_base: format!("{base}/v1"),
        };

        let devices_calls = Arc::new(AtomicUsize::new(0));
        let devices_calls_srv = Arc::clone(&devices_calls);
        let saw_play_bodies = Arc::new(Mutex::new(Vec::<String>::new()));
        let saw_play_bodies_srv = Arc::clone(&saw_play_bodies);
        let playlist_401_once = Arc::new(AtomicBool::new(true));
        let playlist_401_srv = Arc::clone(&playlist_401_once);
        let rate_limit_once = Arc::new(AtomicBool::new(true));
        let rate_limit_srv = Arc::clone(&rate_limit_once);
        let stop = Arc::new(AtomicBool::new(false));
        let stop_srv = Arc::clone(&stop);
        let base_srv = base.clone();

        listener.set_nonblocking(true).unwrap();
        let srv = thread::spawn(move || {
            while !stop_srv.load(Ordering::SeqCst) {
                let Ok((mut stream, _)) = listener.accept() else {
                    thread::sleep(Duration::from_millis(10));
                    continue;
                };
                let (method, target, body) = read_test_http_request(&mut stream);

                let mut extra_headers = String::new();
                let (status, resp_body) = match (method.as_str(), target.as_str()) {
                    ("POST", "/api/token") if body.contains("authorization_code") => (
                        "200 OK",
                        json!({
                            "access_token": "tok_initial",
                            "refresh_token": "rt_v1",
                            "expires_in": 3600
                        })
                        .to_string(),
                    ),
                    ("POST", "/api/token") if body.contains("refresh_token=rt_v1") => (
                        "200 OK",
                        json!({
                            "access_token": "tok_refreshed",
                            "refresh_token": "rt_v2_rotated",
                            "expires_in": 3600
                        })
                        .to_string(),
                    ),
                    ("GET", "/v1/me") => (
                        "200 OK",
                        json!({ "id": "u1", "display_name": "Vesper User" }).to_string(),
                    ),
                    ("GET", "/v1/me/tracks?limit=1") => (
                        "200 OK",
                        json!({
                            "total": 3,
                            "items": [{
                                "track": {
                                    "uri": "spotify:track:1111111111111111111111",
                                    "album": { "images": [{ "url": "https://i.scdn.co/image/liked" }] }
                                }
                            }]
                        })
                        .to_string(),
                    ),
                    ("GET", "/v1/me/tracks?limit=50") => (
                        "200 OK",
                        json!({
                            "total": 2,
                            "items": [
                                { "track": { "uri": "spotify:track:1111111111111111111111" } },
                                { "track": { "uri": "spotify:track:2222222222222222222222" } }
                            ]
                        })
                        .to_string(),
                    ),
                    ("GET", "/v1/me/playlists?limit=50") => {
                        if playlist_401_srv.swap(false, Ordering::SeqCst) {
                            (
                                "401 Unauthorized",
                                r#"{"error":{"status":401,"message":"expired"}}"#.to_string(),
                            )
                        } else if rate_limit_srv.swap(false, Ordering::SeqCst) {
                            extra_headers.push_str("Retry-After: 1\r\n");
                            (
                                "429 Too Many Requests",
                                r#"{"error":{"status":429,"message":"slow down"}}"#.to_string(),
                            )
                        } else {
                            (
                                "200 OK",
                                json!({
                                    "next": format!("{base_srv}/v1/me/playlists?offset=1&limit=50"),
                                    "items": [{
                                        "uri": "spotify:playlist:1111111111111111111111",
                                        "name": "Page 1",
                                        "owner": { "display_name": "Alice" },
                                        "images": [{ "url": "https://i.scdn.co/image/p1" }],
                                        "items": { "total": 10 }
                                    }]
                                })
                                .to_string(),
                            )
                        }
                    }
                    ("GET", "/v1/me/playlists?offset=1&limit=50") => (
                        "200 OK",
                        json!({
                            "next": null,
                            "items": [{
                                "uri": "spotify:playlist:2222222222222222222222",
                                "name": "Page 2",
                                "owner": { "display_name": "Bob" },
                                "images": [{ "url": "https://mosaic.scdn.co/640/p2" }],
                                "items": { "total": 20 }
                            }]
                        })
                        .to_string(),
                    ),
                    ("GET", "/v1/me/player/devices") => {
                        let call = devices_calls_srv.fetch_add(1, Ordering::SeqCst);
                        if call == 0 {
                            ("200 OK", json!({ "devices": [] }).to_string())
                        } else {
                            (
                                "200 OK",
                                json!({
                                    "devices": [{
                                        "id": "pc-dev-42",
                                        "name": "TEST-PC",
                                        "type": "Computer",
                                        "is_active": false,
                                        "is_restricted": false
                                    }]
                                })
                                .to_string(),
                            )
                        }
                    }
                    ("PUT", t) if t.starts_with("/v1/me/player/play?device_id=pc-dev-42") => {
                        saw_play_bodies_srv.lock().unwrap().push(body);
                        ("204 No Content", String::new())
                    }
                    _ => (
                        "404 Not Found",
                        r#"{"error":{"status":404,"message":"not found"}}"#.to_string(),
                    ),
                };

                let raw_resp = format!(
                    "HTTP/1.1 {status}\r\n{extra_headers}Content-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{resp_body}",
                    resp_body.len()
                );
                let _ = stream.write_all(raw_resp.as_bytes());
                let _ = stream.flush();
            }
        });

        // 1. Exchange code -> verifies /me, encrypts refresh token in temp file.
        let acc = finish_connect_with_code(
            &path,
            &endpoints,
            cid,
            REDIRECT_URI,
            "code123",
            "verifier123",
        )
        .unwrap();
        assert!(acc.connected);
        assert_eq!(acc.name.as_deref(), Some("Vesper User"));

        // 2. Fetch playlists -> triggers 401 refresh + rotation, then 429 Retry-After: 1, then follows pages + Liked Songs.
        let started = Instant::now();
        let list = playlists_at(&path, &endpoints).unwrap();
        assert!(started.elapsed() >= Duration::from_millis(900));
        assert_eq!(list.len(), 3);
        assert_eq!(list[0].uri, LIKED_SONGS_URI);
        assert_eq!(list[0].tracks, 3);
        assert_eq!(list[1].name, "Page 1");
        assert_eq!(list[2].name, "Page 2");

        // Verify rotated refresh token was persisted encrypted.
        let stored = load_stored_from(&path);
        let rt_plain =
            decrypt_refresh_token(stored.refresh_token_dpapi.as_deref().unwrap()).unwrap();
        assert_eq!(rt_plain, "rt_v2_rotated");

        // 3. Play playlist -> first device poll empty, second finds TEST-PC and sends context_uri.
        play_at(
            &path,
            &endpoints,
            "spotify:playlist:1111111111111111111111",
            Some("TEST-PC"),
            Duration::from_secs(2),
            Duration::from_millis(20),
        )
        .unwrap();
        assert!(devices_calls.load(Ordering::SeqCst) >= 2);

        // 4. Play Liked Songs -> resolves saved track URIs and sends `uris` array.
        play_at(
            &path,
            &endpoints,
            LIKED_SONGS_URI,
            Some("TEST-PC"),
            Duration::from_secs(2),
            Duration::from_millis(20),
        )
        .unwrap();

        let bodies = saw_play_bodies.lock().unwrap();
        assert_eq!(bodies.len(), 2);
        assert!(bodies[0].contains("spotify:playlist:1111111111111111111111"));
        assert!(bodies[1].contains("spotify:track:1111111111111111111111"));
        assert!(bodies[1].contains("spotify:track:2222222222222222222222"));

        stop.store(true, Ordering::SeqCst);
        let _ = srv.join();
        clear_memory_token_for(cid);
        if let Some(dir) = path.parent() {
            let _ = fs::remove_dir_all(dir);
        }
    }

    #[cfg(windows)]
    #[test]
    fn mock_server_rejects_unregistered_user_on_connect() {
        let path = temp_spotify_file("mock_403");
        let cid = "fedcba9876543210fedcba9876543210";

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let base = format!("http://127.0.0.1:{port}");
        let endpoints = ApiEndpoints {
            accounts_base: base.clone(),
            api_base: format!("{base}/v1"),
        };
        let stop = Arc::new(AtomicBool::new(false));
        let stop_srv = Arc::clone(&stop);

        listener.set_nonblocking(true).unwrap();
        let srv = thread::spawn(move || {
            while !stop_srv.load(Ordering::SeqCst) {
                let Ok((mut stream, _)) = listener.accept() else {
                    thread::sleep(Duration::from_millis(10));
                    continue;
                };
                let (method, target, _) = read_test_http_request(&mut stream);
                let (status, resp_body) = match (method.as_str(), target.as_str()) {
                    ("POST", "/api/token") => (
                        "200 OK",
                        json!({
                            "access_token": "tok_unreg",
                            "refresh_token": "rt_unreg",
                            "expires_in": 3600
                        })
                        .to_string(),
                    ),
                    ("GET", "/v1/me") => (
                        "403 Forbidden",
                        "Check settings on https://developer.spotify.com/dashboard, the user may not be registered.".to_string(),
                    ),
                    _ => ("404 Not Found", String::new()),
                };
                let raw_resp = format!(
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{resp_body}",
                    resp_body.len()
                );
                let _ = stream.write_all(raw_resp.as_bytes());
                let _ = stream.flush();
            }
        });

        let err = finish_connect_with_code(&path, &endpoints, cid, REDIRECT_URI, "c", "v")
            .unwrap_err();
        assert!(err.contains("User Management"));
        assert!(!path.exists());

        stop.store(true, Ordering::SeqCst);
        let _ = srv.join();
        clear_memory_token_for(cid);
    }

    #[test]
    fn parses_iso8601_and_sorts_playlists_by_recency() {
        assert_eq!(parse_iso8601_unix("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(parse_iso8601_unix("2026-12-19T17:45:12.345Z"), Some(1_797_702_312));
        assert_eq!(parse_iso8601_unix("invalid"), None);

        let body = json!({
            "items": [
                {
                    "played_at": "2026-12-19T18:00:00.000Z",
                    "context": { "uri": "spotify:playlist:recent1" }
                },
                {
                    "played_at": "2026-12-19T17:00:00.000Z",
                    "context": { "uri": "spotify:playlist:older2" }
                },
                {
                    "played_at": "2026-12-19T16:00:00.000Z",
                    "context": { "uri": "spotify:playlist:recent1" }
                },
                {
                    "played_at": "2026-12-19T17:30:00.000Z",
                    "context": { "uri": "spotify:user:ziipa:collection" }
                }
            ]
        })
        .to_string();
        let recency = parse_recently_played_contexts(&body);
        assert_eq!(recency.get("spotify:playlist:recent1"), Some(&1_797_703_200));
        assert_eq!(recency.get("spotify:playlist:older2"), Some(&1_797_699_600));
        assert_eq!(recency.get(LIKED_SONGS_URI), Some(&1_797_701_400));

        let mut list = vec![
            Playlist { uri: LIKED_SONGS_URI.to_string(), name: "Titres aimés".into(), ..Default::default() },
            Playlist { uri: "spotify:playlist:never1".into(), name: "Jamais 1".into(), ..Default::default() },
            Playlist { uri: "spotify:playlist:older2".into(), name: "Ancienne".into(), ..Default::default() },
            Playlist { uri: "spotify:playlist:active".into(), name: "En cours".into(), ..Default::default() },
            Playlist { uri: "spotify:playlist:recent1".into(), name: "Récente".into(), ..Default::default() },
            Playlist { uri: "spotify:playlist:never2".into(), name: "Jamais 2".into(), ..Default::default() },
        ];

        sort_playlists_by_recency(&mut list, &recency, Some("spotify:playlist:active"));
        let names: Vec<&str> = list.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(
            names,
            vec!["En cours", "Récente", "Titres aimés", "Ancienne", "Jamais 1", "Jamais 2"]
        );
    }

    #[cfg(windows)]
    #[test]
    #[ignore = "reads real computer name and DPAPI self-test without touching %APPDATA%"]
    fn reads_local_computer_name_readonly() {
        println!("computer_name: {:?}", platform::computer_name());
    }
}
