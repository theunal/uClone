use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(name = "disk_cloner")]
#[command(about = "Ultra-performans disk klonlama aracı")]
pub struct Cli {
    #[command(subcommand)]
    pub command: Commands,
}

#[derive(Subcommand)]
pub enum Commands {
    Backup {
        source: String,
        target: String,
        #[arg(short, long, default_value = "3")]
        compression: u32,
        #[arg(short, long, default_value = "crc32")]
        verify: String,
        #[arg(long, default_value = "sync")]
        io_engine: String,
    },
    Restore {
        source: String,
        target: String,
    },
}
