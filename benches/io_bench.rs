use std::fs::File;
use std::io::{Read, Write};

use criterion::{black_box, criterion_group, criterion_main, BenchmarkId, Criterion, Throughput};
use rand::RngCore;
use tempfile::tempdir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

const BLOCK_SIZES: [usize; 4] = [4096, 16384, 65536, 262144];
const FILE_SIZE_MB: u64 = 100;

fn create_random_data(size: usize) -> Vec<u8> {
    let mut data = vec![0u8; size];
    rand::thread_rng().fill_bytes(&mut data);
    data
}

fn create_test_file(path: &std::path::Path, block_size: usize) {
    let total_blocks = (FILE_SIZE_MB * 1024 * 1024) / block_size as u64;
    let mut file = File::create(path).unwrap();
    let data = create_random_data(block_size);
    for _ in 0..total_blocks {
        file.write_all(&data).unwrap();
    }
    file.sync_all().unwrap();
}

fn sync_write_bench(c: &mut Criterion) {
    let mut group = c.benchmark_group("sync_io");

    for &block_size in &BLOCK_SIZES {
        let total_blocks = (FILE_SIZE_MB * 1024 * 1024) / block_size as u64;
        let total_bytes = FILE_SIZE_MB * 1024 * 1024;

        group.throughput(Throughput::Bytes(total_bytes));
        group.bench_with_input(
            BenchmarkId::new("write", block_size),
            &block_size,
            |b, &size| {
                b.iter(|| {
                    let dir = tempdir().unwrap();
                    let path = dir.path().join("test.dat");
                    let mut file = File::create(&path).unwrap();
                    let data = create_random_data(size);
                    for _ in 0..total_blocks {
                        file.write_all(&data).unwrap();
                    }
                    file.sync_all().unwrap();
                    black_box(());
                });
            },
        );

        group.bench_with_input(
            BenchmarkId::new("read", block_size),
            &block_size,
            |b, &size| {
                let dir = tempdir().unwrap();
                let path = dir.path().join("test.dat");
                create_test_file(&path, size);
                b.iter(|| {
                    let mut file = File::open(&path).unwrap();
                    let mut buf = vec![0u8; size];
                    while file.read_exact(&mut buf).is_ok() {
                        black_box(&buf);
                    }
                });
            },
        );
    }
    group.finish();
}

fn tokio_write_bench(c: &mut Criterion) {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let mut group = c.benchmark_group("tokio_async");

    for &block_size in &BLOCK_SIZES {
        let total_blocks = (FILE_SIZE_MB * 1024 * 1024) / block_size as u64;
        let total_bytes = FILE_SIZE_MB * 1024 * 1024;

        group.throughput(Throughput::Bytes(total_bytes));
        group.bench_with_input(
            BenchmarkId::new("write", block_size),
            &block_size,
            |b, &size| {
                let rt = &rt;
                b.to_async(rt).iter(|| async {
                    let dir = tempdir().unwrap();
                    let path = dir.path().join("test.dat");
                    let mut file = tokio::fs::File::create(&path).await.unwrap();
                    let data = create_random_data(size);
                    for _ in 0..total_blocks {
                        file.write_all(&data).await.unwrap();
                    }
                    file.sync_all().await.unwrap();
                });
            },
        );

        group.bench_with_input(
            BenchmarkId::new("read", block_size),
            &block_size,
            |b, &size| {
                let rt = &rt;
                let dir = tempdir().unwrap();
                let path = dir.path().join("test.dat");
                create_test_file(&path, size);
                b.to_async(rt).iter(|| async {
                    let mut file = tokio::fs::File::open(&path).await.unwrap();
                    let mut buf = vec![0u8; size];
                    while file.read_exact(&mut buf).await.is_ok() {
                        black_box(&buf);
                    }
                });
            },
        );
    }
    group.finish();
}

criterion_group!(benches, sync_write_bench, tokio_write_bench);
criterion_main!(benches);
