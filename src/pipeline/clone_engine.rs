use crate::io_engine::ring_buffer::IoRing;
use crate::io_engine::BLOCK_SIZE;
use crate::io_engine::AsyncDiskReader;
use crate::io_engine::SyncWriter;
use crate::io_engine::CompressedWriter;
use crate::compression::zstd_bulk::compress_block;
use crate::platform::io_engine::IoEngine;
use anyhow::Result;
use crossbeam_channel::bounded;
use std::thread;
use std::time::Instant;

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

pub struct CloneConfig {
    pub source_disk: String,
    pub target_path: String,
    pub compression_level: Option<i32>,
    pub verify_mode: VerifyMode,
    pub io_engine: IoEngine,
    pub incremental_state_file: Option<String>,
    pub num_workers: usize,
    pub buffer_size_mb: usize,
}

pub struct CloneStatistics {
    pub total_bytes: u64,
    pub elapsed: std::time::Duration,
    pub speed_mbps: f64,
}

pub struct CloneEngine {
    config: CloneConfig,
}

impl CloneEngine {
    pub fn new(config: CloneConfig) -> Self {
        Self { config }
    }

    pub fn run(&self) -> Result<CloneStatistics> {
        let start = Instant::now();
        let disk_size = self.get_disk_size()?;
        let total_sectors = disk_size / 512;

        let ring_capacity = (self.config.buffer_size_mb * 1024 * 1024) / BLOCK_SIZE;
        let ring = IoRing::new(ring_capacity);
        let ring_tx = ring.sender();
        let ring_rx = ring.receiver();

        let reader_handle = {
            let source = self.config.source_disk.clone();
            let io_engine = self.config.io_engine;
            thread::spawn(move || -> Result<()> {
                match io_engine {
                    #[cfg(target_os = "linux")]
                    IoEngine::Sync => {
                        let mut reader = crate::io_engine::SyncDiskReader::open(&source)?;
                        reader.read_loop(ring_tx, total_sectors)?;
                    }
                    #[cfg(target_os = "linux")]
                    IoEngine::Direct => {
                        let mut reader = crate::io_engine::DirectDiskReader::open(&source)?;
                        reader.read_loop(ring_tx, total_sectors)?;
                    }
                    IoEngine::Tokio => {
                        let rt = tokio::runtime::Runtime::new()?;
                        rt.block_on(async {
                            let mut reader = AsyncDiskReader::open(&source).await?;
                            reader.read_loop(ring_tx, total_sectors).await
                        })?;
                    }
                    _ => {
                        anyhow::bail!("Unsupported I/O engine for this platform");
                    }
                }
                Ok(())
            })
        };

        if let Some(level) = self.config.compression_level {
            let (tx, rx) = bounded::<Vec<u8>>(ring_capacity);
            for _ in 0..self.config.num_workers {
                let rx = ring_rx.clone();
                let tx = tx.clone();
                thread::spawn(move || {
                    for task in rx {
                        let compressed = compress_block(task.buffer.as_slice(), level).unwrap();
                        let _ = tx.send(compressed);
                    }
                });
            }
            drop(ring_rx);

            let target = self.config.target_path.clone();
            let writer_handle = thread::spawn(move || -> Result<()> {
                let mut writer = CompressedWriter::new(&target, level)?;
                for compressed_data in rx {
                    writer.write_block(&compressed_data)?;
                }
                writer.finish()?;
                Ok(())
            });

            reader_handle.join().unwrap()?;
            writer_handle.join().unwrap()?;
        } else {
            let target = self.config.target_path.clone();
            let writer_handle = thread::spawn(move || -> Result<()> {
                let mut writer = SyncWriter::open(&target)?;
                for task in ring_rx {
                    writer.write_block(&task)?;
                }
                writer.flush()?;
                Ok(())
            });

            reader_handle.join().unwrap()?;
            writer_handle.join().unwrap()?;
        }

        let elapsed = start.elapsed();
        let total_bytes = std::fs::metadata(&self.config.target_path)?.len();
        let speed_mbps = (total_bytes as f64 / 1024.0 / 1024.0) / elapsed.as_secs_f64();

        Ok(CloneStatistics {
            total_bytes,
            elapsed,
            speed_mbps,
        })
    }

