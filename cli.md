# CLI Kullanımı
## Backup (varsayılan CRC32 doğrulama)
uclone backup /dev/sda backup.img --progress

## Incremental + Blake3
uclone backup /dev/sda backup.img --incremental --verify blake3

## Hızlı (sıkıştırma yok, doğrulama yok)
uclone backup /dev/sda backup.raw --compression 0 --verify none

## Restore + resize
uclone restore backup.img /dev/sdb --resize

## Doğrulama
uclone verify backup.img --verify blake3

## Benchmark (seq + random IO)
uclone benchmark /dev/sda --duration 30

## Disk analiz
uclone analyze /dev/sda