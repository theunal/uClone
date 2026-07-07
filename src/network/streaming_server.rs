use std::sync::Arc;

use anyhow::Result;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Semaphore;

use crate::incremental::IncrementalCloner;
use crate::io_engine::aligned_buffer::AlignedBuffer;

pub struct StreamingServer {
    listen_addr: String,
    max_clients: usize,
}

impl StreamingServer {
    pub fn new(addr: &str, max_clients: usize) -> Self {
        Self {
            listen_addr: addr.to_string(),
            max_clients,
        }
    }

    pub async fn start(&self, source_disk: &str) -> Result<()> {
        let listener = TcpListener::bind(&self.listen_addr).await?;
        log::info!("Streaming server started on {}", self.listen_addr);

        let semaphore = Arc::new(Semaphore::new(self.max_clients));
        let disk_path = source_disk.to_string();

        loop {
            let (stream, addr) = listener.accept().await?;
            log::info!("New connection from {}", addr);

            let permit = semaphore.clone().acquire_owned().await?;
            let disk = disk_path.clone();

            tokio::spawn(async move {
                if let Err(e) = handle_client(stream, &disk).await {
                    log::error!("Client error: {}", e);
                }
                drop(permit);
            });
        }
    }
}

async fn handle_client(mut stream: TcpStream, disk_path: &str) -> Result<()> {
    let mut cmd = [0u8; 4];
    stream.read_exact(&mut cmd).await?;

    match &cmd {
        b"FULL" => {
            stream.write_all(b"OK").await?;
            send_full_clone(stream, disk_path).await?;
        }
        b"INCR" => {
            let mut ts_buf = [0u8; 8];
            stream.read_exact(&mut ts_buf).await?;
            let last_backup = u64::from_le_bytes(ts_buf);

            stream.write_all(b"OK").await?;
            send_incremental_clone(stream, disk_path, last_backup).await?;
        }
        _ => anyhow::bail!("Invalid command: {:?}", cmd),
    }

    Ok(())
}

async fn send_full_clone(mut stream: TcpStream, disk_path: &str) -> Result<()> {
    let meta = std::fs::metadata(disk_path)?;
    let disk_size = meta.len();
    stream.write_all(&disk_size.to_le_bytes()).await?;

    let mut file = std::fs::File::open(disk_path)?;
    let mut offset = 0u64;
    let mut block_id = 0u64;

    while offset < disk_size {
        let read_len = (65536u64).min(disk_size - offset) as usize;
        let mut buffer = AlignedBuffer::new();
        let buf = &mut buffer.as_mut_slice()[..read_len];

        use std::io::{Read, Seek, SeekFrom};
        file.seek(SeekFrom::Start(offset))?;
        file.read_exact(buf)?;

        let compressed = zstd::bulk::compress(buf, 3)?;

        stream.write_all(&block_id.to_le_bytes()).await?;
        stream
            .write_all(&(compressed.len() as u32).to_le_bytes())
            .await?;
        stream.write_all(&compressed).await?;

        offset += read_len as u64;
        block_id += 1;
    }

    stream.write_all(b"END").await?;
    log::info!("Full clone sent ({} blocks)", block_id);
    Ok(())
}

async fn send_incremental_clone(
    mut stream: TcpStream,
    disk_path: &str,
    last_backup: u64,
) -> Result<()> {
    let state_file = format!("/tmp/uclone_state_{}.bin", disk_path.replace('/', "_"));
    let mut cloner = IncrementalCloner::new(&state_file)?;

    let disk_id = disk_path.to_string();
    let changed = cloner.find_changed_blocks_since(disk_path, &disk_id, last_backup)?;
    let total_changed = changed.len();

    let meta = std::fs::metadata(disk_path)?;
    let disk_size = meta.len();
    stream.write_all(&disk_size.to_le_bytes()).await?;
    stream
        .write_all(&(total_changed as u64).to_le_bytes())
        .await?;

    let mut file = std::fs::File::open(disk_path)?;
    let mut block_id = 0u64;

    for sector_start in &changed {
        let offset = sector_start * 512;
        let read_len = (65536u64).min(disk_size.saturating_sub(offset)) as usize;
        let mut buffer = AlignedBuffer::new();
        let buf = &mut buffer.as_mut_slice()[..read_len];

        use std::io::{Read, Seek, SeekFrom};
        file.seek(SeekFrom::Start(offset))?;
        file.read_exact(buf)?;

        let compressed = zstd::bulk::compress(buf, 3)?;

        stream.write_all(&block_id.to_le_bytes()).await?;
        stream
            .write_all(&(compressed.len() as u32).to_le_bytes())
            .await?;
        stream.write_all(&compressed).await?;

        block_id += 1;
    }

    stream.write_all(b"END").await?;
    cloner.save_state()?;
    log::info!("Incremental clone sent ({} changed blocks)", total_changed);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_server_new() {
        let server = StreamingServer::new("0.0.0.0:9999", 5);
        assert_eq!(server.listen_addr, "0.0.0.0:9999");
        assert_eq!(server.max_clients, 5);
    }

    #[test]
    fn test_server_debug_default_fields() {
        let server = StreamingServer::new("127.0.0.1:8080", 10);
        assert_eq!(server.listen_addr, "127.0.0.1:8080");
        assert_eq!(server.max_clients, 10);
    }
}
