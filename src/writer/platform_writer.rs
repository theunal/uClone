use anyhow::Result;
use std::path::Path;
use tokio::io::{AsyncSeekExt, AsyncWriteExt, SeekFrom};

pub struct PlatformWriter {
    file: tokio::fs::File,
}

impl PlatformWriter {
    pub async fn open(path: &str) -> Result<Self> {
        let file = tokio::fs::File::create(Path::new(path)).await?;
        Ok(Self { file })
    }

    pub async fn open_with(path: &str, append: bool) -> Result<Self> {
        let file = if append {
            tokio::fs::OpenOptions::new()
                .append(true)
                .create(true)
                .open(Path::new(path))
                .await?
        } else {
            tokio::fs::File::create(Path::new(path)).await?
        };
        Ok(Self { file })
    }

    pub async fn write_at(&mut self, buf: &[u8], offset: u64) -> Result<()> {
        self.file.seek(SeekFrom::Start(offset)).await?;
        self.file.write_all(buf).await?;
        Ok(())
    }

    pub async fn write_all(&mut self, buf: &[u8]) -> Result<()> {
        self.file.write_all(buf).await?;
        Ok(())
    }

    pub async fn flush(&mut self) -> Result<()> {
        self.file.flush().await?;
        Ok(())
    }

    pub async fn sync_all(&mut self) -> Result<()> {
        self.file.sync_all().await?;
        Ok(())
    }
}
