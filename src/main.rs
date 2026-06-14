use std::path::Path;

use anyhow::Result;
use clap::Parser;

use uclone::benchmark::run_benchmark;
use uclone::cli::{Cli, Commands};
use uclone::crypto::CryptoVerifyMode;
use uclone::io_engine::async_writer::VerifyMode;
use uclone::io_engine::encrypted_reader::EncryptedReader;
use uclone::io_engine::encrypted_writer::EncryptedWriter;
use uclone::io_engine::ring_buffer::BlockTask;
use uclone::io_engine::AlignedBuffer;
use uclone::live_migration::MigrationEngine;
use uclone::network::streaming_client::StreamingClient;
use uclone::network::streaming_server::StreamingServer;
use uclone::pipeline::clone_engine::{CloneConfig, CloneEngine};
use uclone::pipeline::verify_engine::VerifyEngine;

fn parse_verify_mode(s: &str) -> Result<VerifyMode> {
    match s {
        "none" => Ok(VerifyMode::None),
        "crc32" => Ok(VerifyMode::Crc32),
        "blake3" => Ok(VerifyMode::Blake3),
        _ => anyhow::bail!("Invalid verify mode '{}'. Use: none, crc32, blake3", s),
    }
}

fn parse_crypto_verify(s: &str) -> Result<CryptoVerifyMode> {
    match s {
        "none" => Ok(CryptoVerifyMode::None),
        "blake3" => Ok(CryptoVerifyMode::Blake3),
        _ => anyhow::bail!("Invalid crypto verify mode '{}'. Use: none, blake3", s),
    }
}

fn bytes_to_gb(bytes: u64) -> String {
    format!("{:.2} GB", bytes as f64 / (1024.0 * 1024.0 * 1024.0))
}

