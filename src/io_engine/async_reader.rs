use anyhow::Result;
use crossbeam_channel::Sender;
use tokio::sync::Semaphore;

use super::aligned_buffer::AlignedBuffer;
use super::ring_buffer::BlockTask;
use crate::io_engine::BLOCK_SIZE;

pub struct AsyncDiskReader {
    path: String,
}

impl AsyncDiskReader {
    pub fn open(path: &str) -> Result<Self> {
        Ok(Self {
            path: path.to_string(),
        })
    }

    pub async fn read_loop(
        &self,
        ring_tx: Sender<BlockTask>,
        only_blocks: Vec<u64>,
        parallelism: usize,
    ) -> Result<()> {
        let total_sectors = get_disk_size(&self.path)?;

        let blocks_to_read: Vec<u64> = if only_blocks.is_empty() {
            (0..total_sectors).step_by(BLOCK_SIZE).collect()
        } else {
            only_blocks
        };

        let semaphore = std::sync::Arc::new(Semaphore::new(parallelism));
        let mut handles = Vec::with_capacity(blocks_to_read.len());

        for sector_start in blocks_to_read {
            let permit = semaphore
                .clone()
                .acquire_owned()
                .await
                .map_err(|_| anyhow::anyhow!("Semaphore closed"))?;
            let path = self.path.clone();
            let tx = ring_tx.clone();

            let handle = tokio::task::spawn_blocking(move || -> Result<()> {
                let mut file = std::fs::File::open(&path)?;
                let offset = sector_start as u64 * 512;
                let available = total_sectors.saturating_sub(sector_start as u64) * 512;
                let read_len = (BLOCK_SIZE as u64).min(available) as usize;

                let mut buffer = AlignedBuffer::new();
                let buf_slice = &mut buffer.as_mut_slice()[..read_len];

                use std::io::{Read, Seek, SeekFrom};
                file.seek(SeekFrom::Start(offset))?;
                file.read_exact(buf_slice)?;

                let task = BlockTask {
                    buffer,
                    sector_start: sector_start as u64,
                    len: read_len,
                };

                tx.send(task)
                    .map_err(|_| anyhow::anyhow!("Ring buffer send failed"))?;

                drop(permit);
                Ok(())
            });

            handles.push(handle);
        }

        for handle in handles {
            handle.await??;
        }

        Ok(())
    }
}

fn get_disk_size(path: &str) -> Result<u64> {
    #[cfg(target_os = "linux")]
    {
        use std::fs::File;
        use std::os::unix::io::AsRawFd;
        let file = File::open(path)?;
        let mut size: u64 = 0;
        let ret = unsafe { libc::ioctl(file.as_raw_fd(), libc::BLKGETSIZE64, &mut size) };
        if ret != 0 {
            anyhow::bail!("ioctl BLKGETSIZE64 failed with error {}", ret);
        }
        Ok(size / 512)
    }

    #[cfg(not(target_os = "linux"))]
    {
        let meta = std::fs::metadata(path)?;
        let len = meta.len();
        if len == 0 {
            anyhow::bail!("Could not determine disk size from metadata");
        }
        Ok(len / 512)
    }
}
