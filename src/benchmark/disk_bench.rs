use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::time::Instant;

use anyhow::Result;

const SEQ_BLOCK_SIZE: u64 = 1024 * 1024; // 1MB
const RAND_BLOCK_SIZE: u64 = 4096; // 4KB
const RAND_SAMPLE_COUNT: usize = 10000;

pub struct BenchmarkResult {
    pub seq_read_mbps: f64,
    pub rand_read_iops: f64,
    pub rand_read_latency_ms: f64,
    pub total_size_bytes: u64,
}

pub fn run_benchmark(disk_path: &str, duration_secs: u64) -> Result<BenchmarkResult> {
    let total_size_bytes = get_file_size(disk_path)?;
    log::info!(
        "Disk size: {:.2} GB",
        total_size_bytes as f64 / (1024.0 * 1024.0 * 1024.0)
    );

    let seq = sequential_read_test(disk_path, duration_secs)?;
    let rand = random_read_test(disk_path, duration_secs, total_size_bytes)?;

    Ok(BenchmarkResult {
        seq_read_mbps: seq,
        rand_read_iops: rand.0,
        rand_read_latency_ms: rand.1,
        total_size_bytes,
    })
}

fn sequential_read_test(disk_path: &str, max_duration_secs: u64) -> Result<f64> {
    let mut file = File::open(disk_path)?;
    let mut buffer = vec![0u8; SEQ_BLOCK_SIZE as usize];
    let mut total_read: u64 = 0;
    let start = Instant::now();
    let max_dur = std::time::Duration::from_secs(max_duration_secs);

    loop {
        if start.elapsed() > max_dur {
            break;
        }
        match file.read(&mut buffer) {
            Ok(0) => break,
            Ok(n) => total_read += n as u64,
            Err(e) => {
                anyhow::bail!("Sequential read error: {}", e);
            }
        }
    }

    let elapsed = start.elapsed().as_secs_f64();
    if elapsed <= 0.0 {
        return Ok(0.0);
    }
    let mbps = (total_read as f64 / (1024.0 * 1024.0)) / elapsed;
    log::info!(
        "Sequential read: {:.2} MB/s ({} MB in {:.2}s)",
        mbps,
        total_read / (1024 * 1024),
        elapsed
    );
    Ok(mbps)
}

fn random_read_test(disk_path: &str, max_duration_secs: u64, disk_size: u64) -> Result<(f64, f64)> {
    let mut file = File::open(disk_path)?;
    let mut buffer = vec![0u8; RAND_BLOCK_SIZE as usize];
    let max_dur = std::time::Duration::from_secs(max_duration_secs / 2)
        .min(std::time::Duration::from_secs(10));
    let max_samples = RAND_SAMPLE_COUNT.min((disk_size / RAND_BLOCK_SIZE) as usize);

    let mut timings = Vec::with_capacity(max_samples);
    let mut rng_state: u64 = 12345;

    let start = Instant::now();
    for _ in 0..max_samples {
        if start.elapsed() > max_dur {
            break;
        }

        rng_state = xorshift64(rng_state);
        let max_offset = disk_size.saturating_sub(RAND_BLOCK_SIZE);
        let offset = if max_offset > 0 {
            (rng_state % max_offset) & !(RAND_BLOCK_SIZE - 1) // 4KB-aligned
        } else {
            0
        };

        let op_start = Instant::now();
        if let Err(e) = file
            .seek(SeekFrom::Start(offset))
            .and_then(|_| file.read_exact(&mut buffer))
        {
            log::warn!("Random read error at offset {}: {}", offset, e);
            continue;
        }
        let latency = op_start.elapsed();
        timings.push(latency);
    }

    if timings.is_empty() {
        return Ok((0.0, 0.0));
    }

    let total_ops = timings.len() as f64;
    let total_time: std::time::Duration = timings.iter().sum();
    let avg_latency_ms = total_time.as_secs_f64() * 1000.0 / total_ops;
    let iops = total_ops / total_time.as_secs_f64();

    log::info!(
        "Random read: {:.0} IOPS, avg {:.3} ms ({} samples)",
        iops,
        avg_latency_ms,
        timings.len()
    );

    Ok((iops, avg_latency_ms))
}

fn get_file_size(path: &str) -> Result<u64> {
    #[cfg(target_os = "linux")]
    {
        let file = File::open(path)?;
        use std::os::unix::io::AsRawFd;
        let mut size: u64 = 0;
        let ret = unsafe { libc::ioctl(file.as_raw_fd(), libc::BLKGETSIZE64, &mut size) };
        if ret == 0 {
            return Ok(size);
        }
    }
    let meta = std::fs::metadata(path)?;
    Ok(meta.len())
}

fn xorshift64(mut x: u64) -> u64 {
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    x
}
