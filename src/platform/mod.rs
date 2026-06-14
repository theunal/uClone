#[cfg(target_os = "linux")]
mod raw_disk_linux;
#[cfg(target_os = "windows")]
mod raw_disk_windows;

#[cfg(target_os = "linux")]
pub use raw_disk_linux::*;
#[cfg(target_os = "windows")]
pub use raw_disk_windows::*;
