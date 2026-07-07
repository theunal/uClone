mod cli;
mod pipeline;
mod io_engine;
mod block_analyzer;
mod compression;
mod crypto;
mod network;
mod incremental;
mod live_migration;
mod platform;

use clap::Parser;
use cli::{Cli, Commands};
use pipeline::clone_engine::{CloneEngine, CloneConfig};
use platform::io_engine::IoEngine;

fn parse_verify_mode(s: &str) -> anyhow::Result<pipeline::clone_engine::VerifyMode> {
    match s {
        "none" => Ok(pipeline::clone_engine::VerifyMode::None),
        "crc32" => Ok(pipeline::clone_engine::VerifyMode::Crc32),
        "blake3" => Ok(pipeline::clone_engine::VerifyMode::Blake3),
        _ => anyhow::bail!("Geçersiz verify modu"),
    }
}

fn main() -> anyhow::Result<()> {
    env_logger::init();
    let cli = Cli::parse();

    match cli.command {
        Commands::Backup { source, target, compression, verify, io_engine } => {
            let verify_mode = parse_verify_mode(&verify)?;
            let io_engine = match io_engine.as_str() {
                "sync" => IoEngine::Sync,
                "direct" => IoEngine::Direct,
                "tokio" => IoEngine::Tokio,
                _ => IoEngine::default(),
            };
            let config = CloneConfig {
                source_disk: source,
                target_path: target,
                compression_level: if compression == 0 { None } else { Some(compression as i32) },
                verify_mode,
                io_engine,
                incremental_state_file: None,
                num_workers: std::thread::available_parallelism()
                    .map(|n| n.get())
                    .unwrap_or(4),
                buffer_size_mb: 256,
            };
            let engine = CloneEngine::new(config);
            let stats = engine.run()?;
            println!("Backup tamamlandı!");
            println!("Hız: {:.2} MB/s", stats.speed_mbps);
            println!("Süre: {:.2} saniye", stats.elapsed.as_secs_f64());
        }
        _ => println!("Diğer komutlar henüz implemente edilmedi"),
    }
    Ok(())
}
