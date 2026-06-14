#[cfg(target_os = "linux")]
mod platform_reader;
#[cfg(target_os = "windows")]
mod platform_reader;

pub use platform_reader::PlatformReader;
