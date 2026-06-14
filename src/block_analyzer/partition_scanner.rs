use std::fs::File;
use std::io::{Read, Seek, SeekFrom};

use anyhow::{anyhow, Result};
use gpt::GptConfig;

#[derive(Debug, Clone, PartialEq)]
pub enum PartitionScheme {
    Mbr,
    Gpt,
    Unknown,
}

#[derive(Debug, Clone)]
pub struct PartitionInfo {
    pub index: u32,
    pub start_lba: u64,
    pub end_lba: u64,
    pub size_bytes: u64,
    pub partition_type: String,
    pub fs_type: FileSystemType,
}

#[derive(Debug, Clone, PartialEq)]
pub enum FileSystemType {
    Ntfs,
    Ext4,
    Fat32,
    Unknown,
}

fn detect_fs_type_raw(sector: &[u8]) -> FileSystemType {
    if sector.len() < 512 {
        return FileSystemType::Unknown;
    }
    if &sector[0x03..0x08] == b"NTFS" {
        return FileSystemType::Ntfs;
    }
    let magic = u16::from_le_bytes([sector[0x38], sector[0x39]]);
    if magic == 0xEF53 {
        return FileSystemType::Ext4;
    }
    FileSystemType::Unknown
}

fn detect_fs_type_at(disk_path: &str, start_lba: u64) -> Result<FileSystemType> {
    let mut file = File::open(disk_path)?;
    file.seek(SeekFrom::Start(start_lba * 512))?;
    let mut boot_sector = [0u8; 512];
    file.read_exact(&mut boot_sector)?;
    Ok(detect_fs_type_raw(&boot_sector))
}

fn mbr_partition_type_is_gpt(ptype: u8) -> bool {
    ptype == 0xEE
}

pub fn scan_partitions(disk_path: &str) -> Result<Vec<PartitionInfo>> {
    let mut file = File::open(disk_path)?;
    let mut mbr_buffer = [0u8; 512];
    file.read_exact(&mut mbr_buffer)?;

    if mbr_buffer[510] != 0x55 || mbr_buffer[511] != 0xAA {
        anyhow::bail!("Invalid disk signature (no MBR/GPT)");
    }

    let mut has_ee = false;
    for i in 0..4 {
        let offset = 0x1BE + i * 16;
        if offset + 4 < mbr_buffer.len() {
            let ptype = mbr_buffer[offset + 4];
            if mbr_partition_type_is_gpt(ptype) {
                has_ee = true;
                break;
            }
        }
    }

    if has_ee {
        scan_gpt(disk_path)
    } else {
        scan_mbr(disk_path, &mbr_buffer)
    }
}

fn scan_mbr(disk_path: &str, mbr: &[u8]) -> Result<Vec<PartitionInfo>> {
    let mut partitions = Vec::new();

    for i in 0..4 {
        let entry_offset = 0x1BE + i * 16;
        if entry_offset + 16 > mbr.len() {
            break;
        }

        let ptype = mbr[entry_offset + 4];
        if ptype == 0x00 {
            continue;
        }

        let start_lba =
            u32::from_le_bytes(mbr[entry_offset + 8..entry_offset + 12].try_into().unwrap()) as u64;
        let sector_count = u32::from_le_bytes(
            mbr[entry_offset + 12..entry_offset + 16]
                .try_into()
                .unwrap(),
        ) as u64;

        let fs_type = detect_fs_type_at(disk_path, start_lba)?;

        partitions.push(PartitionInfo {
            index: i as u32,
            start_lba,
            end_lba: start_lba + sector_count - 1,
            size_bytes: sector_count * 512,
            partition_type: format!("0x{:02X}", ptype),
            fs_type,
        });
    }

    Ok(partitions)
}

fn scan_gpt(disk_path: &str) -> Result<Vec<PartitionInfo>> {
    let gpt = GptConfig::new()
        .writable(false)
        .open(disk_path)
        .map_err(|e| anyhow!("GPT error: {}", e))?;

    let mut partitions = Vec::new();
    for (idx, part) in gpt.partitions() {
        let fs_type = detect_fs_type_at(disk_path, part.first_lba)?;
        let type_name = part.name.trim_end_matches('\u{0000}').to_string();

        partitions.push(PartitionInfo {
            index: *idx,
            start_lba: part.first_lba,
            end_lba: part.last_lba,
            size_bytes: (part.last_lba - part.first_lba + 1) * 512,
            partition_type: if type_name.is_empty() {
                format!("{:?}", part.part_type_guid)
            } else {
                type_name
            },
            fs_type,
        });
    }
    Ok(partitions)
}
