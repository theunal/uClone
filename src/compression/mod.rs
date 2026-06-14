pub mod compression_config;
pub mod zstd_parallel;

pub use compression_config::CompressionMode;
pub use zstd_parallel::{compress_block, start_compression_workers};
