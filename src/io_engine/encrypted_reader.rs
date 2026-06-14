use std::io::Read;

use anyhow::Result;

use crate::crypto::CryptoEngine;

pub struct EncryptedReader {
    file: std::fs::File,
    password: String,
    salt: [u8; 16],
    pub total_blocks: u64,
    pub verify_ok: u64,
    pub verify_fail: u64,
}

impl EncryptedReader {
    pub fn open(path: &str, password: &str) -> Result<Self> {
        let mut file = std::fs::File::open(path)?;

        let mut salt_len_buf = [0u8; 4];
        file.read_exact(&mut salt_len_buf)?;
        let salt_len = u32::from_le_bytes(salt_len_buf) as usize;

        let mut salt = vec![0u8; salt_len];
        file.read_exact(&mut salt)?;

        let mut salt_arr = [0u8; 16];
        if salt.len() == 16 {
            salt_arr.copy_from_slice(&salt);
        }

        // Read crypto verify mode to position the file cursor past it
        let mut mode_buf = [0u8; 4];
        file.read_exact(&mut mode_buf)?;

        Ok(Self {
            file,
            password: password.to_string(),
            salt: salt_arr,
            total_blocks: 0,
            verify_ok: 0,
            verify_fail: 0,
        })
    }

    fn read_size_prefix(&mut self) -> Result<Option<(usize, usize)>> {
        let mut size_buf = [0u8; 4];
        match self.file.read_exact(&mut size_buf) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(None),
            Err(e) => anyhow::bail!("Read error: {}", e),
        }
        let raw = u32::from_le_bytes(size_buf);
        let hash_size = (raw >> 24) as usize;
        let data_size = (raw & 0x00FFFFFF) as usize;
        Ok(Some((hash_size, data_size)))
    }

    pub fn read_and_verify_block(&mut self) -> Result<Option<Vec<u8>>> {
        let (hash_size, data_size) = match self.read_size_prefix()? {
            Some(v) => v,
            None => return Ok(None),
        };

        let expected_hash = if hash_size > 0 {
            let mut hash = vec![0u8; hash_size];
            self.file.read_exact(&mut hash)?;
            Some(hash)
        } else {
            None
        };

        let mut encrypted = vec![0u8; data_size];
        self.file.read_exact(&mut encrypted)?;

        let plaintext = CryptoEngine::decrypt(&self.password, &self.salt, &encrypted)?;

        self.total_blocks += 1;

        if let Some(expected) = expected_hash {
            let actual = blake3::hash(&plaintext);
            if actual.as_bytes() == expected.as_slice() {
                self.verify_ok += 1;
            } else {
                self.verify_fail += 1;
                anyhow::bail!("Blake3 mismatch at block {}", self.total_blocks);
            }
        } else {
            self.verify_ok += 1;
        }

        Ok(Some(plaintext))
    }

    pub fn verify_all(&mut self) -> Result<bool> {
        loop {
            match self.read_and_verify_block()? {
                Some(_) => {}
                None => break,
            }
        }
        Ok(self.verify_fail == 0)
    }
}
