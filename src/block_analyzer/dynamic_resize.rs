use anyhow::{anyhow, Result};

use super::partition_scanner::{FileSystemType, PartitionInfo};

pub struct DynamicResizer {
    source_partitions: Vec<PartitionInfo>,
    target_total_sectors: u64,
    _min_free_space_percent: u8,
}

#[derive(Debug)]
pub struct ResizedPartition {
    pub original_index: u32,
    pub new_start_lba: u64,
    pub new_end_lba: u64,
    pub size_bytes: u64,
    pub fs_type: FileSystemType,
    pub shrink_possible: bool,
}

impl DynamicResizer {
    pub fn new(source_partitions: Vec<PartitionInfo>, target_total_sectors: u64) -> Self {
        Self {
            source_partitions,
            target_total_sectors,
            _min_free_space_percent: 10,
        }
    }

    pub fn calculate_resize_plan(&self) -> Result<Vec<ResizedPartition>> {
        let target_capacity = self.target_total_sectors * 512;
        let total_used = self.estimate_total_used_bytes();
        let total_source_size: u64 = self.source_partitions.iter().map(|p| p.size_bytes).sum();

        if total_used > target_capacity {
            return Err(anyhow!(
                "Used space ({:.2}GB) exceeds target capacity ({:.2}GB)",
                total_used as f64 / (1024.0 * 1024.0 * 1024.0),
                target_capacity as f64 / (1024.0 * 1024.0 * 1024.0)
            ));
        }

        if total_source_size <= target_capacity {
            return self.plan_direct_copy();
        }

        self.plan_with_shrink(target_capacity)
    }

    fn plan_direct_copy(&self) -> Result<Vec<ResizedPartition>> {
        let mut resized = Vec::new();
        let mut current_lba = 2048u64;

        for part in &self.source_partitions {
            let size_bytes = part.size_bytes;
            let new_end_lba = current_lba + (size_bytes / 512);

            resized.push(ResizedPartition {
                original_index: part.index,
                new_start_lba: current_lba,
                new_end_lba,
                size_bytes,
                fs_type: part.fs_type.clone(),
                shrink_possible: false,
            });

            current_lba = new_end_lba + 2048;
        }

        Ok(resized)
    }

    fn plan_with_shrink(&self, target_capacity: u64) -> Result<Vec<ResizedPartition>> {
        let total_used = self.estimate_total_used_bytes();
        let free_for_distribution = target_capacity - total_used;
        let num_shrinkable = self
            .source_partitions
            .iter()
            .filter(|p| p.fs_type == FileSystemType::Ntfs || p.fs_type == FileSystemType::Ext4)
            .count() as u64;

        let mut resized = Vec::new();
        let mut current_lba = 2048u64;

        for part in &self.source_partitions {
            let used_estimate = self.estimate_partition_usage(part);
            let free_in_part = part.size_bytes.saturating_sub(used_estimate);

            let (shrink_possible, new_size_bytes) = match part.fs_type {
                FileSystemType::Ntfs => {
                    let max_shrink = free_in_part * 90 / 100;
                    let extra = if num_shrinkable > 0 {
                        free_for_distribution / num_shrinkable
                    } else {
                        0
                    };
                    let new_size = used_estimate + extra.min(max_shrink);
                    (true, new_size.max(used_estimate))
                }
                FileSystemType::Ext4 => {
                    let max_shrink = free_in_part * 70 / 100;
                    let extra = if num_shrinkable > 0 {
                        free_for_distribution / num_shrinkable
                    } else {
                        0
                    };
                    let new_size = used_estimate + extra.min(max_shrink);
                    (true, new_size.max(used_estimate))
                }
                _ => (false, part.size_bytes),
            };

            let new_end_lba = current_lba + (new_size_bytes / 512);

            resized.push(ResizedPartition {
                original_index: part.index,
                new_start_lba: current_lba,
                new_end_lba,
                size_bytes: new_size_bytes,
                fs_type: part.fs_type.clone(),
                shrink_possible,
            });

            current_lba = new_end_lba + 2048;
        }

        Ok(resized)
    }

    fn estimate_total_used_bytes(&self) -> u64 {
        self.source_partitions
            .iter()
            .map(|p| self.estimate_partition_usage(p))
            .sum()
    }

    fn estimate_partition_usage(&self, partition: &PartitionInfo) -> u64 {
        partition.size_bytes * 60 / 100
    }
}
