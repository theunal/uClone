use std::collections::HashSet;
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::Result;
use crossbeam_channel::bounded;
use tokio::sync::Mutex;

use crate::io_engine::aligned_buffer::AlignedBuffer;
use crate::io_engine::ring_buffer::BlockTask;

pub struct DirtyTracker {
    dirty: Arc<Mutex<HashSet<u64>>>,
}

impl DirtyTracker {
    pub fn new() -> Self {
        Self {
            dirty: Arc::new(Mutex::new(HashSet::new())),
        }
    }

    pub async fn mark(&self, block_id: u64) {
        let mut set = self.dirty.lock().await;
        set.insert(block_id);
    }

    pub async fn drain(&self) -> HashSet<u64> {
        let mut set = self.dirty.lock().await;
        std::mem::take(&mut *set)
    }

    pub async fn len(&self) -> usize {
        let set = self.dirty.lock().await;
        set.len()
    }
}

pub struct MigrationEngine {
    source: String,
    target: String,
    tracker: Arc<DirtyTracker>,
}

impl MigrationEngine {
    pub fn new(source: &str, target: &str) -> Self {
        Self {
            source: source.to_string(),
            target: target.to_string(),
            tracker: Arc::new(DirtyTracker::new()),
        }
    }

    pub async fn run(&self) -> Result<()> {
        log::info!("Starting live migration: {} → {}", self.source, self.target);
        log::warn!("Crash-consistent mode: applications may lose in-flight writes");

        let start = Instant::now();

        self.pass1_full_copy().await?;

        self.pass2_iterative_dirty().await?;

        self.pass3_stop_and_copy().await?;

        log::info!(
            "Live migration complete in {:.2}s",
            start.elapsed().as_secs_f64()
        );
        Ok(())
    }

    async fn pass1_full_copy(&self) -> Result<()> {
        log::info!("Pass 1: Full background copy");
        let meta = std::fs::metadata(&self.source)?;
        let disk_size = meta.len();
        let total_blocks = (disk_size + 65535) / 65536;

        let mut source = std::fs::File::open(&self.source)?;
        let mut target = std::fs::File::create(&self.target)?;
        let mut block_id = 0u64;

        let (tx, rx) = bounded::<BlockTask>(1024);
        let tracker = self.tracker.clone();

        let writer = std::thread::spawn(move || {
            use std::io::Write;
            for task in rx {
                let data = &task.buffer.as_slice()[..task.len];
                let _ = target.write_all(data);
            }
        });

        use std::io::{Read, Seek, SeekFrom};
        let mut buffer = AlignedBuffer::new();
        let mut offset = 0u64;

        while offset < disk_size {
            let read_len = (65536u64).min(disk_size - offset) as usize;
            let buf = &mut buffer.as_mut_slice()[..read_len];
            source.seek(SeekFrom::Start(offset))?;
            source.read_exact(buf)?;

            let mut task = BlockTask {
                buffer: AlignedBuffer::new(),
                sector_start: block_id,
                len: read_len,
            };
            task.buffer.as_mut_slice()[..read_len].copy_from_slice(buf);

            if tx.send(task).is_err() {
                break;
            }

            tracker.mark(block_id).await;
            block_id += 1;
            offset += read_len as u64;
        }

        drop(tx);
        writer.join().unwrap();

        log::info!("Pass 1 complete: {} blocks copied", total_blocks);
        Ok(())
    }

    async fn pass2_iterative_dirty(&self) -> Result<()> {
        log::info!("Pass 2: Iterative dirty block copy");

        for iteration in 1..=5 {
            let dirty = self.tracker.drain().await;
            if dirty.is_empty() {
                log::info!("No dirty blocks, skipping remaining iterations");
                return Ok(());
            }

            log::info!(
                "Iteration {}: copying {} dirty blocks",
                iteration,
                dirty.len()
            );

            let mut source = std::fs::File::open(&self.source)?;
            let mut target = std::fs::File::options().write(true).open(&self.target)?;

            for &block_id in &dirty {
                let offset = block_id * 65536;
                let mut buffer = AlignedBuffer::new();
                let buf = &mut buffer.as_mut_slice();

                use std::io::{Read, Seek, SeekFrom};
                source.seek(SeekFrom::Start(offset))?;
                source.read_exact(buf)?;
                target.seek(SeekFrom::Start(offset))?;
                use std::io::Write;
                target.write_all(buf)?;
            }

            tokio::time::sleep(Duration::from_secs(5)).await;

            if self.tracker.len().await < 100 {
                log::info!("Dirty set small enough, moving to stop-and-copy");
                break;
            }
        }

        Ok(())
    }

    async fn pass3_stop_and_copy(&self) -> Result<()> {
        log::info!("Pass 3: Stop-and-copy (downtime starts now)");
        let stop_start = Instant::now();

        let final_dirty = self.tracker.drain().await;
        log::info!("Final copy: {} dirty blocks", final_dirty.len());

        let mut source = std::fs::File::open(&self.source)?;
        let mut target = std::fs::File::options().write(true).open(&self.target)?;

        for &block_id in &final_dirty {
            let offset = block_id * 65536;
            let mut buffer = AlignedBuffer::new();
            let buf = &mut buffer.as_mut_slice();

            use std::io::{Read, Seek, SeekFrom};
            source.seek(SeekFrom::Start(offset))?;
            source.read_exact(buf)?;
            target.seek(SeekFrom::Start(offset))?;
            use std::io::Write;
            target.write_all(buf)?;
        }

        target.sync_all()?;

        let downtime = stop_start.elapsed();
        log::info!(
            "Stop-and-copy complete: {:.3}s downtime",
            downtime.as_secs_f64()
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_dirty_tracker_new() {
        let tracker = DirtyTracker::new();
        let rt = tokio::runtime::Runtime::new().unwrap();
        assert_eq!(rt.block_on(tracker.len()), 0);
    }

    #[test]
    fn test_dirty_tracker_mark_and_drain() {
        let tracker = DirtyTracker::new();
        let rt = tokio::runtime::Runtime::new().unwrap();
        rt.block_on(async {
            tracker.mark(1).await;
            tracker.mark(2).await;
            tracker.mark(3).await;
            assert_eq!(tracker.len().await, 3);

            let drained = tracker.drain().await;
            assert_eq!(drained.len(), 3);
            assert!(drained.contains(&1));
            assert!(drained.contains(&2));
            assert!(drained.contains(&3));

            assert_eq!(tracker.len().await, 0);
        });
    }

    #[test]
    fn test_dirty_tracker_dedup() {
        let tracker = DirtyTracker::new();
        let rt = tokio::runtime::Runtime::new().unwrap();
        rt.block_on(async {
            tracker.mark(5).await;
            tracker.mark(5).await;
            tracker.mark(5).await;
            assert_eq!(tracker.len().await, 1);
        });
    }

    #[test]
    fn test_migration_engine_new() {
        let engine = MigrationEngine::new("/dev/sda", "/dev/sdb");
        assert_eq!(engine.source, "/dev/sda");
        assert_eq!(engine.target, "/dev/sdb");
    }

    #[test]
    fn test_dirty_tracker_empty_drain() {
        let tracker = DirtyTracker::new();
        let rt = tokio::runtime::Runtime::new().unwrap();
        rt.block_on(async {
            let drained = tracker.drain().await;
            assert!(drained.is_empty());
        });
    }
}
