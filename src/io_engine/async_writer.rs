use std::sync::atomic::{AtomicU64, Ordering};

use anyhow::Result;
use tokio::fs::File;
use tokio::io::AsyncWriteExt;

use super::ring_buffer::BlockTask;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VerifyMode {
    None = 0,
    Crc32 = 1,
    Blake3 = 2,
}

impl Default for VerifyMode {
    fn default() -> Self {
        VerifyMode::Crc32
    }
}

impl VerifyMode {
    pub fn hash_size(&self) -> usize {
        match self {
            VerifyMode::None => 0,
            VerifyMode::Crc32 => 4,
            VerifyMode::Blake3 => 32,
        }
    }
}

pub struct AsyncWriter {
    file: File,
    total_written: AtomicU64,
    verify_mode: VerifyMode,
}

impl AsyncWriter {
    pub async fn open(path: &str, verify_mode: VerifyMode) -> Result<Self> {
        let file = File::create(path).await?;
        Ok(Self {
            file,
            total_written: AtomicU64::new(0),
            verify_mode,
        })
    }

    pub async fn write_block(&mut self, task: &BlockTask) -> Result<()> {
        let data = &task.buffer.as_slice()[..task.len];

        let hash_bytes = match self.verify_mode {
            VerifyMode::None => vec![],
            VerifyMode::Crc32 => {
                let crc = crc32fast::hash(data);
                crc.to_le_bytes().to_vec()
            }
            VerifyMode::Blake3 => {
                let hash = blake3::hash(data);
                hash.as_bytes().to_vec()
            }
        };

        let hash_size = hash_bytes.len() as u32;
        let size_prefix = (task.len as u32 | (hash_size << 24)).to_le_bytes();

        self.file.write_all(&size_prefix).await?;
        if !hash_bytes.is_empty() {
            self.file.write_all(&hash_bytes).await?;
        }
        self.file.write_all(data).await?;

        self.total_written
            .fetch_add(task.len as u64, Ordering::Relaxed);

        if self.verify_mode != VerifyMode::None {
            self.file.flush().await?;
        }

        Ok(())
    }

    pub async fn flush(&mut self) -> Result<()> {
        Ok(self.file.flush().await?)
    }

    pub fn total_written_bytes(&self) -> u64 {
        self.total_written.load(Ordering::Relaxed)
    }
}
