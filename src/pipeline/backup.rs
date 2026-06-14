use anyhow::Result;
use crossbeam_channel::unbounded;
use indicatif::{ProgressBar, ProgressStyle};

use crate::block_analyzer::smart_iterator::SmartBlockIterator;
use crate::compression::zstd_parallel::start_compression_workers;
use crate::io_engine::aligned_buffer::BLOCK_SIZE;
use crate::io_engine::ring_buffer::BlockTask;
use crate::writer::PlatformWriter;

pub struct BackupConfig {
    pub source_path: String,
    pub dest_path: String,
    pub compression_level: i32,
    pub num_workers: usize,
    pub ring_buffer_capacity: usize,
    pub show_progress: bool,
    pub total_sectors: u64,
    pub smart_scan: bool,
}

pub async fn run_backup(config: BackupConfig) -> Result<()> {
    let ring = crate::io_engine::IoRing::new(config.ring_buffer_capacity);
    let (compressed_tx, compressed_rx) = unbounded();
    let dest = config.dest_path.clone();
    let src = config.source_path.clone();

    let num_workers = if config.num_workers == 0 {
        std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4)
    } else {
        config.num_workers
    };

    let compression_handles = start_compression_workers(
        ring.receiver(),
        compressed_tx,
        num_workers,
        config.compression_level,
    );

    let total_size = if config.smart_scan {
        let iterator = SmartBlockIterator::new(&src, BLOCK_SIZE as u64)?;
        let total = iterator.total_allocated_bytes();
        log::info!(
            "Smart scan: {} allocated bytes out of {} total ({:.1}%)",
            total,
            config.total_sectors * 512,
            (total as f64 / (config.total_sectors * 512) as f64) * 100.0
        );
        total
    } else {
        config.total_sectors * 512
    };

    let progress_bar = if config.show_progress {
        let pb = ProgressBar::new(total_size);
        pb.set_style(
            ProgressStyle::default_bar()
                .template("[{elapsed_precise}] [{bar:40.cyan/blue}] {bytes}/{total_bytes} ({bytes_per_sec}, {eta})")?
                .progress_chars("#>-"),
        );
        Some(pb)
    } else {
        None
    };

    let writer_dest = dest.clone();
    let writer_handle = tokio::task::spawn(async move {
        let mut writer = PlatformWriter::open(&writer_dest).await?;
        for compressed_data in compressed_rx {
            writer.write_all(&compressed_data).await?;
        }
        writer.flush().await?;
        Ok::<_, anyhow::Error>(())
    });

    let pb_in_reader = progress_bar.clone();
    let reader_handle = tokio::task::spawn(async move {
        if config.smart_scan {
            let mut iterator = SmartBlockIterator::new(&src, BLOCK_SIZE as u64)?;

            loop {
                match iterator.read_next_block().await? {
                    Some((sector_start, data)) => {
                        let len = data.len();
                        let mut buffer = crate::io_engine::AlignedBuffer::new();
                        buffer.as_mut_slice()[..len].copy_from_slice(&data);

                        let task = BlockTask {
                            buffer,
                            sector_start,
                            len,
                        };

                        let mut task = task;
                        loop {
                            match ring.push(task) {
                                Ok(()) => break,
                                Err(t) => {
                                    task = t;
                                    tokio::task::yield_now().await;
                                }
                            }
                        }

                        if let Some(ref pb) = pb_in_reader {
                            pb.inc(len as u64);
                        }
                    }
                    None => break,
                }
            }
        } else {
            let mut reader = crate::reader::PlatformReader::open(&src).await?;
            let mut offset: u64 = 0;
            let sector_size: u64 = 512;
            let mut sector_count: u64 = 0;

            while sector_count < config.total_sectors {
                let mut buffer = crate::io_engine::AlignedBuffer::new();
                let to_read = (BLOCK_SIZE as u64)
                    .min((config.total_sectors - sector_count) * sector_size)
                    as usize;
                let buf_slice = &mut buffer.as_mut_slice()[..to_read];
                let n = reader.read_at(buf_slice, offset).await?;

                if n == 0 {
                    break;
                }

                let task = BlockTask {
                    buffer,
                    sector_start: sector_count,
                    len: n,
                };

                let mut task = task;
                loop {
                    match ring.push(task) {
                        Ok(()) => break,
                        Err(t) => {
                            task = t;
                            tokio::task::yield_now().await;
                        }
                    }
                }

                offset += n as u64;
                sector_count += (n as u64) / sector_size;

                if let Some(ref pb) = pb_in_reader {
                    pb.inc(n as u64);
                }
            }
        }

        drop(ring);
        Ok::<_, anyhow::Error>(())
    });

    reader_handle.await??;
    writer_handle.await??;

    for handle in compression_handles {
        handle.join().unwrap();
    }

    if let Some(ref pb) = progress_bar {
        pb.finish_with_message("Backup complete");
    }

    log::info!("Backup completed successfully: {}", dest);
    Ok(())
}
