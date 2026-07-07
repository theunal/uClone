pub mod compression_config;
pub mod zstd_parallel;
pub mod zstd_bulk;

pub use compression_config::CompressionMode;
pub use zstd_parallel::start_compression_workers;
pub use zstd_bulk::compress_block;
