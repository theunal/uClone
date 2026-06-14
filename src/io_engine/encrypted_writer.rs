use std::sync::atomic::{AtomicU64, Ordering};

use anyhow::Result;
use tokio::fs::File;
use tokio::io::AsyncWriteExt;

use crate::crypto::{CryptoEngine, CryptoVerifyMode};
use crate::io_engine::ring_buffer::BlockTask;

pub struct EncryptedWriter {
    file: File,
    password: String,
    salt: [u8; 16],
    verify_mode: CryptoVerifyMode,
    total_written: AtomicU64,
}

impl EncryptedWriter {
    pub async fn new(path: &str, password: &str, verify_mode: CryptoVerifyMode) -> Result<Self> {
        let salt = CryptoEngine::generate_salt();
        let mut file = File::create(path).await?;

        let salt_len = (salt.len() as u32).to_le_bytes();
        file.write_all(&salt_len).await?;
        file.write_all(&salt).await?;

        let mode_byte = (verify_mode as u32).to_le_bytes();
        file.write_all(&mode_byte).await?;

        Ok(Self {
            file,
            password: password.to_string(),
            salt,
            verify_mode,
            total_written: AtomicU64::new(0),
        })
    }

    pub async fn write_block(&mut self, task: &BlockTask) -> Result<()> {
        let data = &task.buffer.as_slice()[..task.len];
        let encrypted = CryptoEngine::encrypt(&self.password, &self.salt, data)?;

        match self.verify_mode {
            CryptoVerifyMode::Blake3 => {
                let hash = blake3::hash(data);
                let size_prefix = ((encrypted.len() + 32) as u32 | (32u32 << 24)).to_le_bytes();
                self.file.write_all(&size_prefix).await?;
                self.file.write_all(hash.as_bytes()).await?;
                self.file.write_all(&encrypted).await?;
            }
            CryptoVerifyMode::None => {
                let size_prefix = (encrypted.len() as u32).to_le_bytes();
                self.file.write_all(&size_prefix).await?;
                self.file.write_all(&encrypted).await?;
            }
        }

        self.total_written
            .fetch_add(task.len as u64, Ordering::Relaxed);
        Ok(())
    }

    pub async fn flush(&mut self) -> Result<()> {
        Ok(self.file.flush().await?)
    }

    pub fn total_written_bytes(&self) -> u64 {
        self.total_written.load(Ordering::Relaxed)
    }
}
