#[cfg(not(test))]
use crate::io_engine::aligned_buffer::{AlignedBuffer, BLOCK_SIZE};
#[cfg(test)]
use crate::io_engine::aligned_buffer::{AlignedBuffer, BLOCK_SIZE};

use crate::io_engine::ring_buffer::BlockTask;
use anyhow::Result;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use crossbeam_channel::Sender;

pub struct SyncDiskReader {
    file: File,
}

impl SyncDiskReader {
    pub fn open(path: &str) -> Result<Self> {
        Ok(Self {
            file: File::open(path)?,
        })
    }

    pub fn read_loop(&mut self, ring_tx: Sender<BlockTask>, total_sectors: u64) -> Result<()> {
        let mut offset = 0u64;
        while offset < total_sectors * 512 {
            let mut buffer = AlignedBuffer::new();
            let _read_len = BLOCK_SIZE.min((total_sectors * 512 - offset) as usize);
            self.file.seek(SeekFrom::Start(offset))?;
            let n = self.file.read(buffer.as_mut_slice())?;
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::io_engine::ring_buffer::IoRing;
    use std::io::Write;

    #[test]
    fn test_sync_reader_reads_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test_disk.img");
        let mut file = std::fs::File::create(&path).unwrap();
        let content = vec![0xFFu8; 65536 * 2];
        file.write_all(&content).unwrap();
        drop(file);

        let mut reader = SyncDiskReader::open(path.to_str().unwrap()).unwrap();
        let ring = IoRing::new(4);
        let tx = ring.sender();
        let rx = ring.receiver();

        let handle = std::thread::spawn(move || {
            reader.read_loop(tx, 256).unwrap();
        });

        let mut count = 0;
        while let Ok(task) = rx.recv() {
            assert_eq!(task.len, 65536);
            assert_eq!(&task.buffer.as_slice()[..4], &[0xFFu8; 4]);
            count += 1;
            if count == 2 {
                break;
            }
        }
        handle.join().unwrap();
    }
}
