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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::io_engine::aligned_buffer::AlignedBuffer;

    fn make_task(data: &[u8], sector: u64) -> BlockTask {
        let mut buf = AlignedBuffer::new();
        buf.as_mut_slice()[..data.len()].copy_from_slice(data);
        BlockTask {
            buffer: buf,
            sector_start: sector,
            len: data.len(),
        }
    }

    #[tokio::test]
    async fn test_async_writer_none_verify() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test_none.img");
        let mut writer = AsyncWriter::open(path.to_str().unwrap(), VerifyMode::None).await.unwrap();
        let task = make_task(b"async data", 0);
        writer.write_block(&task).await.unwrap();
        writer.flush().await.unwrap();
        assert_eq!(writer.total_written_bytes(), 10);
        drop(writer);
        let content = std::fs::read(&path).unwrap();
        assert!(content.len() >= 10);
    }

    #[tokio::test]
    async fn test_async_writer_crc32_verify() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test_crc32.img");
        let mut writer = AsyncWriter::open(path.to_str().unwrap(), VerifyMode::Crc32).await.unwrap();
        let data = b"verify me";
        let task = make_task(data, 0);
        writer.write_block(&task).await.unwrap();
        writer.flush().await.unwrap();
        drop(writer);
        let content = std::fs::read(&path).unwrap();
        assert!(content.len() >= 10);
        let size_word = u32::from_le_bytes(content[..4].try_into().unwrap());
        let hash_size = (size_word >> 24) as usize;
        assert_eq!(hash_size, 4);
    }

    #[tokio::test]
    async fn test_async_writer_blake3_verify() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test_blake3.img");
        let mut writer = AsyncWriter::open(path.to_str().unwrap(), VerifyMode::Blake3).await.unwrap();
        let data = b"blake3 test";
        let task = make_task(data, 0);
        writer.write_block(&task).await.unwrap();
        writer.flush().await.unwrap();
        drop(writer);
        let content = std::fs::read(&path).unwrap();
        let size_word = u32::from_le_bytes(content[..4].try_into().unwrap());
        let hash_size = (size_word >> 24) as usize;
        assert_eq!(hash_size, 32);
    }

    #[tokio::test]
    async fn test_verify_mode_default() {
        assert_eq!(VerifyMode::default(), VerifyMode::Crc32);
    }

    #[test]
    fn test_verify_mode_hash_size() {
        assert_eq!(VerifyMode::None.hash_size(), 0);
        assert_eq!(VerifyMode::Crc32.hash_size(), 4);
        assert_eq!(VerifyMode::Blake3.hash_size(), 32);
    }
}
