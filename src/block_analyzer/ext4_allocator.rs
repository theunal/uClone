use std::io::{Read, Seek, SeekFrom};

use anyhow::Result;

pub struct Ext4Allocator;

impl Ext4Allocator {
    pub fn read_block_bitmap<T: Read + Seek>(fs: &mut T) -> Result<(Vec<u8>, u64, u64)> {
        let mut superblock = [0u8; 1024];
        fs.seek(SeekFrom::Start(1024))?;
        fs.read_exact(&mut superblock)?;

        let block_size = 1024u64 << ((superblock[24] as u64) << 0);
        let blocks_per_group = u32::from_le_bytes(superblock[32..36].try_into().unwrap()) as u64;
        let total_blocks = u64::from_le_bytes(superblock[1032..1040].try_into().unwrap());

        let num_groups = (total_blocks + blocks_per_group - 1) / blocks_per_group;

        let mut full_bitmap = Vec::new();

        for group in 0..num_groups {
            let desc_offset = 1024 + block_size + group * 64;
            if desc_offset + 64 > 1024 + block_size + num_groups * 64 {
                break;
            }

            fs.seek(SeekFrom::Start(desc_offset))?;
            let mut desc = [0u8; 64];
            fs.read_exact(&mut desc)?;

            let bitmap_block = u32::from_le_bytes(desc[0..4].try_into().unwrap()) as u64;

            let mut buf = vec![0u8; block_size as usize];
            fs.seek(SeekFrom::Start(bitmap_block * block_size))?;
            fs.read_exact(&mut buf)?;
            full_bitmap.extend_from_slice(&buf);
        }

        Ok((full_bitmap, total_blocks, block_size))
    }

    pub fn allocated_ranges(
        bitmap_data: &[u8],
        start_lba: u64,
        block_size: u64,
    ) -> Vec<(u64, u64)> {
        let mut ranges = Vec::new();
        let mut current_start: Option<u64> = None;

        let total_bits = bitmap_data.len().saturating_mul(8) as u64;

        for block_idx in 0..total_bits {
            let byte_idx = (block_idx / 8) as usize;
            let bit_idx = (block_idx % 8) as u8;

            if byte_idx >= bitmap_data.len() {
                break;
            }

            let is_allocated = (bitmap_data[byte_idx] >> bit_idx) & 1 == 1;

            if is_allocated {
                if current_start.is_none() {
                    current_start = Some(block_idx);
                }
            } else if let Some(start) = current_start {
                let start_lba_abs = start_lba + start * block_size / 512;
                let end_lba_abs = start_lba + (block_idx - 1) * block_size / 512;
                ranges.push((start_lba_abs, end_lba_abs));
                current_start = None;
            }
        }

        if let Some(start) = current_start {
            let start_lba_abs = start_lba + start * block_size / 512;
            let end_lba_abs = start_lba + total_bits * block_size / 512;
            ranges.push((start_lba_abs, end_lba_abs));
        }

        ranges
    }
}
