# AGENTS.md

## Project Overview

uClone is a high-performance cross-platform disk cloning tool written in Rust. It supports backup, restore, verify, benchmark, and analyze operations on raw disk devices.

## Build & Run

```bash
cargo build --release
cargo run -- backup /dev/sda backup.img --progress
cargo run -- restore backup.img /dev/sdb
cargo run -- verify backup.img --verify blake3
cargo run -- analyze /dev/sda
cargo run -- benchmark /dev/sda --duration 30
```

**Requires elevated privileges** (root on Linux, Administrator on Windows) for raw disk operations.

## Architecture

- **Entry point**: `src/main.rs` (CLI dispatch), `src/lib.rs` (library exports)
- **Pipeline**: `src/pipeline/` contains backup, restore, clone_engine, verify_engine
- **I/O Engine**: `src/io_engine/` — AlignedBuffer (64KB blocks, 4096-byte alignment), IoRing (crossbeam bounded channel), async reader/writer
- **Compression**: `src/compression/` — zstd parallel workers via `spawn_blocking` threads
- **Block Analyzer**: `src/block_analyzer/` — partition scanning (MBR/GPT), NTFS/ext4 allocation tracking, smart block iteration
- **Platform**: `src/platform/` — raw disk access (Windows: `windows-drives` crate, Linux: `tokio-uring`)
- **Incremental**: `src/incremental/` — change tracking via blake3 block hashes

## File Format

Custom binary format with 32-byte header:
- Magic: `UCLN` (4 bytes)
- Version: u32 LE
- Verify mode: u32 LE (0=None, 1=CRC32, 2=Blake3)
- Compression level: i32 LE (-1 = none)
- Total unique blocks: u64 LE

Each block: 4-byte size prefix (24-bit len | 8-bit hash size) + optional hash + data.

## Platform Notes

- Windows disk paths: `\\.\PhysicalDrive0`, `\\.\PhysicalDrive1`, etc.
- Linux disk paths: `/dev/sda`, `/dev/nvme0n1`, etc.
- Smart scan (`--smart`) only works with NTFS/ext4 partitions
- Windows uses `winapi` for raw file access; Linux uses `tokio-uring`

## Key Constants

- `BLOCK_SIZE`: 65536 bytes (64KB) — defined in `src/io_engine/aligned_buffer.rs`
- Default compression: zstd level 3
- Default verify: CRC32
- Default I/O parallelism: 32 concurrent operations

## Testing

No test suite is present. To verify changes, build and run against a test disk or image file.
