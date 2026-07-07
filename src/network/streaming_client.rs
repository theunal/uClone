use std::time::Instant;

use anyhow::Result;
use tokio::fs::File;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

pub struct StreamingClient {
    server_addr: String,
}

impl StreamingClient {
    pub fn new(addr: &str) -> Self {
        Self {
            server_addr: addr.to_string(),
        }
    }

    pub async fn clone_to_disk(&self, target_disk: &str, incremental: bool) -> Result<()> {
        let mut stream = TcpStream::connect(&self.server_addr).await?;
        log::info!("Connected to server: {}", self.server_addr);

        let cmd = if incremental { b"INCR" } else { b"FULL" };
        stream.write_all(cmd).await?;

        if incremental {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_secs();
            stream.write_all(&now.to_le_bytes()).await?;
        }

        let mut resp = [0u8; 2];
        stream.read_exact(&mut resp).await?;
        if &resp != b"OK" {
            anyhow::bail!("Server handshake failed");
        }

        let mut size_buf = [0u8; 8];
        stream.read_exact(&mut size_buf).await?;
        let disk_size = u64::from_le_bytes(size_buf);
        log::info!(
            "Disk size: {:.2} GB",
            disk_size as f64 / (1024.0 * 1024.0 * 1024.0)
        );

        if incremental {
            let mut count_buf = [0u8; 8];
            stream.read_exact(&mut count_buf).await?;
            let changed_count = u64::from_le_bytes(count_buf);
            log::info!("Changed blocks: {}", changed_count);
        }

        let mut target = File::create(target_disk).await?;
        let mut received = 0u64;
        let mut block_count = 0u64;
        let start = Instant::now();

        loop {
            let mut block_id_buf = [0u8; 8];
            if stream.read_exact(&mut block_id_buf).await.is_err() {
                break;
            }

            if &block_id_buf == b"END\0\0\0\0\0" {
                break;
            }

            let mut size_buf = [0u8; 4];
            stream.read_exact(&mut size_buf).await?;
            let compressed_size = u32::from_le_bytes(size_buf) as usize;

            let mut compressed = vec![0u8; compressed_size];
            stream.read_exact(&mut compressed).await?;

            let decompressed = zstd::bulk::decompress(&compressed, 65536)?;
            target.write_all(&decompressed).await?;

            received += decompressed.len() as u64;
            block_count += 1;
        }

        target.flush().await?;
        let elapsed = start.elapsed().as_secs_f64();
        let speed = (received as f64 / 1024.0 / 1024.0) / elapsed;

        log::info!(
            "Clone complete: {} blocks, {:.2} GB in {:.2}s ({:.2} MB/s)",
            block_count,
            received as f64 / (1024.0 * 1024.0 * 1024.0),
            elapsed,
            speed
        );

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_client_new() {
        let client = StreamingClient::new("192.168.1.1:9999");
        assert_eq!(client.server_addr, "192.168.1.1:9999");
    }

    #[test]
    fn test_client_different_addr() {
        let client = StreamingClient::new("localhost:5000");
        assert_eq!(client.server_addr, "localhost:5000");
    }
}
