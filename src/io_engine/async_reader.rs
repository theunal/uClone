use crate::io_engine::aligned_buffer::{AlignedBuffer, BLOCK_SIZE};
use crate::io_engine::ring_buffer::BlockTask;
use anyhow::Result;
use tokio::fs::File;
use tokio::io::AsyncReadExt;
use crossbeam_channel::Sender;

pub struct AsyncDiskReader {
    file: File,
}

impl AsyncDiskReader {
    pub async fn open(path: &str) -> Result<Self> {
        Ok(Self {
            file: File::open(path).await?,
        })
    }

    pub async fn read_loop(&mut self, ring_tx: Sender<BlockTask>, total_sectors: u64) -> Result<()> {
        let mut offset = 0u64;
        while offset < total_sectors * 512 {
            let mut buffer = AlignedBuffer::new();
            let read_len = BLOCK_SIZE.min((total_sectors * 512 - offset) as usize);
            let n = self.file.read(&mut buffer.as_mut_slice()[..read_len]).await?;
            if n == 0 { break; }
            let task = BlockTask {
                buffer,
                sector_start: offset / 512,
                len: n,
            };
            ring_tx.send(task)?;
            offset += n as u64;
        }
        Ok(())
    }
}
