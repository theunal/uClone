# uClone

High-performance cross-platform disk cloning tool written in Rust.

## Features

- **Smart Block Analysis**: MBR/GPT partition scanning, NTFS/ext4 allocation tracking
- **Incremental Backup**: Blake3-based change tracking with persistent state
- **Real-time Verification**: CRC32 (default, hardware-accelerated) or Blake3 per block
- **ZSTD Compression**: Bulk compression via multi-threaded workers (default level 3)
- **AES-256-GCM Encryption**: Argon2id key derivation, optional Blake3 crypto verify
- **Network Streaming**: TCP server/client for remote disk cloning
- **Live Migration**: Crash-consistent 3-pass migration (full → dirty → stop-and-copy)
- **Benchmark**: Integrated sequential/random I/O performance measurement
- **Cross-platform**: Windows and Linux support

## Quick Start

```bash
# Backup
uclone backup /dev/sda backup.img --progress
uclone backup \\.\PhysicalDrive0 backup.img --progress

# Restore
uclone restore backup.img /dev/sdb
uclone restore backup.img \\.\PhysicalDrive1

# Verify
uclone verify backup.img --verify blake3

# Encrypted backup (AES-256-GCM, default: GCM tag only)
uclone encrypted-backup /dev/sda backup.enc --password "secret"
uclone encrypted-backup /dev/sda backup.enc --password "secret" --crypto-verify blake3

# Analyze disk layout
uclone analyze /dev/sda

# Benchmark raw disk performance
uclone benchmark /dev/sda --duration 30

# Network clone
uclone server --addr 0.0.0.0:9999 /dev/sda
uclone client --server 10.0.0.1:9999 /dev/sdb

# Live migration
uclone live-migrate /dev/sda /dev/sdb
```

## Performance

### Test System
AMD Ryzen 9 5950X, 64GB DDR4, NVMe SSD, Windows 11

### ZSTD Compression (Bulk, Level 3)
| Block Size | Compress | Decompress |
|------------|----------|------------|
| 1 KB       | 700 MiB/s | 2.66 GiB/s |
| **64 KB**  | **10.91 GiB/s** | **5.69 GiB/s** |
| 1 MB       | 8.51 GiB/s | 2.37 GiB/s |
| 10 MB      | 6.42 GiB/s | 2.35 GiB/s |

### AES-256-GCM Encryption
| Block Size | Encrypt | Decrypt |
|------------|---------|---------|
| 4 KB       | 1.26 GiB/s | 1.25 GiB/s |
| **64 KB**  | **1.33 GiB/s** | **1.33 GiB/s** |
| 1 MB       | 968 MiB/s | 1014 MiB/s |
| 10 MB      | 1.02 GiB/s | 1.02 GiB/s |

### AES-256-GCM + Blake3 Verify
| Block Size | Encrypt+Hash | Decrypt+Verify |
|------------|--------------|----------------|
| 4 KB       | 862 MiB/s | 863 MiB/s |
| 64 KB      | 1020 MiB/s | 1009 MiB/s |
| 1 MB       | 816 MiB/s | 841 MiB/s |
| 10 MB      | 811 MiB/s | 816 MiB/s |

### File I/O (100MB, sync vs. tokio, Windows)
| Block Size | sync Write | sync Read | tokio Write | tokio Read |
|------------|-----------|-----------|-------------|------------|
| 4 KB       | 600 MiB/s | 1.32 GiB/s | 175 MiB/s | 224 MiB/s |
| 16 KB      | 874 MiB/s | 2.90 GiB/s | 429 MiB/s | 720 MiB/s |
| **64 KB**  | **976 MiB/s** | **4.06 GiB/s** | **712 MiB/s** | **1.57 GiB/s** |
| 256 KB     | 1.04 GiB/s | 4.40 GiB/s | 906 MiB/s | 2.58 GiB/s |

## Architecture

```
src/
├── cli.rs              # CLI argument parsing (Clap)
├── main.rs             # Entry point & dispatch
├── lib.rs              # Library exports
├── pipeline/           # Backup, restore, clone, verify engines
├── io_engine/          # AlignedBuffer, IoRing, async reader/writer
├── compression/        # ZSTD bulk compression (multi-threaded)
├── block_analyzer/     # Partition scanning, NTFS/ext4 analysis
├── incremental/        # Blake3 change tracking
├── crypto/             # AES-256-GCM + Argon2id
├── network/            # TCP streaming server/client
├── live_migration/     # Crash-consistent migration engine
├── benchmark/          # Disk performance benchmark
└── platform/           # OS-specific raw disk access
```

## File Format

32-byte header: `UCLN` magic (4B) + version (u32) + verify mode (u32) + compression level (i32) + total blocks (u64)

Each block: 4-byte size prefix (24-bit len | 8-bit hash size) + optional hash + data.

## Build

```bash
cargo build --release
```

Run with elevated privileges (root / Administrator) for raw disk access.