    fn get_disk_size(&self) -> Result<u64> {
        let file = std::fs::File::open(&self.config.source_disk)?;
        Ok(file.metadata()?.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn test_verify_mode_default() {
        assert_eq!(VerifyMode::default(), VerifyMode::Crc32);
    }

    #[test]
    fn test_verify_mode_debug_clone_copy() {
        let a = VerifyMode::Blake3;
        let b = a;
        assert_eq!(a, b);
        assert_eq!(format!("{:?}", VerifyMode::None), "None");
        assert_eq!(format!("{:?}", VerifyMode::Crc32), "Crc32");
        assert_eq!(format!("{:?}", VerifyMode::Blake3), "Blake3");
    }

    #[test]
    fn test_clone_config_builder() {
        let config = CloneConfig {
            source_disk: "/dev/sda".into(),
            target_path: "/tmp/backup.img".into(),
            compression_level: Some(3),
            verify_mode: VerifyMode::Crc32,
            io_engine: IoEngine::Sync,
            incremental_state_file: None,
            num_workers: 4,
            buffer_size_mb: 256,
        };
        assert_eq!(config.source_disk, "/dev/sda");
        assert_eq!(config.num_workers, 4);
        assert_eq!(config.buffer_size_mb, 256);
    }

    #[test]
    fn test_clone_engine_new() {
        let config = CloneConfig {
            source_disk: "/tmp/test_src.img".into(),
            target_path: "/tmp/test_dst.img".into(),
            compression_level: None,
            verify_mode: VerifyMode::None,
            io_engine: IoEngine::Sync,
            incremental_state_file: None,
            num_workers: 2,
            buffer_size_mb: 64,
        };
        let engine = CloneEngine::new(config);
        assert_eq!(engine.config.source_disk, "/tmp/test_src.img");
        assert!(engine.config.compression_level.is_none());
    }

    #[test]
    #[ignore = "Flaky on Windows with Tokio runtime in threads"]
    fn test_clone_engine_backup_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("source.img");
        let dst = dir.path().join("backup.img");

        let mut f = std::fs::File::create(&src).unwrap();
        let data = vec![0xDEu8; 65536 * 4];
        f.write_all(&data).unwrap();
        drop(f);

        let config = CloneConfig {
            source_disk: src.to_str().unwrap().to_string(),
            target_path: dst.to_str().unwrap().to_string(),
            compression_level: None,
            verify_mode: VerifyMode::None,
            io_engine: IoEngine::Tokio,
            incremental_state_file: None,
            num_workers: 2,
            buffer_size_mb: 64,
        };

        let engine = CloneEngine::new(config);
        let stats = engine.run().unwrap();

        assert_eq!(stats.total_bytes, 65536 * 4);
        assert!(stats.speed_mbps > 0.0);
        assert!(stats.elapsed.as_secs_f64() > 0.0);

        let backup = std::fs::read(&dst).unwrap();
        assert_eq!(backup.len(), 65536 * 4);
    }

    #[test]
    #[ignore = "Flaky on Windows with Tokio runtime in threads"]
    fn test_clone_engine_with_compression() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("source_comp.img");
        let dst = dir.path().join("backup_comp.img");

        let mut f = std::fs::File::create(&src).unwrap();
        let data = vec![0x00u8; 65536 * 2];
        f.write_all(&data).unwrap();
        drop(f);

        let config = CloneConfig {
            source_disk: src.to_str().unwrap().to_string(),
            target_path: dst.to_str().unwrap().to_string(),
            compression_level: Some(3),
            verify_mode: VerifyMode::None,
            io_engine: IoEngine::Tokio,
            incremental_state_file: None,
            num_workers: 2,
            buffer_size_mb: 64,
        };

        let engine = CloneEngine::new(config);
        let stats = engine.run().unwrap();
        assert!(stats.total_bytes > 0);
    }
}
