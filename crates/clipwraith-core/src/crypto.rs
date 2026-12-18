//! Encryption of stored entries (XChaCha20-Poly1305) and keyed hashes
//! (HMAC-SHA-256). The 32-byte master key is created at first start and
//! protected by Windows DPAPI in the app (not part of this crate).

use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use hmac::{Hmac, Mac};
use sha2::Sha256;
use zeroize::{Zeroize, Zeroizing};

pub const KEY_LEN: usize = 32;
const NONCE_LEN: usize = 24;

/// Creates a new random master key.
pub fn generate_key() -> Result<Zeroizing<[u8; KEY_LEN]>, String> {
    let mut key = Zeroizing::new([0u8; KEY_LEN]);
    getrandom::fill(&mut *key).map_err(|e| e.to_string())?;
    Ok(key)
}

/// Encrypts and decrypts with sub-keys derived from the master key.
pub struct Cipher {
    aead: XChaCha20Poly1305,
    mac_key: Zeroizing<[u8; KEY_LEN]>,
}

impl Cipher {
    pub fn new(master: &[u8; KEY_LEN]) -> Self {
        let mut enc_key = derive(master, b"clipwraith/v1/encrypt");
        let aead = XChaCha20Poly1305::new_from_slice(&*enc_key).expect("32-byte key");
        enc_key.zeroize();
        Self {
            aead,
            mac_key: derive(master, b"clipwraith/v1/hmac"),
        }
    }

    /// `nonce || ciphertext+tag`. `aad` binds the ciphertext to its row so
    /// rows cannot be swapped.
    pub fn encrypt(&self, plaintext: &[u8], aad: &[u8]) -> Result<Vec<u8>, String> {
        let mut nonce = [0u8; NONCE_LEN];
        getrandom::fill(&mut nonce).map_err(|e| e.to_string())?;
        let ct = self
            .aead
            .encrypt(&XNonce::from(nonce), Payload { msg: plaintext, aad })
            .map_err(|_| "Verschlüsselung fehlgeschlagen".to_string())?;
        let mut out = Vec::with_capacity(NONCE_LEN + ct.len());
        out.extend_from_slice(&nonce);
        out.extend_from_slice(&ct);
        Ok(out)
    }

    pub fn decrypt(&self, data: &[u8], aad: &[u8]) -> Result<Zeroizing<Vec<u8>>, String> {
        if data.len() < NONCE_LEN + 16 {
            return Err("Daten zu kurz".into());
        }
        let (nonce, ct) = data.split_at(NONCE_LEN);
        self.aead
            .decrypt(
                &XNonce::try_from(nonce).map_err(|_| "Nonce ungültig".to_string())?,
                Payload { msg: ct, aad },
            )
            .map(Zeroizing::new)
            .map_err(|_| "Entschlüsselung fehlgeschlagen (falscher Schlüssel oder beschädigt)".to_string())
    }

    /// Keyed hash, e.g. for remembering "Kein Secret" texts without
    /// storing them.
    pub fn keyed_hash(&self, data: &[u8]) -> [u8; 32] {
        let mut mac = <Hmac<Sha256>>::new_from_slice(&*self.mac_key).expect("any key length");
        mac.update(data);
        mac.finalize().into_bytes().into()
    }
}

fn derive(master: &[u8; KEY_LEN], label: &[u8]) -> Zeroizing<[u8; KEY_LEN]> {
    let mut mac = <Hmac<Sha256>>::new_from_slice(master).expect("any key length");
    mac.update(label);
    Zeroizing::new(mac.finalize().into_bytes().into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_tamper() {
        let key = generate_key().unwrap();
        let c = Cipher::new(&key);
        let ct = c.encrypt(b"hello", b"row1").unwrap();
        assert_eq!(&**c.decrypt(&ct, b"row1").unwrap(), b"hello");
        assert!(c.decrypt(&ct, b"row2").is_err(), "aad is bound");
        let mut bad = ct.clone();
        *bad.last_mut().unwrap() ^= 1;
        assert!(c.decrypt(&bad, b"row1").is_err());
        assert!(c.decrypt(&[1, 2, 3], b"").is_err());
        let other = Cipher::new(&generate_key().unwrap());
        assert!(other.decrypt(&ct, b"row1").is_err());
        assert_ne!(c.encrypt(b"hello", b"row1").unwrap(), ct, "random nonce");
    }

    #[test]
    fn keyed_hash_depends_on_key() {
        let k1 = [1u8; 32];
        let k2 = [2u8; 32];
        assert_eq!(
            Cipher::new(&k1).keyed_hash(b"x"),
            Cipher::new(&k1).keyed_hash(b"x")
        );
        assert_ne!(
            Cipher::new(&k1).keyed_hash(b"x"),
            Cipher::new(&k2).keyed_hash(b"x")
        );
        assert_ne!(
            Cipher::new(&k1).keyed_hash(b"x"),
            Cipher::new(&k1).keyed_hash(b"y")
        );
    }
}
