#[cfg(target_os = "linux")]
mod raw_disk_linux;
#[cfg(target_os = "windows")]
mod raw_disk_windows;

pub mod io_engine;

#[cfg(target_os = "linux")]
pub use raw_disk_linux::*;
#[cfg(target_os = "windows")]
pub use raw_disk_windows::*;
