//! Encrypted with a password, to be opened on another PC. `secrets.rs` is for this one.

use base64::{engine::general_purpose::STANDARD, Engine};
use ring::aead::{Aad, LessSafeKey, Nonce, UnboundKey, AES_256_GCM, NONCE_LEN};
use ring::rand::{SecureRandom, SystemRandom};
use serde::{Deserialize, Serialize};
use std::num::NonZeroU32;

/// The file may be left on a shared drive: a short password would be found quickly
const MIN_PASSWORD: usize = 8;
/// What OWASP asks for with SHA-256
const ROUNDS: NonZeroU32 = NonZeroU32::new(600_000).unwrap();

/// In base64
#[derive(Clone, Serialize, Deserialize)]
pub struct Locked {
    salt: String,
    nonce: String,
    data: String,
}

fn key(password: &str, salt: &[u8]) -> Result<LessSafeKey, String> {
    let mut bytes = [0u8; 32];
    ring::pbkdf2::derive(ring::pbkdf2::PBKDF2_HMAC_SHA256, ROUNDS, salt, password.as_bytes(), &mut bytes);
    UnboundKey::new(&AES_256_GCM, &bytes).map(LessSafeKey::new).map_err(crate::lang::technical)
}

impl Locked {
    pub fn new(plain: &[u8], password: &str) -> Result<Self, String> {
        if password.chars().count() < MIN_PASSWORD {
            return Err(tr!("Il faut au moins {count} caractères.", count = MIN_PASSWORD));
        }
        let (mut salt, mut nonce) = ([0u8; 16], [0u8; NONCE_LEN]);
        let random = SystemRandom::new();
        random.fill(&mut salt).and_then(|_| random.fill(&mut nonce)).map_err(crate::lang::technical)?;
        let mut data = plain.to_vec();
        key(password, &salt)?
            .seal_in_place_append_tag(Nonce::assume_unique_for_key(nonce), Aad::empty(), &mut data)
            .map_err(crate::lang::technical)?;
        Ok(Self { salt: STANDARD.encode(salt), nonce: STANDARD.encode(nonce), data: STANDARD.encode(data) })
    }

    pub fn open(&self, password: &str) -> Result<Vec<u8>, String> {
        let wrong = || tr!("Ce n’est pas le mot de passe de ce fichier.");
        let read = |text: &str| STANDARD.decode(text).map_err(|_| wrong());
        let nonce = Nonce::try_assume_unique_for_key(&read(&self.nonce)?).map_err(|_| wrong())?;
        let mut data = read(&self.data)?;
        key(password, &read(&self.salt)?)?
            .open_in_place(nonce, Aad::empty(), &mut data)
            .map(|plain| plain.to_vec())
            .map_err(|_| wrong())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_its_password_opens_it() {
        let locked = Locked::new(b"cle", "mot de passe").unwrap();
        assert_eq!(locked.open("mot de passe").unwrap(), b"cle");
        assert!(locked.open("Mot de passe").is_err());
        assert_ne!(locked.data, Locked::new(b"cle", "mot de passe").unwrap().data);
        assert!(Locked::new(b"cle", "court").is_err());
        let damaged = Locked { data: STANDARD.encode(b"autre chose, assez longue"), ..locked };
        assert!(damaged.open("mot de passe").is_err());
    }
}