#[tokio::main]
async fn main() -> Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    let cli = Cli::parse();

    match cli.command {
        Commands::Backup {
            source,
            target,
            compression,
            verify,
            incremental,
            io_parallelism,
            ..
        } => {
            log::info!("Starting backup: {} → {}", source, target);
            if !Path::new(&source).exists() {
                anyhow::bail!("Source does not exist: {}", source);
            }
            let verify_mode = parse_verify_mode(&verify)?;

            let inc_file = if incremental {
                Some(format!("{}.state", target))
            } else {
                None
            };

            let compression_level = if compression == 0 { None } else { Some(compression as i32) };

            let config = CloneConfig {
                source_disk: source,
                target_path: target,
                compression_level,
                verify_mode,
                incremental_state_file: inc_file,
                num_workers: std::thread::available_parallelism()
                    .map(|n| n.get())
                    .unwrap_or(4),
                buffer_size_mb: 256,
                io_parallelism,
            };

            let engine = CloneEngine::new(config);
            let stats = engine.run().await?;

            println!("\n=== Backup Complete ===");
            println!("  Total size:  {}", bytes_to_gb(stats.total_bytes));
            println!("  Duration:    {:.2}s", stats.elapsed_secs);
            println!("  Speed:       {:.2} MB/s", stats.speed_mbps);
            println!("  Changed:     {} blocks", stats.changed_blocks_count);
            println!(
                "  Verified:    {} (failures: {})",
                stats.verified_blocks, stats.verify_failures
            );
        }

        Commands::Restore {
            source,
            target,
            password,
            resize,
            total_size,
        } => {
            log::info!("Starting restore: {} → {}", source, target);

            if let Some(pw) = password {
                let mut reader = EncryptedReader::open(&source, &pw)?;
                let mut file = tokio::fs::File::create(&target).await?;
                use tokio::io::AsyncWriteExt;
                loop {
                    match reader.read_and_verify_block()? {
                        Some(data) => {
                            file.write_all(&data).await?;
                        }
                        None => break,
                    }
                }
                file.flush().await?;
                println!("\n=== Encrypted Restore Complete ===");
                println!("  Blocks: {}", reader.total_blocks);
            } else {
                let total = match total_size {
                    Some(s) => s,
                    None => std::fs::metadata(&source)?.len(),
                };

                let config = uclone::pipeline::RestoreConfig {
                    source_path: source,
                    dest_path: target,
                    num_workers: std::thread::available_parallelism()
                        .map(|n| n.get())
                        .unwrap_or(4),
                    show_progress: true,
                    total_size: total,
                };

                if resize {
                    log::info!("Dynamic resize enabled");
                }

                uclone::pipeline::run_restore(config).await?;
                println!("\n=== Restore Complete ===");
            }
        }

        Commands::Analyze { disk } => {
            log::info!("Analyzing disk: {}", disk);
            if !Path::new(&disk).exists() {
                anyhow::bail!("Disk does not exist: {}", disk);
            }
            let parts = uclone::block_analyzer::scan_partitions(&disk)?;
            println!("Found {} partition(s)", parts.len());
            for p in &parts {
                println!(
                    "  Partition {}: type={:?}, fs={:?}, LBA {} → {}, size={}",
                    p.index,
                    p.partition_type,
                    p.fs_type,
                    p.start_lba,
                    p.end_lba,
                    bytes_to_gb(p.size_bytes)
                );
            }
        }

        Commands::Verify {
            backup_file,
            verify,
            password,
        } => {
            log::info!("Verifying backup: {}", backup_file);
            if !Path::new(&backup_file).exists() {
                anyhow::bail!("Backup file does not exist: {}", backup_file);
            }

            if let Some(pw) = password {
                let mut reader = EncryptedReader::open(&backup_file, &pw)?;
                let ok = reader.verify_all()?;
                println!("\n=== Encrypted Verify Report ===");
                println!("  Total blocks: {}", reader.total_blocks);
                println!("  OK:           {}", reader.verify_ok);
                println!(
                    "  Status:       {}",
                    if ok { "✅ All verified" } else { "❌ Failed" }
                );
            } else {
                let verify_mode = parse_verify_mode(&verify)?;
                let engine = VerifyEngine::new(&backup_file, verify_mode);
                let report = engine.run()?;

                println!("\n=== Verify Report ===");
                println!("  Verify mode:  {:?}", report.verify_mode);
                println!("  Total blocks: {}", report.total_blocks);
                println!("  OK:           {}", report.ok_blocks);
                println!("  Corrupt:      {}", report.corrupt_blocks);
                if let Some(off) = report.first_error_offset {
                    println!("  First error:  offset {}", off);
                }
                if report.corrupt_blocks == 0 {
                    println!("  Status:       ✅ All blocks verified successfully");
                } else {
                    println!(
                        "  Status:       ❌ {} blocks corrupted!",
                        report.corrupt_blocks
                    );
                }
            }
        }

        Commands::Benchmark { disk, duration } => {
            log::info!("Benchmarking disk: {} ({}s)", disk, duration);
            if !Path::new(&disk).exists() {
                anyhow::bail!("Disk does not exist: {}", disk);
            }
            let result = run_benchmark(&disk, duration)?;

            println!("\n=== Benchmark Results ===");
            println!("  Device:           {}", disk);
            println!(
                "  Disk size:        {}",
                bytes_to_gb(result.total_size_bytes)
            );
            println!("  Sequential read:  {:.2} MB/s", result.seq_read_mbps);
            println!("  Random read:      {:.0} IOPS", result.rand_read_iops);
            println!("  Random latency:   {:.3} ms", result.rand_read_latency_ms);
        }

        Commands::Server {
            addr,
            source,
            max_clients,
        } => {
            log::info!("Starting server on {} (source: {})", addr, source);
            if !Path::new(&source).exists() {
                anyhow::bail!("Source does not exist: {}", source);
            }
            let server = StreamingServer::new(&addr, max_clients);
            server.start(&source).await?;
        }

        Commands::Client {
            server,
            target,
            incremental,
        } => {
            log::info!("Connecting to server: {} → {}", server, target);
            let client = StreamingClient::new(&server);
            client.clone_to_disk(&target, incremental).await?;
        }

        Commands::EncryptedBackup {
            source,
            target,
            password,
            crypto_verify,
            ..
        } => {
            log::info!("Starting encrypted backup: {} → {}", source, target);
            if !Path::new(&source).exists() {
                anyhow::bail!("Source does not exist: {}", source);
            }

            let crypto_verify = parse_crypto_verify(&crypto_verify)?;

            let meta = std::fs::metadata(&source)?;
            let disk_size = meta.len();
            let _total_blocks = (disk_size + 65535) / 65536;

            let mut writer = EncryptedWriter::new(&target, &password, crypto_verify).await?;
            let mut file = std::fs::File::open(&source)?;

            use std::io::{Read, Seek, SeekFrom};
            let mut offset = 0u64;
            while offset < disk_size {
                let read_len = (65536u64).min(disk_size - offset) as usize;
                let mut buffer = AlignedBuffer::new();
                let buf = &mut buffer.as_mut_slice()[..read_len];
                file.seek(SeekFrom::Start(offset))?;
                file.read_exact(buf)?;

                let task = BlockTask {
                    buffer,
                    sector_start: offset / 512,
                    len: read_len,
                };
                writer.write_block(&task).await?;
                offset += read_len as u64;
            }

            writer.flush().await?;
            let total = writer.total_written_bytes();
            println!("\n=== Encrypted Backup Complete ===");
            println!("  Total data: {}", bytes_to_gb(total));
        }

        Commands::LiveMigrate { source, target } => {
            log::info!("Starting live migration: {} → {}", source, target);
            if !Path::new(&source).exists() {
                anyhow::bail!("Source does not exist: {}", source);
            }
            let engine = MigrationEngine::new(&source, &target);
            engine.run().await?;
            println!("\n=== Live Migration Complete ===");
        }
    }

    Ok(())
}
