use std::io::Write;

use anyhow::Result;
use zstd::stream::write::Encoder;

use super::ring_buffer::BlockTask;

pub struct CompressedWriter {
    encoder: Encoder<'static, Vec<u8>>,
    compressed_buf: Vec<u8>,
}

impl CompressedWriter {
    pub fn new(level: i32) -> Result<Self> {
        let encoder = Encoder::new(Vec::new(), level)?;
        Ok(Self {
            encoder,
            compressed_buf: Vec::with_capacity(65536),
        })
    }

    pub fn write_block(&mut self, task: &BlockTask) -> Result<Vec<u8>> {
        let data = &task.buffer.as_slice()[..task.len];
        self.encoder.write_all(data)?;
        Ok(vec![])
    }

    pub fn flush_block(&mut self) -> Result<Vec<u8>> {
        let buf = self.encoder.get_mut();
        if buf.is_empty() {
            return Ok(vec![]);
        }
        self.compressed_buf = std::mem::take(buf);
        Ok(std::mem::take(&mut self.compressed_buf))
    }

    pub fn finish(self) -> Result<Vec<u8>> {
        let result = self.encoder.finish()?;
        Ok(result)
    }
}
