#[cfg(target_os = "linux")]
use crate::io_engine::aligned_buffer::{AlignedBuffer, BLOCK_SIZE};
#[cfg(target_os = "linux")]
use crate::io_engine::ring_buffer::BlockTask;
#[cfg(target_os = "linux")]
use anyhow::Result;
#[cfg(target_os = "linux")]
use std::fs::File;
#[cfg(target_os = "linux")]
use std::io::{Read, Seek, SeekFrom};
#[cfg(target_os = "linux")]
use crossbeam_channel::Sender;
#[cfg(target_os = "linux")]
use crate::platform::io_engine::open_direct;

#[cfg(target_os = "linux")]
pub struct DirectDiskReader {
    file: File,
}

#[cfg(target_os = "linux")]
impl DirectDiskReader {
    pub fn open(path: &str) -> Result<Self> {
        let file = open_direct(path)?;
        Ok(Self { file })
    }

    pub fn read_loop(&mut self, ring_tx: Sender<BlockTask>, total_sectors: u64) -> Result<()> {
        let mut offset = 0u64;
        let mut buffer = AlignedBuffer::new();
        while offset < total_sectors * 512 {
            let read_len = BLOCK_SIZE.min((total_sectors * 512 - offset) as usize);
            self.file.seek(SeekFrom::Start(offset))?;
            let n = self.file.read(&mut buffer.as_mut_slice()[..read_len])?;
            if n == 0 { break; }
            let task = BlockTask {
                buffer,
                sector_start: offset / 512,
                len: n,
            };
            ring_tx.send(task)?;
            offset += n as u64;
            buffer = AlignedBuffer::new();
        }
        Ok(())
    }
}
