use anyhow::Result;

#[cfg(not(test))]
use crate::io_engine::ring_buffer::BlockTask;
#[cfg(test)]
use crate::io_engine::ring_buffer::BlockTask;

use std::fs::File;
use std::io::Write;

pub struct SyncWriter {
    file: File,
}

impl SyncWriter {
    pub fn open(path: &str) -> Result<Self> {
        Ok(Self {
            file: File::create(path)?,
        })
    }

    pub fn write_block(&mut self, task: &BlockTask) -> Result<()> {
        let data = &task.buffer.as_slice()[..task.len];
        self.file.write_all(data)?;
        Ok(())
    }

    pub fn flush(&mut self) -> Result<()> {
        self.file.flush()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::io_engine::aligned_buffer::AlignedBuffer;

    fn make_task(data: &[u8], sector: u64) -> BlockTask {
        let mut buf = AlignedBuffer::new();
        buf.as_mut_slice()[..data.len()].copy_from_slice(data);
        BlockTask {
            buffer: buf,
            sector_start: sector,
            len: data.len(),
        }
    }

    #[test]
    fn test_sync_writer_writes_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test_out.img");

        let mut writer = SyncWriter::open(path.to_str().unwrap()).unwrap();
        let task = make_task(&[0xAA, 0xBB, 0xCC, 0xDD], 0);
        writer.write_block(&task).unwrap();
        writer.flush().unwrap();
        drop(writer);

        let content = std::fs::read(&path).unwrap();
        assert_eq!(&content[..4], &[0xAA, 0xBB, 0xCC, 0xDD]);
    }

    #[test]
    fn test_sync_writer_multiple_blocks() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("multi.img");
        let mut writer = SyncWriter::open(path.to_str().unwrap()).unwrap();

        for i in 0..3 {
            let data = vec![i as u8; 4096];
            let task = make_task(&data, i);
            writer.write_block(&task).unwrap();
        }
        writer.flush().unwrap();
        drop(writer);

        let content = std::fs::read(&path).unwrap();
        assert_eq!(content.len(), 4096 * 3);
        assert_eq!(&content[0..4096], &[0u8; 4096]);
        assert_eq!(&content[4096..8192], &[1u8; 4096]);
        assert_eq!(&content[8192..12288], &[2u8; 4096]);
    }
}
