use std::fs::File;
use std::io::{Read, Seek};

use anyhow::Result;
use zstd::bulk::Decompressor;

use crate::io_engine::async_writer::VerifyMode;

pub struct VerifyReport {
    pub total_blocks: u64,
    pub ok_blocks: u64,
    pub corrupt_blocks: u64,
    pub first_error_offset: Option<u64>,
    pub verify_mode: VerifyMode,
    pub compression_level: Option<i32>,
}

pub struct VerifyEngine {
    backup_path: String,
    verify_mode: VerifyMode,
}

impl VerifyEngine {
    pub fn new(backup_path: &str, verify_mode: VerifyMode) -> Self {
        Self {
            backup_path: backup_path.to_string(),
            verify_mode,
        }
    }

    pub fn run(&self) -> Result<VerifyReport> {
        let mut file = File::open(&self.backup_path)?;

        let header = read_header(&mut file)?;
        let file_verify_mode = header.verify_mode;
        let compression_level = header.compression_level;

        if self.verify_mode != VerifyMode::None && file_verify_mode != self.verify_mode {
            log::warn!(
                "Requested verify mode {:?} differs from file mode {:?}. Using file mode.",
                self.verify_mode,
                file_verify_mode
            );
        }

        let effective_mode = if file_verify_mode == VerifyMode::None {
            self.verify_mode
        } else {
            file_verify_mode
        };

        let mut total = 0u64;
        let mut ok = 0u64;
        let mut corrupt = 0u64;
        let mut first_error: Option<u64> = None;

        let mut size_buf = [0u8; 4];
        let mut hash_buf = vec![0u8; effective_mode.hash_size()];

        let has_decompressor = compression_level.is_some() && compression_level.unwrap_or(-1) >= 0;
        let mut decompressor = if has_decompressor {
            Some(Decompressor::new()?)
        } else {
            None
        };

        loop {
            let offset = file.stream_position()?;

            if file.read_exact(&mut size_buf).is_err() {
                break;
            }
            let size_word = u32::from_le_bytes(size_buf);
            if size_word == 0 {
                break;
            }

            let hash_size = (size_word >> 24) as usize;
            let data_size = (size_word & 0x00FFFFFF) as usize;

            if hash_size > 0 {
                hash_buf.resize(hash_size, 0);
                if file.read_exact(&mut hash_buf).is_err() {
                    break;
                }
            }

            let mut compressed = vec![0u8; data_size];
            if file.read_exact(&mut compressed).is_err() {
                break;
            }

            let verify_data: Vec<u8> = if let Some(ref mut dec) = decompressor {
                dec.decompress(&compressed, 65536)?
            } else {
                compressed
            };

            let match_ok = match effective_mode {
                VerifyMode::None => true,
                VerifyMode::Crc32 if hash_size >= 4 => {
                    let expected = u32::from_le_bytes(hash_buf[..4].try_into().unwrap_or_default());
                    let actual = crc32fast::hash(&verify_data);
                    expected == actual
                }
                VerifyMode::Blake3 if hash_size >= 32 => {
                    let mut expected = [0u8; 32];
                    expected.copy_from_slice(&hash_buf[..32]);
                    let actual = blake3::hash(&verify_data);
                    *actual.as_bytes() == expected
                }
                _ => true,
            };

            total += 1;
            if match_ok {
                ok += 1;
            } else {
                corrupt += 1;
                if first_error.is_none() {
                    first_error = Some(offset);
                }
                log::error!(
                    "Verify failed at block {} (offset {}): hash mismatch",
                    total,
                    offset
                );
            }
        }

        Ok(VerifyReport {
            total_blocks: total,
            ok_blocks: ok,
            corrupt_blocks: corrupt,
            first_error_offset: first_error,
            verify_mode: effective_mode,
            compression_level,
        })
    }
}

struct FileHeader {
    verify_mode: VerifyMode,
    compression_level: Option<i32>,
}

fn read_header(file: &mut File) -> Result<FileHeader> {
    let mut magic = [0u8; 4];
    file.read_exact(&mut magic)?;
    if &magic != b"UCLN" {
        anyhow::bail!("Not a valid uClone backup file (bad magic)");
    }

    let mut version_buf = [0u8; 4];
    file.read_exact(&mut version_buf)?;
    let _version = u32::from_le_bytes(version_buf);

    let mut mode_buf = [0u8; 4];
    file.read_exact(&mut mode_buf)?;
    let verify_mode = match u32::from_le_bytes(mode_buf) {
        0 => VerifyMode::None,
        1 => VerifyMode::Crc32,
        2 => VerifyMode::Blake3,
        _ => VerifyMode::None,
    };

    let mut comp_buf = [0u8; 4];
    file.read_exact(&mut comp_buf)?;
    let comp_level = i32::from_le_bytes(comp_buf);
    let compression_level = if comp_level >= 0 {
        Some(comp_level)
    } else {
        None
    };

    let mut _total_blocks_buf = [0u8; 8];
    file.read_exact(&mut _total_blocks_buf)?;

    Ok(FileHeader {
        verify_mode,
        compression_level,
    })
}
