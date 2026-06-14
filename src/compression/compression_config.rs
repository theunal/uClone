#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompressionMode {
    Bulk(i32),
}

impl Default for CompressionMode {
    fn default() -> Self {
        CompressionMode::Bulk(3)
    }
}

impl CompressionMode {
    pub fn level(&self) -> i32 {
        match self {
            CompressionMode::Bulk(l) => *l,
        }
    }
}
