use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(name = "uClone")]
#[command(about = "Ultra-performance disk cloning tool", long_about = None)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Commands,
}

#[derive(Subcommand)]
pub enum Commands {
    #[command(about = "Create a disk image")]
    Backup {
        source: String,
        target: String,

        #[arg(
            short,
            long,
            default_value = "3",
            help = "Compression level (1-22, 0 = none)"
        )]
        compression: u32,

        #[arg(
            long,
            default_value = "crc32",
            help = "Verify mode: none, crc32, blake3"
        )]
        verify: String,

        #[arg(short, long, help = "Enable incremental backup")]
        incremental: bool,

        #[arg(long, default_value = "32", help = "Max concurrent I/O operations")]
        io_parallelism: usize,

        #[arg(long, help = "Enable smart block analysis (NTFS/ext4 only)")]
        smart: bool,

        #[arg(short, long, help = "Show progress bar")]
        progress: bool,
    },

    #[command(about = "Restore a disk image to a device")]
    Restore {
        source: String,
        target: String,

        #[arg(long, help = "Password for encrypted backup")]
        password: Option<String>,

        #[arg(long, help = "Enable dynamic resizing for smaller target")]
        resize: bool,

        #[arg(long, help = "Total size in bytes for progress estimation")]
        total_size: Option<u64>,
    },

    #[command(about = "Analyze disk partition table")]
    Analyze { disk: String },

    #[command(about = "Verify backup file integrity")]
    Verify {
        backup_file: String,

        #[arg(long, default_value = "crc32", help = "Verify mode: crc32, blake3")]
        verify: String,

        #[arg(long, help = "Password for encrypted backup")]
        password: Option<String>,
    },

    #[command(about = "Benchmark disk sequential and random read performance")]
    Benchmark {
        disk: String,

        #[arg(long, default_value = "30", help = "Test duration in seconds")]
        duration: u64,
    },

    #[command(about = "Start network streaming server")]
    Server {
        #[arg(short, long, default_value = "0.0.0.0:9999")]
        addr: String,

        source: String,

        #[arg(long, default_value = "5", help = "Max concurrent clients")]
        max_clients: usize,
    },

    #[command(about = "Connect to network streaming server and clone disk")]
    Client {
        #[arg(short, long)]
        server: String,

        target: String,

        #[arg(long, help = "Incremental clone")]
        incremental: bool,
    },

    #[command(about = "Create an encrypted disk image (AES-256-GCM)")]
    EncryptedBackup {
        source: String,
        target: String,

        #[arg(short, long)]
        password: String,

        #[arg(short, long, default_value = "3", help = "Compression level")]
        compression: u32,

        #[arg(long, default_value = "none", help = "Crypto verify mode: none, blake3")]
        crypto_verify: String,
    },

    #[command(about = "Live migrate a disk with minimal downtime (crash-consistent)")]
    LiveMigrate { source: String, target: String },
}
