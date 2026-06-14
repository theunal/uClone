use anyhow::Result;
use crossbeam_channel::{Receiver, Sender};
use std::thread;
use zstd::bulk::{
    compress as zstd_compress, decompress as zstd_decompress, Compressor, Decompressor,
};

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
