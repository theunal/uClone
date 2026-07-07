use anyhow::Result;
use crossbeam_channel::{Receiver, Sender};
use std::thread;
use zstd::bulk::{
    compress as zstd_compress, decompress as zstd_decompress, Compressor, Decompressor,
};

#[cfg(not(test))]
use crate::io_engine::ring_buffer::BlockTask;
#[cfg(test)]
use crate::io_engine::ring_buffer::BlockTask;

pub fn compress_block(data: &[u8], level: i32) -> Result<Vec<u8>> {
    let compressed = zstd_compress(data, level)?;
    Ok(compressed)
}

pub fn decompress_block(data: &[u8], max_size: usize) -> Result<Vec<u8>> {
    let decompressed = zstd_decompress(data, max_size)?;
    Ok(decompressed)
}

pub fn start_compression_workers(
    input_rx: Receiver<BlockTask>,
    output_tx: Sender<Vec<u8>>,
    num_workers: usize,
    compression_level: i32,
) -> Vec<thread::JoinHandle<()>> {
    let mut handles = Vec::with_capacity(num_workers);

    for _ in 0..num_workers {
        let rx = input_rx.clone();
        let tx = output_tx.clone();
        let handle = thread::spawn(move || {
            let compressor = Compressor::new(compression_level);
            match compressor {
                Ok(mut c) => {
                    for task in rx {
                        let data = &task.buffer.as_slice()[..task.len];
                        match c.compress(data) {
                            Ok(compressed) => {
                                if tx.send(compressed).is_err() {
                                    break;
                                }
                            }
                            Err(e) => {
                                log::error!("Compression error: {}", e);
                                break;
                            }
                        }
                    }
                }
                Err(e) => {
                    log::error!("Failed to create compressor: {}", e);
                }
            }
        });
        handles.push(handle);
    }

    handles
}

pub fn start_decompression_workers(
    input_rx: Receiver<Vec<u8>>,
    output_tx: Sender<Vec<u8>>,
    num_workers: usize,
) -> Vec<thread::JoinHandle<()>> {
    let mut handles = Vec::with_capacity(num_workers);

    for _ in 0..num_workers {
        let rx = input_rx.clone();
        let tx = output_tx.clone();
        let handle = thread::spawn(move || {
            let decompressor = Decompressor::new();
            match decompressor {
                Ok(mut d) => {
                    for compressed_data in rx {
                        match d.decompress(&compressed_data, 65536) {
                            Ok(decompressed) => {
                                if tx.send(decompressed).is_err() {
                                    break;
                                }
                            }
                            Err(e) => {
                                log::error!("Decompression error: {}", e);
                                break;
                            }
                        }
                    }
                }
                Err(e) => {
                    log::error!("Failed to create decompressor: {}", e);
                }
            }
        });
        handles.push(handle);
    }

    handles
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::io_engine::aligned_buffer::AlignedBuffer;
    use crossbeam_channel::bounded;

    fn make_task(data: &[u8], sector: u64) -> BlockTask {
        let mut buf = AlignedBuffer::new();
        buf.as_mut_slice()[..data.len()].copy_from_slice(data);
        BlockTask {
            buffer: buf,
            sector_start: sector,
            len: data.len(),
        }
    }

    #[test]
    fn test_compress_decompress_block() {
        let data = b"compress me!";
        let compressed = compress_block(data, 3).unwrap();
        let decompressed = decompress_block(&compressed, 65536).unwrap();
        assert_eq!(decompressed, data);
    }

    #[test]
    fn test_start_compression_workers() {
        let (input_tx, input_rx) = bounded(64);
        let (output_tx, output_rx) = bounded(64);

        let handles = start_compression_workers(input_rx, output_tx, 2, 3);

        let data = vec![0x42u8; 1024];
        input_tx.send(make_task(&data, 0)).unwrap();
        input_tx.send(make_task(&data, 1)).unwrap();
        drop(input_tx);

        let mut count = 0;
        for _ in output_rx {
            count += 1;
        }
        assert_eq!(count, 2);

        for h in handles {
            h.join().unwrap();
        }
    }

    #[test]
    fn test_start_decompression_workers() {
        let data = b"decompress test data";
        let compressed = compress_block(data, 3).unwrap();

        let (input_tx, input_rx) = bounded(64);
        let (output_tx, output_rx) = bounded(64);

        let handles = start_decompression_workers(input_rx, output_tx, 2);

        input_tx.send(compressed.clone()).unwrap();
        input_tx.send(compressed.clone()).unwrap();
        drop(input_tx);

        let mut count = 0;
        for decompressed in output_rx {
            assert_eq!(&decompressed, data);
            count += 1;
        }
        assert_eq!(count, 2);

        for h in handles {
            h.join().unwrap();
        }
    }
}
