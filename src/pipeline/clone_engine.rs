use std::time::Instant;

use anyhow::Result;
use crossbeam_channel::unbounded;
use tokio::io::AsyncWriteExt;

use crate::compression::zstd_parallel::start_compression_workers;
use crate::incremental::IncrementalCloner;
use crate::io_engine::async_reader::AsyncDiskReader;
use crate::io_engine::async_writer::VerifyMode;
use crate::io_engine::ring_buffer::IoRing;
use crate::io_engine::BLOCK_SIZE;

#[derive(Clone)]
pub struct CloneConfig {
    pub source_disk: String,
    pub target_path: String,
    pub compression_level: Option<i32>,
    pub verify_mode: VerifyMode,
    pub incremental_state_file: Option<String>,
    pub num_workers: usize,
    pub buffer_size_mb: usize,
    pub io_parallelism: usize,
}

pub struct CloneStatistics {
    pub total_bytes: u64,
    pub elapsed_secs: f64,
    pub speed_mbps: f64,
    pub changed_blocks_count: usize,
    pub verified_blocks: u64,
    pub verify_failures: u64,
}

pub struct CloneEngine {
    config: CloneConfig,
}

impl CloneEngine {
    pub fn new(config: CloneConfig) -> Self {
        Self { config }
    }

    pub async fn run(&self) -> Result<CloneStatistics> {
        let start = Instant::now();

        // Copy config values before any closures
        let disk_path = self.config.source_disk.clone();
        let target = self.config.target_path.clone();
        let disk_id = self.get_disk_id(&disk_path).await?;
        let compression_level = self.config.compression_level;
        let verify_mode = self.config.verify_mode;
        let num_workers = self.config.num_workers;
        let io_parallelism = self.config.io_parallelism;
        let incremental_state = self.config.incremental_state_file.clone();
        let ring_capacity = (self.config.buffer_size_mb * 1024 * 1024 / BLOCK_SIZE).max(16);

        let (changed_blocks, incremental) = if let Some(ref state_file) = incremental_state {
            let mut inc = IncrementalCloner::new(state_file)?;
            log::info!("Incremental mode: checking changed blocks...");
            let blocks = inc.find_changed_blocks(&disk_path, &disk_id)?;
            log::info!("Found {} changed blocks", blocks.len());
            (blocks, Some(inc))
        } else {
            (Vec::new(), None)
        };

        let changed_count = changed_blocks.len();

        let ring = IoRing::new(ring_capacity);
        let reader_tx = ring.sender();
        let writer_rx = ring.receiver();

        let file_header = build_file_header(verify_mode, compression_level, changed_count);

        let reader = AsyncDiskReader::open(&disk_path)?;
        let reader_handle = tokio::task::spawn_blocking(move || -> Result<()> {
            let rt = tokio::runtime::Handle::current();
            rt.block_on(async move {
                reader
                    .read_loop(reader_tx, changed_blocks, io_parallelism)
                    .await
            })
        });

        let target_for_writer = target.clone();
        let (writer_result, compression_handles) = if let Some(level) = compression_level {
            let (compressed_tx, compressed_rx) = unbounded();
            let handles = start_compression_workers(writer_rx, compressed_tx, num_workers, level);

            let writer_handle = tokio::task::spawn(async move {
                let mut file = tokio::fs::File::create(&target_for_writer).await?;
                file.write_all(&file_header).await?;

                let mut verified: u64 = 0;
                let mut failed: u64 = 0;

                for compressed_data in compressed_rx {
                    let hash_bytes = match verify_mode {
                        VerifyMode::None => vec![],
                        VerifyMode::Crc32 => {
                            let crc = crc32fast::hash(&compressed_data);
                            crc.to_le_bytes().to_vec()
                        }
                        VerifyMode::Blake3 => {
                            let hash = blake3::hash(&compressed_data);
                            hash.as_bytes().to_vec()
                        }
                    };

                    let hash_size = hash_bytes.len() as u32;
                    let size_prefix =
                        (compressed_data.len() as u32 | (hash_size << 24)).to_le_bytes();

                    file.write_all(&size_prefix).await?;
                    if !hash_bytes.is_empty() {
                        file.write_all(&hash_bytes).await?;
                    }
                    file.write_all(&compressed_data).await?;

                    match verify_mode {
                        VerifyMode::Crc32 => {
                            let actual = crc32fast::hash(&compressed_data);
                            let expected = u32::from_le_bytes(hash_bytes[..4].try_into()?);
                            if expected == actual {
                                verified += 1;
                            } else {
                                failed += 1;
                                log::error!("CRC32 mismatch in compressed block");
                            }
                        }
                        VerifyMode::Blake3 => {
                            let mut expected = [0u8; 32];
                            expected.copy_from_slice(&hash_bytes);
                            let actual = blake3::hash(&compressed_data);
                            if expected == *actual.as_bytes() {
                                verified += 1;
                            } else {
                                failed += 1;
                                log::error!("Blake3 mismatch in compressed block");
                            }
                        }
                        VerifyMode::None => {
                            verified += 1;
                        }
                    }
                }

                file.flush().await?;
                Ok::<_, anyhow::Error>((verified, failed))
            });

            (writer_handle, Some(handles))
        } else {
            let writer_handle = tokio::task::spawn(async move {
                let mut file = tokio::fs::File::create(&target_for_writer).await?;
                file.write_all(&file_header).await?;

                let mut verified: u64 = 0;
                let mut failed: u64 = 0;

                while let Ok(task) = writer_rx.recv() {
                    let data = &task.buffer.as_slice()[..task.len];

                    let hash_bytes = match verify_mode {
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

                    file.write_all(&size_prefix).await?;
                    if !hash_bytes.is_empty() {
                        file.write_all(&hash_bytes).await?;
                    }
                    file.write_all(data).await?;

                    match verify_mode {
                        VerifyMode::Crc32 => {
                            let actual = crc32fast::hash(data);
                            let expected = u32::from_le_bytes(hash_bytes[..4].try_into()?);
                            if expected == actual {
                                verified += 1;
                            } else {
                                failed += 1;
                                log::error!("CRC32 mismatch at sector {}", task.sector_start);
                            }
                        }
                        VerifyMode::Blake3 => {
                            let mut expected = [0u8; 32];
                            expected.copy_from_slice(&hash_bytes);
                            let actual = blake3::hash(data);
                            if expected == *actual.as_bytes() {
                                verified += 1;
                            } else {
                                failed += 1;
                                log::error!("Blake3 mismatch at sector {}", task.sector_start);
                            }
                        }
                        VerifyMode::None => {
                            verified += 1;
                        }
                    }
                }

                file.flush().await?;
                Ok::<_, anyhow::Error>((verified, failed))
            });

            (writer_handle, None)
        };

        drop(ring);
        reader_handle.await??;

        if let Some(handles) = compression_handles {
            for h in handles {
                h.join().unwrap();
            }
        }

        let (verified_blocks, verify_failures) = writer_result.await??;
        let elapsed = start.elapsed();
        let total_bytes = std::fs::metadata(&target)?;
        let total_len = total_bytes.len();
        let speed_mbps = (total_len as f64 / 1024.0 / 1024.0) / elapsed.as_secs_f64();

        if let Some(inc) = incremental {
            inc.save_state()?;
        }

        Ok(CloneStatistics {
            total_bytes: total_len,
            elapsed_secs: elapsed.as_secs_f64(),
            speed_mbps,
            changed_blocks_count: changed_count,
            verified_blocks,
            verify_failures,
        })
    }

    async fn get_disk_id(&self, disk_path: &str) -> Result<String> {
        #[cfg(target_os = "linux")]
        {
            let name = disk_path.trim_start_matches("/dev/");
            let path = format!("/sys/block/{}/serial", name);
            Ok(std::fs::read_to_string(path)
                .map(|s| s.trim().to_string())
                .unwrap_or_else(|_| disk_path.to_string()))
        }

        #[cfg(not(target_os = "linux"))]
        {
            Ok(disk_path.to_string())
        }
    }
}

fn build_file_header(
    verify_mode: VerifyMode,
    compression_level: Option<i32>,
    total_unique_blocks: usize,
) -> Vec<u8> {
    let mut header = Vec::with_capacity(32);
    header.extend_from_slice(b"UCLN");
    header.extend_from_slice(&1u32.to_le_bytes());
    header.extend_from_slice(&(verify_mode as u32).to_le_bytes());
    header.extend_from_slice(&compression_level.unwrap_or(-1).to_le_bytes());
    header.extend_from_slice(&(total_unique_blocks as u64).to_le_bytes());
    header
}
