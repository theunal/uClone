use criterion::{black_box, criterion_group, criterion_main, BenchmarkId, Criterion, Throughput};
use rand::RngCore;
use zstd::bulk::{Compressor, Decompressor};

const DATA_SIZES: [usize; 4] = [1024, 65536, 1048576, 10485760];

fn compressible_data(size: usize) -> Vec<u8> {
    let pattern = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
    let mut data = Vec::with_capacity(size);
    while data.len() < size {
        data.extend_from_slice(pattern);
    }
    data.truncate(size);
    data
}

fn random_data(size: usize) -> Vec<u8> {
    let mut data = vec![0u8; size];
    rand::thread_rng().fill_bytes(&mut data);
    data
}

fn bulk_zstd_bench(c: &mut Criterion) {
    let mut group = c.benchmark_group("bulk_zstd");

    for &size in &DATA_SIZES {
        let data = compressible_data(size);

        group.throughput(Throughput::Bytes(size as u64));
        group.bench_with_input(BenchmarkId::new("compress", size), &data, |b, input| {
            let mut compressor = Compressor::new(3).unwrap();
            b.iter(|| {
                let compressed = compressor.compress(input).unwrap();
                black_box(compressed);
            });
        });

        let compressed = Compressor::new(3).unwrap().compress(&data).unwrap();
        group.bench_with_input(
            BenchmarkId::new("decompress", size),
            &compressed,
            |b, input| {
                let mut decompressor = Decompressor::new().unwrap();
                b.iter(|| {
                    let decompressed = decompressor.decompress(input, size).unwrap();
                    black_box(decompressed);
                });
            },
        );
    }
    group.finish();
}

fn random_data_compression(c: &mut Criterion) {
    let mut group = c.benchmark_group("random_data_zstd");

    for &size in &DATA_SIZES {
        let data = random_data(size);

        group.throughput(Throughput::Bytes(size as u64));
        group.bench_with_input(
            BenchmarkId::new("compress_random", size),
            &data,
            |b, input| {
                let mut compressor = Compressor::new(3).unwrap();
                b.iter(|| {
                    let compressed = compressor.compress(input).unwrap();
                    black_box(compressed);
                });
            },
        );
    }
    group.finish();
}

criterion_group!(benches, bulk_zstd_bench, random_data_compression);
criterion_main!(benches);
