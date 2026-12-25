//! Offline Vesper Pro license verification (Ed25519) and local DPAPI-encrypted storage.
//!
//! Format: `VESPER-PRO-<base64url(payload_json)>.<base64url(ed25519_sig)>`
//! Payload JSON: `{"edition":"pro","id":"VP-2026-0001","issued":"2026-12-25"}`
//!
//! No server is ever contacted: once activated, Vesper Pro stays unlocked offline forever.
//! Generate your production Ed25519 keypair with `npx tsx scripts/gen-pro-key.ts keygen`
//! and replace `PUBLIC_KEY` below before publishing a commercial release.

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use ring::signature::{UnparsedPublicKey, ED25519};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

use crate::{secrets, settings};

const PREFIX: &str = "VESPER-PRO-";
const MAX_KEY_LEN: usize = 1024;
pub const FREE_COLLECTIONS_LIMIT: usize = 2;

/// 32-byte Ed25519 public key used to verify Vesper Pro license keys offline.
/// Replace with your own public key from `npx tsx scripts/gen-pro-key.ts keygen`.
const PUBLIC_KEY: [u8; 32] = [
    0x3b, 0x6a, 0x27, 0xbc, 0xce, 0xb6, 0xa4, 0x2d,
    0x62, 0xa3, 0xa8, 0xd0, 0x2a, 0x6f, 0x0d, 0x73,
    0x65, 0x32, 0x15, 0x77, 0x1d, 0xe2, 0x43, 0xa6,
    0x3a, 0xc0, 0x48, 0xa1, 0x8b, 0x59, 0xda, 0x29,
];

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProStatus {
    pub active: bool,
    pub edition: Option<String>,
    pub key_hint: Option<String>,
    pub issued: Option<String>,
}

#[derive(Debug, Deserialize)]
struct LicensePayload {
    edition: String,
    #[serde(default)]
    id: String,
    #[serde(default)]
    issued: Option<String>,
}

fn license_path() -> PathBuf {
    settings::data_dir().join("pro.key")
}

/// Strips whitespace/newlines so keys pasted from email or mobile always parse cleanly.
fn normalize_key(raw: &str) -> String {
    raw.chars().filter(|c| !c.is_whitespace()).collect()
}

fn hint_for(id: &str) -> Option<String> {
    let trimmed = id.trim();
    if trimmed.is_empty() {
        return None;
    }
    let tail: String = trimmed.chars().rev().take(4).collect::<Vec<_>>().into_iter().rev().collect();
    Some(format!("••••-{tail}"))
}

/// Verifies a Vesper Pro license key offline against `public_key`.
pub fn verify_with_key(raw: &str, public_key: &[u8; 32]) -> Result<ProStatus, String> {
    let invalid = || tr!("Clé Vesper Pro invalide.");
    let clean = normalize_key(raw);
    if clean.is_empty() || clean.len() > MAX_KEY_LEN {
        return Err(invalid());
    }
    let body = clean.strip_prefix(PREFIX).ok_or_else(invalid)?;
    let (payload_b64, sig_b64) = body.split_once('.').ok_or_else(invalid)?;
    if payload_b64.is_empty() || sig_b64.is_empty() {
        return Err(invalid());
    }
    let payload_bytes = URL_SAFE_NO_PAD.decode(payload_b64).map_err(|_| invalid())?;
    let sig_bytes = URL_SAFE_NO_PAD.decode(sig_b64).map_err(|_| invalid())?;
    if sig_bytes.len() != 64 {
        return Err(invalid());
    }
    UnparsedPublicKey::new(&ED25519, public_key)
        .verify(&payload_bytes, &sig_bytes)
        .map_err(|_| invalid())?;

    let payload: LicensePayload = serde_json::from_slice(&payload_bytes).map_err(|_| invalid())?;
    if !payload.edition.eq_ignore_ascii_case("pro") {
        return Err(invalid());
    }
    Ok(ProStatus {
        active: true,
        edition: Some("pro".to_string()),
        key_hint: hint_for(&payload.id),
        issued: payload.issued.filter(|s| !s.trim().is_empty()),
    })
}

fn status_from_path(path: &Path, public_key: &[u8; 32]) -> ProStatus {
    let Ok(sealed) = fs::read_to_string(path) else {
        return ProStatus::default();
    };
    let Ok(plain) = secrets::open(sealed.trim()) else {
        return ProStatus::default();
    };
    verify_with_key(&plain, public_key).unwrap_or_default()
}

