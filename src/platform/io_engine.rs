use anyhow::Result;
#[cfg(target_os = "linux")]
use std::os::unix::fs::OpenOptionsExt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IoEngine {
    Sync,
    Direct,
    Tokio,
}

impl Default for IoEngine {
    #[cfg(target_os = "linux")]
    fn default() -> Self { IoEngine::Sync }
    #[cfg(target_os = "windows")]
    fn default() -> Self { IoEngine::Tokio }
}

#[cfg(target_os = "linux")]
pub fn open_sync(path: &str) -> Result<std::fs::File> {
    Ok(std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(path)?)
}

#[cfg(target_os = "linux")]
pub fn open_direct(path: &str) -> Result<std::fs::File> {
    use std::fs::OpenOptions;
    Ok(OpenOptions::new()
        .read(true)
        .write(true)
        .custom_flags(libc::O_DIRECT)
        .open(path)?)
}

#[cfg(target_os = "windows")]
pub async fn open_tokio(path: &str) -> Result<tokio::fs::File> {
    Ok(tokio::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(path)
        .await?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_io_engine_default() {
        #[cfg(target_os = "linux")]
        assert_eq!(IoEngine::default(), IoEngine::Sync);
        #[cfg(target_os = "windows")]
        assert_eq!(IoEngine::default(), IoEngine::Tokio);
    }

    #[test]
    fn test_io_engine_debug() {
        assert_eq!(format!("{:?}", IoEngine::Sync), "Sync");
        assert_eq!(format!("{:?}", IoEngine::Direct), "Direct");
        assert_eq!(format!("{:?}", IoEngine::Tokio), "Tokio");
    }

    #[test]
    fn test_io_engine_clone_copy_eq() {
        let a = IoEngine::Sync;
        let b = a;
        assert_eq!(a, b);
    }

    #[test]
    fn test_io_engine_not_equal() {
        assert_ne!(IoEngine::Sync, IoEngine::Tokio);
    }
}
