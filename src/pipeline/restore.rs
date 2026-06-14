use anyhow::Result;
use crossbeam_channel::unbounded;
use indicatif::{ProgressBar, ProgressStyle};

use crate::compression::zstd_parallel::start_decompression_workers;
use crate::reader::PlatformReader;
use crate::writer::PlatformWriter;

pub struct RestoreConfig {
    pub source_path: String,
    pub dest_path: String,
    pub num_workers: usize,
    pub show_progress: bool,
    pub total_size: u64,
}

pub async fn run_restore(config: RestoreConfig) -> Result<()> {
    let (compressed_tx, compressed_rx) = unbounded();
    let (decompressed_tx, decompressed_rx) = unbounded();
    let dest = config.dest_path.clone();
    let src = config.source_path.clone();

    let num_workers = if config.num_workers == 0 {
        std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4)
    } else {
        config.num_workers
    };

    let decompression_handles =
        start_decompression_workers(compressed_rx, decompressed_tx, num_workers);

    let progress_bar = if config.show_progress {
        let pb = ProgressBar::new(config.total_size);
        pb.set_style(
            ProgressStyle::default_bar()
                .template("[{elapsed_precise}] [{bar:40.green/blue}] {bytes}/{total_bytes} ({bytes_per_sec}, {eta})")?
                .progress_chars("#>-"),
        );
        Some(pb)
    } else {
        None
    };

    let writer_dest = dest.clone();
    let writer_handle = tokio::task::spawn(async move {
        let mut writer = PlatformWriter::open(&writer_dest).await?;
        for data in decompressed_rx {
            writer.write_all(&data).await?;
        }
        writer.flush().await?;
        Ok::<_, anyhow::Error>(())
    });

    let pb_in_reader = progress_bar.clone();
    let reader_handle = tokio::task::spawn(async move {
        let mut reader = PlatformReader::open(&src).await?;
        let mut buf = vec![0u8; 65536];

        loop {
            let n = reader.read(&mut buf).await?;
            if n == 0 {
                break;
            }
            let data = buf[..n].to_vec();
            if compressed_tx.send(data).is_err() {
                break;
            }
            if let Some(ref pb) = pb_in_reader {
                pb.inc(n as u64);
            }
        }

        drop(compressed_tx);
        Ok::<_, anyhow::Error>(())
    });

    reader_handle.await??;
    writer_handle.await??;

    for handle in decompression_handles {
        handle.join().unwrap();
    }

    if let Some(ref pb) = progress_bar {
        pb.finish_with_message("Restore complete");
    }

    log::info!("Restore completed successfully: {}", dest);
    Ok(())
}
