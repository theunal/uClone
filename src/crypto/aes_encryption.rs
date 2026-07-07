use aes_gcm::aead::{rand_core::RngCore, Aead, KeyInit, OsRng};
use aes_gcm::{Aes256Gcm, Key, Nonce};
use anyhow::Result;
use argon2::Argon2;

pub struct CryptoEngine;

impl CryptoEngine {
    pub fn derive_key(password: &str, salt: &[u8]) -> Result<[u8; 32]> {
        let mut key = [0u8; 32];
        Argon2::default()
            .hash_password_into(password.as_bytes(), salt, &mut key)
            .map_err(|e| anyhow::anyhow!("Argon2 key derivation failed: {}", e))?;
        Ok(key)
    }

    pub fn generate_salt() -> [u8; 16] {
        let mut salt = [0u8; 16];
        OsRng.fill_bytes(&mut salt);
        salt
    }

    pub fn encrypt(password: &str, salt: &[u8], data: &[u8]) -> Result<Vec<u8>> {
        let key_bytes = Self::derive_key(password, salt)?;
        let key = Key::<Aes256Gcm>::from_slice(&key_bytes);
        let cipher = Aes256Gcm::new(key);

        let mut nonce_bytes = [0u8; 12];
        OsRng.fill_bytes(&mut nonce_bytes);
        let nonce = Nonce::from_slice(&nonce_bytes);

        let ciphertext = cipher
            .encrypt(nonce, data)
            .map_err(|e| anyhow::anyhow!("AES-256-GCM encrypt failed: {:?}", e))?;

        let mut result = Vec::with_capacity(12 + ciphertext.len());
        result.extend_from_slice(&nonce_bytes);
        result.extend_from_slice(&ciphertext);
        Ok(result)
    }

    pub fn decrypt(password: &str, salt: &[u8], encrypted: &[u8]) -> Result<Vec<u8>> {
        if encrypted.len() < 12 {
            anyhow::bail!("Encrypted data too short (missing nonce)");
        }
        let (nonce_bytes, ciphertext) = encrypted.split_at(12);
        let key_bytes = Self::derive_key(password, salt)?;
        let key = Key::<Aes256Gcm>::from_slice(&key_bytes);
        let cipher = Aes256Gcm::new(key);
        let nonce = Nonce::from_slice(nonce_bytes);

        let plaintext = cipher.decrypt(nonce, ciphertext).map_err(|_| {
            anyhow::anyhow!("AES-256-GCM decrypt failed (wrong password or corrupted data)")
        })?;
        Ok(plaintext)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_encrypt_decrypt_roundtrip() {
        let password = "test-password-123";
        let salt = CryptoEngine::generate_salt();
        let data = b"Hello, AES-256-GCM encryption!";

        let encrypted = CryptoEngine::encrypt(password, &salt, data).unwrap();
        assert_ne!(encrypted, data);
        assert!(encrypted.len() > 12);

        let decrypted = CryptoEngine::decrypt(password, &salt, &encrypted).unwrap();
        assert_eq!(decrypted, data);
    }

    #[test]
    fn test_encrypt_decrypt_large_data() {
        let password = "strong-password";
        let salt = CryptoEngine::generate_salt();
        let data = vec![0xABu8; 65536];

        let encrypted = CryptoEngine::encrypt(password, &salt, &data).unwrap();
        let decrypted = CryptoEngine::decrypt(password, &salt, &encrypted).unwrap();
        assert_eq!(decrypted, data);
    }

    #[test]
    fn test_wrong_password_fails() {
        let password = "correct-horse-battery-staple";
        let wrong_password = "wrong-password";
        let salt = CryptoEngine::generate_salt();
        let data = b"secret data";

        let encrypted = CryptoEngine::encrypt(password, &salt, data).unwrap();
        let result = CryptoEngine::decrypt(wrong_password, &salt, &encrypted);
        assert!(result.is_err());
    }

    #[test]
    fn test_wrong_salt_fails() {
        let password = "test-password";
        let salt1 = CryptoEngine::generate_salt();
        let salt2 = CryptoEngine::generate_salt();
        let data = b"data";

        let encrypted = CryptoEngine::encrypt(password, &salt1, data).unwrap();
        let result = CryptoEngine::decrypt(password, &salt2, &encrypted);
        assert!(result.is_err());
    }

    #[test]
    fn test_short_encrypted_data_fails() {
        let salt = CryptoEngine::generate_salt();
        let result = CryptoEngine::decrypt("password", &salt, &[1, 2, 3]);
        assert!(result.is_err());
    }

    #[test]
    fn test_derive_key_deterministic() {
        let password = "test";
        let salt = b"0123456789abcdef";
        let key1 = CryptoEngine::derive_key(password, salt).unwrap();
        let key2 = CryptoEngine::derive_key(password, salt).unwrap();
        assert_eq!(key1, key2);
    }

    #[test]
    fn test_generate_salt_unique() {
        let salt1 = CryptoEngine::generate_salt();
        let salt2 = CryptoEngine::generate_salt();
        assert_ne!(salt1, salt2);
    }
}
