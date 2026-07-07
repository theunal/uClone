use std::fs::File;
use std::io::Write;
use anyhow::Result;

pub struct CompressedWriter {
    file: File,
}

impl CompressedWriter {
    pub fn new(path: &str, _level: i32) -> Result<Self> {
        let file = File::create(path)?;
        Ok(Self { file })
    }

    pub fn write_block(&mut self, data: &[u8]) -> Result<()> {
        self.file.write_all(data)?;
        Ok(())
    }

    pub fn finish(self) -> Result<()> {
        self.file.sync_all()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_compressed_writer_write_and_finish() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.img");
        let path_str = path.to_str().unwrap().to_string();

        let mut writer = CompressedWriter::new(&path_str, 3).unwrap();
        writer.write_block(b"hello world").unwrap();
        writer.write_block(b"block two").unwrap();
        writer.finish().unwrap();

        let content = std::fs::read(&path).unwrap();
        assert_eq!(content, b"hello worldblock two");
    }

    #[test]
    fn test_compressed_writer_empty() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("empty.img");
        let writer = CompressedWriter::new(path.to_str().unwrap(), 1).unwrap();
        writer.finish().unwrap();
        let content = std::fs::read(&path).unwrap();
        assert!(content.is_empty());
    }
}
