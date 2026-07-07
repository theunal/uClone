use anyhow::Result;
use zstd::bulk::Compressor;

pub fn compress_block(data: &[u8], level: i32) -> Result<Vec<u8>> {
    let mut compressor = Compressor::new(level)?;
    Ok(compressor.compress(data)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use zstd::bulk::Decompressor;

    #[test]
    fn test_compress_roundtrip() {
        let data = b"The quick brown fox jumps over the lazy dog";
        let compressed = compress_block(data, 3).unwrap();
        let mut decompressor = Decompressor::new().unwrap();
        let decompressed = decompressor.decompress(&compressed, 1024).unwrap();
        assert_eq!(decompressed, data);
    }

    #[test]
    fn test_compress_large_data() {
        let data = vec![0xABu8; 65536];
        let compressed = compress_block(&data, 1).unwrap();
        assert!(compressed.len() < data.len(), "Compression should reduce size for repetitive data");
        let mut decompressor = Decompressor::new().unwrap();
        let decompressed = decompressor.decompress(&compressed, 65536).unwrap();
        assert_eq!(decompressed, data);
    }

    #[test]
    fn test_compress_levels() {
        let data = b"Hello, world! This is a test of zstd compression levels.";
        for level in &[1, 3, 10, 19] {
            let compressed = compress_block(data, *level).unwrap();
            let mut decompressor = Decompressor::new().unwrap();
            let decompressed = decompressor.decompress(&compressed, 1024).unwrap();
            assert_eq!(decompressed, data, "Failed at level {}", level);
        }
    }

    #[test]
    fn test_compress_empty() {
        let data = b"";
        let compressed = compress_block(data, 3).unwrap();
        let mut decompressor = Decompressor::new().unwrap();
        let decompressed = decompressor.decompress(&compressed, 1024).unwrap();
        assert_eq!(decompressed, data);
    }
}
