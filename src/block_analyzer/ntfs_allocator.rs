use std::io::{BufReader, Read, Seek};

use anyhow::Result;
use ntfs::{KnownNtfsFileRecordNumber, Ntfs, NtfsReadSeek};

pub struct NtfsAllocator;

impl NtfsAllocator {
    pub fn read_bitmap<T: Read + Seek>(fs: T) -> Result<Vec<u8>> {
        let mut reader = BufReader::new(fs);
        let ntfs = Ntfs::new(&mut reader)?;

        let bitmap_file = ntfs.file(&mut reader, KnownNtfsFileRecordNumber::Bitmap as u64)?;

        let data_item = bitmap_file
            .data(&mut reader, "")
            .ok_or_else(|| anyhow::anyhow!("$Bitmap has no data attribute"))??;

        let attr = data_item.to_attribute()?;
        let mut value = attr.value(&mut reader)?;

        let size = value.len() as usize;
        let mut bitmap_data = vec![0u8; size];
        value.read_exact(&mut reader, &mut bitmap_data)?;

        Ok(bitmap_data)
    }

    pub fn allocated_ranges(
        bitmap_data: &[u8],
        start_lba: u64,
        total_clusters: u64,
        cluster_size: u64,
    ) -> Vec<(u64, u64)> {
        let mut ranges = Vec::new();
        let mut current_start: Option<u64> = None;

        for cluster_idx in 0..total_clusters {
            let byte_idx = (cluster_idx / 8) as usize;
            let bit_idx = (cluster_idx % 8) as u8;

            if byte_idx >= bitmap_data.len() {
                break;
            }

            let is_allocated = (bitmap_data[byte_idx] >> bit_idx) & 1 == 1;

            if is_allocated {
                if current_start.is_none() {
                    current_start = Some(cluster_idx);
                }
            } else if let Some(start) = current_start {
                let start_lba_abs = start_lba + start * cluster_size;
                let end_lba_abs = start_lba + (cluster_idx - 1) * cluster_size;
                ranges.push((start_lba_abs, end_lba_abs));
                current_start = None;
            }
        }

        if let Some(start) = current_start {
            let start_lba_abs = start_lba + start * cluster_size;
            let end_lba_abs = start_lba + total_clusters * cluster_size;
            ranges.push((start_lba_abs, end_lba_abs));
        }

        ranges
    }
}
