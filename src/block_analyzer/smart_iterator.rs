use std::fs::File;
use std::io::{Read, Seek, SeekFrom};

use anyhow::Result;

use super::ntfs_allocator::NtfsAllocator;
use super::partition_scanner::{FileSystemType, PartitionInfo};

pub struct AllocatedRange {
    pub start_lba: u64,
    pub end_lba: u64,
    pub partition_index: u32,
}

pub struct SmartBlockIterator {
    disk_path: String,
    partitions: Vec<PartitionInfo>,
    ranges: Vec<AllocatedRange>,
    current_range: usize,
    block_size: u64,
}

impl SmartBlockIterator {
    pub fn new(disk_path: &str, block_size: u64) -> Result<Self> {
        let partitions = super::partition_scanner::scan_partitions(disk_path)?;
        let ranges = Self::collect_allocated_ranges(disk_path, &partitions, block_size)?;

        Ok(Self {
            disk_path: disk_path.to_string(),
            partitions,
            ranges,
            current_range: 0,
            block_size,
        })
    }

    fn collect_allocated_ranges(
        disk_path: &str,
        partitions: &[PartitionInfo],
        _block_size: u64,
    ) -> Result<Vec<AllocatedRange>> {
        let mut all_ranges = Vec::new();

        for part in partitions {
            let part_ranges = Self::allocated_ranges_for_partition(disk_path, part)?;

            for (start, end) in part_ranges {
                all_ranges.push(AllocatedRange {
                    start_lba: start,
                    end_lba: end,
                    partition_index: part.index,
                });
            }
        }

        all_ranges.sort_by_key(|r| r.start_lba);
        Ok(all_ranges)
    }

    fn allocated_ranges_for_partition(
        disk_path: &str,
        partition: &PartitionInfo,
    ) -> Result<Vec<(u64, u64)>> {
        match partition.fs_type {
            FileSystemType::Ntfs => {
                let file = File::open(disk_path)?;
                let partition_offset = partition.start_lba * 512;
                let mut partitioned = SlicedFile {
                    inner: file,
                    offset: partition_offset,
                };

                let bitmap_data = NtfsAllocator::read_bitmap(&mut partitioned)?;
                let partition_sectors = partition.end_lba - partition.start_lba;
                let total_clusters = partition_sectors / 8;
                let cluster_size = 8u64;

                Ok(NtfsAllocator::allocated_ranges(
                    &bitmap_data,
                    partition.start_lba,
                    total_clusters,
                    cluster_size,
                ))
            }
            FileSystemType::Ext4 => {
                let mut file = File::open(disk_path)?;
                let partition_offset = partition.start_lba * 512;
                file.seek(SeekFrom::Start(partition_offset))?;

                let (bitmap, _total_blocks, block_size) =
                    super::ext4_allocator::Ext4Allocator::read_block_bitmap(&mut file)?;

                Ok(super::ext4_allocator::Ext4Allocator::allocated_ranges(
                    &bitmap,
                    partition.start_lba,
                    block_size,
                ))
            }
            _ => Ok(vec![(partition.start_lba, partition.end_lba)]),
        }
    }

    pub fn total_allocated_bytes(&self) -> u64 {
        self.ranges
            .iter()
            .map(|r| (r.end_lba - r.start_lba + 1) * 512)
            .sum()
    }

    pub fn partition_count(&self) -> usize {
        self.partitions.len()
    }

    pub fn partitions(&self) -> &[PartitionInfo] {
        &self.partitions
    }

    pub fn range_count(&self) -> usize {
        self.ranges.len()
    }

    pub async fn read_next_block(&mut self) -> Result<Option<(u64, Vec<u8>)>> {
        if self.current_range >= self.ranges.len() {
            return Ok(None);
        }

        let range = &self.ranges[self.current_range];
        let range_len = (range.end_lba - range.start_lba + 1) * 512;
        let bytes_to_read = self.block_size.min(range_len);

        let mut file = File::open(&self.disk_path)?;
        file.seek(SeekFrom::Start(range.start_lba * 512))?;
        let mut buf = vec![0u8; bytes_to_read as usize];
        file.read_exact(&mut buf)?;

        let sector_start = range.start_lba;

        let consume_sectors = bytes_to_read / 512;
        if consume_sectors >= (range.end_lba - range.start_lba + 1) {
            self.current_range += 1;
        } else {
            self.ranges[self.current_range].start_lba += consume_sectors;
        }

        Ok(Some((sector_start, buf)))
    }
}

struct SlicedFile {
    inner: File,
    offset: u64,
}

impl Read for SlicedFile {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.inner.read(buf)
    }
}

impl Seek for SlicedFile {
    fn seek(&mut self, pos: SeekFrom) -> std::io::Result<u64> {
        match pos {
            SeekFrom::Start(offset) => self.inner.seek(SeekFrom::Start(self.offset + offset)),
            SeekFrom::End(offset) => self.inner.seek(SeekFrom::End(offset)),
            SeekFrom::Current(offset) => self.inner.seek(SeekFrom::Current(offset)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn test_sliced_file_seek_start() {
        let mut f = tempfile::tempfile().unwrap();
        f.write_all(b"Hello, World!").unwrap();
        let mut sliced = SlicedFile {
            inner: f,
            offset: 7,
        };
        let pos = sliced.seek(SeekFrom::Start(0)).unwrap();
        assert_eq!(pos, 7);
        let mut buf = [0u8; 5];
        sliced.read_exact(&mut buf).unwrap();
        assert_eq!(&buf, b"World");
    }

    #[test]
    fn test_allocated_range_struct() {
        let r = AllocatedRange {
            start_lba: 2048,
            end_lba: 4096,
            partition_index: 1,
        };
        assert_eq!(r.start_lba, 2048);
        assert_eq!(r.end_lba, 4096);
        assert_eq!(r.partition_index, 1);
    }

    #[test]
    fn test_allocated_range_sort_order() {
        let mut ranges = vec![
            AllocatedRange { start_lba: 5000, end_lba: 6000, partition_index: 2 },
            AllocatedRange { start_lba: 1000, end_lba: 2000, partition_index: 1 },
        ];
        ranges.sort_by_key(|r| r.start_lba);
        assert_eq!(ranges[0].start_lba, 1000);
        assert_eq!(ranges[1].start_lba, 5000);
    }
}
