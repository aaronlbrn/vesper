//! Keys and tokens kept on the disk, encrypted by Windows (DPAPI) for the current user of this PC.

use base64::Engine;

/// Marks an encrypted value among those written by earlier versions
const PREFIX: &str = "dpapi:";
const SETTINGS_KEYS: &[u8] = b"vesper.settings.keys.v1";

pub fn is_sealed(value: &str) -> bool {
    value.starts_with(PREFIX)
}

/// Encrypts a key of the settings. An empty or already encrypted value is returned as it is.
pub fn seal(value: &str) -> Result<String, String> {
    if value.is_empty() || is_sealed(value) {
        return Ok(value.to_string());
    }
    let cipher = dpapi::encrypt(value.as_bytes(), SETTINGS_KEYS)?;
    Ok(format!(
        "{PREFIX}{}",
        base64::engine::general_purpose::STANDARD.encode(cipher)
    ))
}

/// Reads a key of the settings, encrypted or not.
pub fn open(value: &str) -> Result<String, String> {
    let Some(encoded) = value.strip_prefix(PREFIX) else {
        return Ok(value.to_string());
    };
    let unreadable = || "Clé chiffrée illisible sur ce PC : saisissez-la à nouveau.".to_string();
    let cipher = base64::engine::general_purpose::STANDARD
        .decode(encoded)
        .map_err(|_| unreadable())?;
    let plain = dpapi::decrypt(&cipher, SETTINGS_KEYS).map_err(|_| unreadable())?;
    String::from_utf8(plain).map_err(|_| unreadable())
}

#[cfg(windows)]
pub mod dpapi {
    use windows::Win32::Foundation::{LocalFree, HLOCAL};
    use windows::Win32::Security::Cryptography::{
        CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    fn blob(bytes: &[u8]) -> CRYPT_INTEGER_BLOB {
        CRYPT_INTEGER_BLOB {
            cbData: bytes.len() as u32,
            pbData: bytes.as_ptr() as *mut u8,
        }
    }

    /// Copies what Windows allocated, then wipes and frees it.
    unsafe fn take(out: CRYPT_INTEGER_BLOB) -> Vec<u8> {
        let slice = std::slice::from_raw_parts_mut(out.pbData, out.cbData as usize);
        let copy = slice.to_vec();
        slice.fill(0);
        let _ = LocalFree(Some(HLOCAL(out.pbData as *mut _)));
        copy
    }

    pub fn encrypt(plain: &[u8], purpose: &[u8]) -> Result<Vec<u8>, String> {
        let (input, entropy) = (blob(plain), blob(purpose));
        let mut out = CRYPT_INTEGER_BLOB::default();
        unsafe {
            let done = CryptProtectData(
                &input,
                None,
                Some(&entropy),
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            );
            if done.is_err() || out.pbData.is_null() {
                return Err("Windows n’a pas pu chiffrer cette donnée.".to_string());
            }
            Ok(take(out))
        }
    }

    pub fn decrypt(cipher: &[u8], purpose: &[u8]) -> Result<Vec<u8>, String> {
        let (input, entropy) = (blob(cipher), blob(purpose));
        let mut out = CRYPT_INTEGER_BLOB::default();
        unsafe {
            let done = CryptUnprotectData(
                &input,
                None,
                Some(&entropy),
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            );
            if done.is_err() || out.pbData.is_null() {
                return Err("Windows n’a pas pu déchiffrer cette donnée.".to_string());
            }
            Ok(take(out))
        }
    }
}

#[cfg(not(windows))]
pub mod dpapi {
    pub fn encrypt(_plain: &[u8], _purpose: &[u8]) -> Result<Vec<u8>, String> {
        Err("DPAPI disponible uniquement sous Windows.".to_string())
    }
    pub fn decrypt(_cipher: &[u8], _purpose: &[u8]) -> Result<Vec<u8>, String> {
        Err("DPAPI disponible uniquement sous Windows.".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_is_unreadable_on_disk_and_comes_back() {
        let sealed = seal("clé-123").unwrap();
        assert!(is_sealed(&sealed) && !sealed.contains("123"));
        assert_eq!(seal(&sealed).unwrap(), sealed, "never encrypted twice");
        assert_eq!(open(&sealed).unwrap(), "clé-123");
    }

    #[test]
    fn plain_and_damaged_values_are_told_apart() {
        assert_eq!(open("old-plain-key").unwrap(), "old-plain-key");
        assert_eq!(seal("").unwrap(), "");
        assert!(open("dpapi:AAAA").is_err());
    }
}
