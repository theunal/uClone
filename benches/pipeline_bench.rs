use std::fs::File;
use std::io::Write;

use criterion::{black_box, criterion_group, criterion_main, Criterion, Throughput};
use tempfile::tempdir;
use tokio::runtime::Runtime;

use uclone::io_engine::async_writer::VerifyMode;
use uclone::pipeline::clone_engine::{CloneConfig, CloneEngine};

fn create_test_disk(path: &str, size_mb: u64) {
    let mut file = File::create(path).unwrap();
    let chunk = vec![0u8; 1048576];
    for _ in 0..size_mb {
        file.write_all(&chunk).unwrap();
    }
    file.sync_all().unwrap();
}

fn pipeline_bench(c: &mut Criterion) {
    let rt = Runtime::new().unwrap();
    let mut group = c.benchmark_group("clone_pipeline");

    let dir = tempdir().unwrap();
    let source = dir.path().join("source.img");
    create_test_disk(source.to_str().unwrap(), 100);

    let scenarios: Vec<(&str, Option<i32>, VerifyMode, bool)> = vec![
        ("raw_no_verify", None, VerifyMode::None, false),
        ("raw_crc32", None, VerifyMode::Crc32, false),
        ("raw_blake3", None, VerifyMode::Blake3, false),
        ("zstd3_no_verify", Some(3), VerifyMode::None, false),
        ("zstd3_crc32", Some(3), VerifyMode::Crc32, false),
        ("zstd3_blake3", Some(3), VerifyMode::Blake3, false),
    ];

    for (name, compression, verify, _incremental) in scenarios {
        let target = dir.path().join(format!("{}.img", name));
        let config = CloneConfig {
            source_disk: source.to_str().unwrap().to_string(),
            target_path: target.to_str().unwrap().to_string(),
            compression_level: compression,
            verify_mode: verify,
            incremental_state_file: None,
            num_workers: std::thread::available_parallelism()
                .map(|n| n.get())
                .unwrap_or(4),
            buffer_size_mb: 64,
            io_parallelism: 32,
        };

        group.throughput(Throughput::Bytes(100 * 1024 * 1024));
        group.bench_function(name, |b| {
            b.to_async(&rt).iter(|| async {
                let engine = CloneEngine::new(config.clone());
                let stats = engine.run().await.unwrap();
                black_box(stats);
            });
        });
    }
    group.finish();
}

criterion_group!(benches, pipeline_bench);
criterion_main!(benches);
