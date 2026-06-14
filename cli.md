# CLI Usage

## Backup
```bash
uclone backup /dev/sda backup.img --progress
uclone backup /dev/sda backup.img --compression 3 --verify blake3 --progress
uclone backup /dev/sda backup.img --incremental --verify blake3
uclone backup /dev/sda backup.raw --compression 0 --verify none
```

## Restore
```bash
uclone restore backup.img /dev/sdb
uclone restore backup.img /dev/sdb --resize
uclone restore backup.enc /dev/sdb --password "secret"
```

## Verify
```bash
uclone verify backup.img --verify blake3
uclone verify backup.enc --password "secret"
```

## Encrypted Backup
```bash
uclone encrypted-backup /dev/sda backup.enc --password "secret"
uclone encrypted-backup /dev/sda backup.enc --password "secret" --crypto-verify blake3
```

## Live Migration
```bash
uclone live-migrate /dev/sda /dev/sdb
```

## Network
```bash
uclone server --addr 0.0.0.0:9999 /dev/sda
uclone client --server 10.0.0.1:9999 /dev/sdb --incremental
```

## Analyze
```bash
uclone analyze /dev/sda
```

## Benchmark
```bash
uclone benchmark /dev/sda --duration 30
```

## Compression Levels
- `0` = no compression (raw)
- `1-3` = fast (default: 3)
- `4-10` = balanced
- `11-22` = maximum compression (slow)

## Verify Modes
- `none` = no verification
- `crc32` = hardware-accelerated CRC32 (default)
- `blake3` = cryptographic hash

## Crypto Verify Modes
- `none` = AES-GCM authentication tag only (default)
- `blake3` = AES-GCM tag + per-block Blake3 hash
