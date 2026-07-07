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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_default_level() {
        assert_eq!(CompressionMode::default(), CompressionMode::Bulk(3));
    }

    #[test]
    fn test_level() {
        assert_eq!(CompressionMode::Bulk(1).level(), 1);
        assert_eq!(CompressionMode::Bulk(22).level(), 22);
    }

    #[test]
    fn test_clone_debug() {
        let mode = CompressionMode::Bulk(5);
        let cloned = mode;
        assert_eq!(mode, cloned);
        assert_eq!(format!("{:?}", mode), "Bulk(5)");
    }
}