fn activate_at_path(raw: &str, path: &Path, public_key: &[u8; 32]) -> Result<ProStatus, String> {
    let clean = normalize_key(raw);
    let status = verify_with_key(&clean, public_key)?;
    let sealed = secrets::seal(&clean)?;
    settings::write_atomic(path, &sealed)
        .map_err(|e| tr!("La clé Vesper Pro n’a pas pu être enregistrée : {e}", e))?;
    Ok(status)
}

fn deactivate_at_path(path: &Path) -> Result<(), String> {
    if path.exists() {
        fs::remove_file(path)
            .map_err(|e| tr!("La clé Vesper Pro n’a pas pu être retirée : {e}", e))?;
    }
    Ok(())
}

pub fn status() -> ProStatus {
    status_from_path(&license_path(), &PUBLIC_KEY)
}

pub fn is_active() -> bool {
    status().active
}

pub fn require_pro() -> Result<(), String> {
    if is_active() {
        Ok(())
    } else {
        Err(tr!("Cette fonction demande Vesper Pro."))
    }
}

pub fn activate(raw: &str) -> Result<ProStatus, String> {
    activate_at_path(raw, &license_path(), &PUBLIC_KEY)
}

pub fn deactivate() -> Result<(), String> {
    deactivate_at_path(&license_path())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ring::rand::SystemRandom;
    use ring::signature::{Ed25519KeyPair, KeyPair};

    fn make_keypair() -> (Ed25519KeyPair, [u8; 32]) {
        let rng = SystemRandom::new();
        let pkcs8 = Ed25519KeyPair::generate_pkcs8(&rng).unwrap();
        let pair = Ed25519KeyPair::from_pkcs8(pkcs8.as_ref()).unwrap();
        let pub_bytes: [u8; 32] = pair.public_key().as_ref().try_into().unwrap();
        (pair, pub_bytes)
    }

    fn sign_key(pair: &Ed25519KeyPair, payload_json: &str) -> String {
        let sig = pair.sign(payload_json.as_bytes());
        format!(
            "{PREFIX}{}.{}",
            URL_SAFE_NO_PAD.encode(payload_json.as_bytes()),
            URL_SAFE_NO_PAD.encode(sig.as_ref())
        )
    }

    #[test]
    fn valid_key_activates_and_persists_offline() {
        let (pair, pub_key) = make_keypair();
        let key = sign_key(&pair, r#"{"edition":"pro","id":"VP-2026-4291","issued":"2026-12-25"}"#);
        let dir = std::env::temp_dir().join(format!("vesper-pro-test-{}", std::process::id()));
        let path = dir.join("pro.key");

        assert_eq!(status_from_path(&path, &pub_key).active, false);

        // Whitespace and line breaks are tolerated
        let messy = format!("  {}\n  ", key);
        let st = activate_at_path(&messy, &path, &pub_key).unwrap();
        assert!(st.active);
        assert_eq!(st.edition.as_deref(), Some("pro"));
        assert_eq!(st.key_hint.as_deref(), Some("••••-4291"));
        assert_eq!(st.issued.as_deref(), Some("2026-12-25"));

        // Reloads from sealed file on disk
        let reloaded = status_from_path(&path, &pub_key);
        assert_eq!(reloaded, st);

        // Deactivate removes the key
        deactivate_at_path(&path).unwrap();
        assert_eq!(status_from_path(&path, &pub_key).active, false);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_tampered_or_wrong_keys() {
        let (pair, pub_key) = make_keypair();
        let (_, other_pub) = make_keypair();
        let key = sign_key(&pair, r#"{"edition":"pro","id":"VP-1"}"#);

        assert!(verify_with_key(&key, &other_pub).is_err(), "wrong public key");
        assert!(verify_with_key(&format!("{key}x"), &pub_key).is_err(), "tampered sig");
        assert!(verify_with_key("VESPER-PRO-notvalid", &pub_key).is_err(), "missing dot");
        assert!(verify_with_key("", &pub_key).is_err(), "empty");

        let wrong_edition = sign_key(&pair, r#"{"edition":"free","id":"VP-1"}"#);
        assert!(verify_with_key(&wrong_edition, &pub_key).is_err(), "wrong edition");
    }
}
