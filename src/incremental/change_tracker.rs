use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

const BLOCK_SIZE: u64 = 65536;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlockHash {
    pub start_sector: u64,
    pub hash: [u8; 32],
    pub timestamp: u64,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct CloneState {
    pub source_disk_id: String,
    pub total_sectors: u64,
    pub block_size: u64,
    pub blocks: Vec<BlockHash>,
    pub last_clone_time: u64,
}

pub struct IncrementalCloner {
    state_file: String,
    current_state: CloneState,
}

impl IncrementalCloner {
    pub fn new(state_file: &str) -> Result<Self> {
        let current_state = if Path::new(state_file).exists() {
            let file = File::open(state_file)?;
            bincode::deserialize_from(file)?
        } else {
            CloneState {
                source_disk_id: String::new(),
                total_sectors: 0,
                block_size: BLOCK_SIZE,
                blocks: Vec::new(),
                last_clone_time: 0,
            }
        };

        Ok(Self {
            state_file: state_file.to_string(),
            current_state,
        })
    }

    pub fn find_changed_blocks(&mut self, disk_path: &str, disk_id: &str) -> Result<Vec<u64>> {
        let mut disk = File::open(disk_path)?;
        let total_sectors = get_disk_size(&mut disk)?;

        if self.current_state.blocks.is_empty() {
            self.current_state.source_disk_id = disk_id.to_string();
            self.current_state.total_sectors = total_sectors;
            let all: Vec<u64> = (0..total_sectors).step_by(BLOCK_SIZE as usize).collect();
            self.scan_all_blocks(&mut disk, total_sectors)?;
            self.save_state()?;
            return Ok(all);
        }

        if self.current_state.source_disk_id != disk_id {
            anyhow::bail!("Disk changed! Full clone required");
        }

        let mut changed = Vec::new();
        let mut buffer = vec![0u8; BLOCK_SIZE as usize];
        let mut block_index = 0usize;

        for sector_start in (0..total_sectors).step_by(BLOCK_SIZE as usize) {
            let bytes_to_read =
                (BLOCK_SIZE as usize).min((total_sectors - sector_start) as usize * 512);

            disk.seek(SeekFrom::Start(sector_start * 512))?;
            disk.read_exact(&mut buffer[..bytes_to_read])?;

            let hash = blake3::hash(&buffer[..bytes_to_read]);

            if block_index < self.current_state.blocks.len() {
                if self.current_state.blocks[block_index].hash != *hash.as_bytes() {
                    changed.push(sector_start);
                    self.current_state.blocks[block_index].hash = *hash.as_bytes();
                    self.current_state.blocks[block_index].timestamp = current_time();
                }
            } else {
                changed.push(sector_start);
                self.current_state.blocks.push(BlockHash {
                    start_sector: sector_start,
                    hash: *hash.as_bytes(),
                    timestamp: current_time(),
                });
            }

            block_index += 1;
        }

        if !changed.is_empty() {
            self.save_state()?;
        }
        Ok(changed)
    }

    pub fn find_changed_blocks_since(
        &mut self,
        disk_path: &str,
        disk_id: &str,
        since_timestamp: u64,
    ) -> Result<Vec<u64>> {
        if self.current_state.blocks.is_empty() || self.current_state.source_disk_id != disk_id {
            let all: Vec<u64> = (0..self.current_state.total_sectors)
                .step_by(BLOCK_SIZE as usize)
                .collect();
            return Ok(all);
        }

        let mut changed = Vec::new();
        let mut disk = File::open(disk_path)?;
        let mut buffer = vec![0u8; BLOCK_SIZE as usize];
        let mut block_index = 0usize;

        for sector_start in (0..self.current_state.total_sectors).step_by(BLOCK_SIZE as usize) {
            let bytes_to_read = (BLOCK_SIZE as usize)
                .min((self.current_state.total_sectors - sector_start) as usize * 512);

            disk.seek(SeekFrom::Start(sector_start * 512))?;
            disk.read_exact(&mut buffer[..bytes_to_read])?;

            let hash = blake3::hash(&buffer[..bytes_to_read]);

            if block_index < self.current_state.blocks.len() {
                if self.current_state.blocks[block_index].timestamp >= since_timestamp
                    || self.current_state.blocks[block_index].hash != *hash.as_bytes()
                {
                    changed.push(sector_start);
                    self.current_state.blocks[block_index].hash = *hash.as_bytes();
                    self.current_state.blocks[block_index].timestamp = current_time();
                }
            } else {
                changed.push(sector_start);
                self.current_state.blocks.push(BlockHash {
                    start_sector: sector_start,
                    hash: *hash.as_bytes(),
                    timestamp: current_time(),
                });
            }

            block_index += 1;
        }

        Ok(changed)
    }

    fn scan_all_blocks(&mut self, disk: &mut File, total_sectors: u64) -> Result<()> {
        let mut buffer = vec![0u8; BLOCK_SIZE as usize];

        for sector_start in (0..total_sectors).step_by(BLOCK_SIZE as usize) {
            let bytes_to_read =
                (BLOCK_SIZE as usize).min((total_sectors - sector_start) as usize * 512);

            disk.seek(SeekFrom::Start(sector_start * 512))?;
            disk.read_exact(&mut buffer[..bytes_to_read])?;

            let hash = blake3::hash(&buffer[..bytes_to_read]);

            self.current_state.blocks.push(BlockHash {
                start_sector: sector_start,
                hash: *hash.as_bytes(),
                timestamp: current_time(),
            });
        }

        self.current_state.last_clone_time = current_time();
        Ok(())
    }

    pub fn save_state(&self) -> Result<()> {
        let file = File::create(&self.state_file)?;
        Ok(bincode::serialize_into(file, &self.current_state)?)
    }
}

fn get_disk_size(disk: &mut File) -> Result<u64> {
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::io::AsRawFd;
        let mut size: u64 = 0;
        let ret = unsafe { libc::ioctl(disk.as_raw_fd(), libc::BLKGETSIZE64, &mut size) };
        if ret != 0 {
            anyhow::bail!("ioctl BLKGETSIZE64 failed with error {}", ret);
        }
        Ok(size / 512)
    }

    #[cfg(not(target_os = "linux"))]
    {
        let meta = disk.metadata()?;
        let len = meta.len();
        if len == 0 {
            anyhow::bail!("Could not determine disk size");
        }
        Ok(len / 512)
    }
}

fn current_time() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs()
}
