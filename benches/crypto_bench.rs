use aes_gcm::aead::{rand_core::RngCore, Aead, KeyInit, OsRng};
use aes_gcm::{Aes256Gcm, Nonce};
use criterion::{black_box, criterion_group, criterion_main, BenchmarkId, Criterion, Throughput};

const DATA_SIZES: [usize; 4] = [4096, 65536, 1048576, 10485760];

fn aes_gcm_only(c: &mut Criterion) {
    let mut group = c.benchmark_group("aes_gcm_only");
    let key = blake3::hash(b"benchmark_key");
    let cipher = Aes256Gcm::new_from_slice(key.as_bytes()).unwrap();

    for &size in &DATA_SIZES {
        let mut data = vec![0u8; size];
        OsRng.fill_bytes(&mut data);

        let mut nonce_bytes = [0u8; 12];
        OsRng.fill_bytes(&mut nonce_bytes);
        let nonce = Nonce::from_slice(&nonce_bytes);

        group.throughput(Throughput::Bytes(size as u64));
        group.bench_with_input(BenchmarkId::new("encrypt", size), &data, |b, input| {
            b.iter(|| {
                let mut nb = [0u8; 12];
                OsRng.fill_bytes(&mut nb);
                let n = Nonce::from_slice(&nb);
                let ciphertext = cipher.encrypt(n, input.as_ref()).unwrap();
                black_box(ciphertext);
            });
        });

        let ciphertext = cipher.encrypt(nonce, data.as_ref()).unwrap();
        group.bench_with_input(
            BenchmarkId::new("decrypt", size),
            &ciphertext,
            |b, input| {
                b.iter(|| {
                    let n = Nonce::from_slice(&nonce_bytes);
                    let plain = cipher.decrypt(n, input.as_ref()).unwrap();
                    black_box(plain);
                });
            },
        );
    }
    group.finish();
}

fn aes_gcm_plus_blake3(c: &mut Criterion) {
    let mut group = c.benchmark_group("aes_gcm_plus_blake3");
    let key = blake3::hash(b"benchmark_key");
    let cipher = Aes256Gcm::new_from_slice(key.as_bytes()).unwrap();

    for &size in &DATA_SIZES {
        let mut data = vec![0u8; size];
        OsRng.fill_bytes(&mut data);

        let mut nonce_bytes = [0u8; 12];
        OsRng.fill_bytes(&mut nonce_bytes);
        let nonce = Nonce::from_slice(&nonce_bytes);

        group.throughput(Throughput::Bytes(size as u64));
        group.bench_with_input(BenchmarkId::new("encrypt+hash", size), &data, |b, input| {
            b.iter(|| {
                let mut nb = [0u8; 12];
                OsRng.fill_bytes(&mut nb);
                let n = Nonce::from_slice(&nb);
                let ciphertext = cipher.encrypt(n, input.as_ref()).unwrap();
                let hash = blake3::hash(&ciphertext);
                black_box((ciphertext, hash));
            });
        });

        let ciphertext = cipher.encrypt(nonce, data.as_ref()).unwrap();
        let expected_hash = blake3::hash(&ciphertext);
        group.bench_with_input(
            BenchmarkId::new("decrypt+verify", size),
            &ciphertext,
            |b, input| {
                b.iter(|| {
                    let n = Nonce::from_slice(&nonce_bytes);
                    let plain = cipher.decrypt(n, input.as_ref()).unwrap();
                    let computed = blake3::hash(input);
                    assert_eq!(computed.as_bytes(), expected_hash.as_bytes());
                    black_box(plain);
                });
            },
        );
    }
    group.finish();
}

criterion_group!(benches, aes_gcm_only, aes_gcm_plus_blake3);
criterion_main!(benches);
