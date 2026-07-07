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

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Write, SeekFrom};

    fn write_valid_header(file: &mut File, verify: u32, comp: i32, blocks: u64) {
        file.write_all(b"UCLN").unwrap();
        file.write_all(&1u32.to_le_bytes()).unwrap();
        file.write_all(&verify.to_le_bytes()).unwrap();
        file.write_all(&comp.to_le_bytes()).unwrap();
        file.write_all(&blocks.to_le_bytes()).unwrap();
    }

    fn write_block(file: &mut File, verify_mode: VerifyMode, data: &[u8]) {
        let hash_bytes = match verify_mode {
            VerifyMode::None => vec![],
            VerifyMode::Crc32 => crc32fast::hash(data).to_le_bytes().to_vec(),
            VerifyMode::Blake3 => blake3::hash(data).as_bytes().to_vec(),
        };
        let hash_size = hash_bytes.len() as u32;
        let size_prefix = (data.len() as u32 | (hash_size << 24)).to_le_bytes();
        file.write_all(&size_prefix).unwrap();
        if !hash_bytes.is_empty() {
            file.write_all(&hash_bytes).unwrap();
        }
        file.write_all(data).unwrap();
    }

    #[test]
    fn test_read_header_valid() {
        let mut f = tempfile::tempfile().unwrap();
        write_valid_header(&mut f, 1, 3, 100);
        f.seek(SeekFrom::Start(0)).unwrap();
        let header = read_header(&mut f).unwrap();
        assert_eq!(header.verify_mode, VerifyMode::Crc32);
        assert_eq!(header.compression_level, Some(3));
    }

    #[test]
    fn test_read_header_no_compression() {
        let mut f = tempfile::tempfile().unwrap();
        write_valid_header(&mut f, 0, -1, 0);
        f.seek(SeekFrom::Start(0)).unwrap();
        let header = read_header(&mut f).unwrap();
        assert_eq!(header.verify_mode, VerifyMode::None);
        assert_eq!(header.compression_level, None);
    }

    #[test]
    fn test_read_header_invalid_magic() {
        let mut f = tempfile::tempfile().unwrap();
        f.write_all(b"BADMAGIC").unwrap();
        f.seek(SeekFrom::Start(0)).unwrap();
        let result = read_header(&mut f);
        assert!(result.is_err());
    }

    #[test]
    fn test_verify_engine_none_verify() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("backup.bin");
        let mut f = std::fs::File::create(&path).unwrap();
        write_valid_header(&mut f, 0, -1, 0);
        write_block(&mut f, VerifyMode::None, b"block1");
        write_block(&mut f, VerifyMode::None, b"block2");
        write_block(&mut f, VerifyMode::None, b"block3");
        drop(f);

        let engine = VerifyEngine::new(path.to_str().unwrap(), VerifyMode::None);
        let report = engine.run().unwrap();
        assert_eq!(report.total_blocks, 3);
        assert_eq!(report.ok_blocks, 3);
        assert_eq!(report.corrupt_blocks, 0);
    }

    #[test]
    fn test_verify_engine_crc32() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("backup_crc.bin");
        let mut f = std::fs::File::create(&path).unwrap();
        write_valid_header(&mut f, 1, -1, 0);
        write_block(&mut f, VerifyMode::Crc32, b"data block");
        drop(f);

        let engine = VerifyEngine::new(path.to_str().unwrap(), VerifyMode::Crc32);
        let report = engine.run().unwrap();
        assert_eq!(report.total_blocks, 1);
        assert_eq!(report.ok_blocks, 1);
        assert_eq!(report.corrupt_blocks, 0);
    }

    #[test]
    fn test_verify_engine_blake3() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("backup_blake3.bin");
        let mut f = std::fs::File::create(&path).unwrap();
        write_valid_header(&mut f, 2, -1, 0);
        write_block(&mut f, VerifyMode::Blake3, b"blake3 check");
        drop(f);

        let engine = VerifyEngine::new(path.to_str().unwrap(), VerifyMode::Blake3);
        let report = engine.run().unwrap();
        assert_eq!(report.total_blocks, 1);
        assert_eq!(report.ok_blocks, 1);
    }

    #[test]
    fn test_verify_engine_corrupted_data() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("corrupt.bin");
        let mut f = std::fs::File::create(&path).unwrap();
        write_valid_header(&mut f, 1, -1, 0);
        write_block(&mut f, VerifyMode::Crc32, b"original data");
        drop(f);

        let content = std::fs::read(&path).unwrap();
        let pos = content.len() - 5;
        let mut corrupted = content.clone();
        corrupted[pos] ^= 0xFF;
        std::fs::write(&path, corrupted).unwrap();

        let engine = VerifyEngine::new(path.to_str().unwrap(), VerifyMode::Crc32);
        let report = engine.run().unwrap();
        assert_eq!(report.total_blocks, 1);
        assert_eq!(report.ok_blocks, 0);
        assert_eq!(report.corrupt_blocks, 1);
        assert!(report.first_error_offset.is_some());
    }
}
