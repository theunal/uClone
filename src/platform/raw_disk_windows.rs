use anyhow::{Context, Result};
use std::path::Path;
use tokio::fs::File;

pub async fn open_raw_disk(path: &str) -> Result<File> {
    let device_path = Path::new(path);
    let file = File::open(device_path).await.with_context(|| {
        format!(
            "Failed to open raw disk device: {}. Run as Administrator!",
            path
        )
    })?;
    Ok(file)
}

pub fn get_default_disk_path() -> &'static str {
    r"\\.\PhysicalDrive0"
}
