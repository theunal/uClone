pub mod dynamic_resize;
pub mod ext4_allocator;
pub mod ntfs_allocator;
pub mod partition_scanner;
pub mod smart_iterator;

pub use dynamic_resize::{DynamicResizer, ResizedPartition};
pub use partition_scanner::{scan_partitions, FileSystemType, PartitionInfo, PartitionScheme};
pub use smart_iterator::SmartBlockIterator;

// Keep old names for backward compat with main.rs
pub use partition_scanner::PartitionScheme as OldPartitionScheme;
