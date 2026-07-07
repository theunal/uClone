use blake3::Hasher;
use std::sync::Mutex;

pub struct Blake3Engine {
    hasher: Mutex<Hasher>,
}

impl Blake3Engine {
    pub fn new() -> Self {
        Self {
            hasher: Mutex::new(Hasher::new()),
        }
    }

    pub fn update(&self, data: &[u8]) {
        let mut hasher = self.hasher.lock().unwrap();
        hasher.update(data);
    }

    pub fn finalize(&self) -> String {
        let hasher = self.hasher.lock().unwrap();
        let hash = hasher.finalize();
        hash.to_hex().to_string()
    }

    pub fn reset(&self) {
        let mut hasher = self.hasher.lock().unwrap();
        *hasher = Hasher::new();
    }

    pub fn hash_slice(data: &[u8]) -> String {
        let hash = Hasher::new().update(data).finalize();
        hash.to_hex().to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_hash_slice() {
        let hash = Blake3Engine::hash_slice(b"hello world");
        assert_eq!(hash.len(), 64);
        assert!(hash.chars().all(|c| c.is_ascii_hexdigit()));
    }

    #[test]
    fn test_hash_deterministic() {
        let h1 = Blake3Engine::hash_slice(b"test data");
        let h2 = Blake3Engine::hash_slice(b"test data");
        assert_eq!(h1, h2);
    }

    #[test]
    fn test_hash_different_data() {
        let h1 = Blake3Engine::hash_slice(b"data a");
        let h2 = Blake3Engine::hash_slice(b"data b");
        assert_ne!(h1, h2);
    }

    #[test]
    fn test_update_finalize() {
        let engine = Blake3Engine::new();
        engine.update(b"hello ");
        engine.update(b"world");
        let hash = engine.finalize();
        assert_eq!(hash.len(), 64);
    }

    #[test]
    fn test_reset() {
        let engine = Blake3Engine::new();
        engine.update(b"first");
        let h1 = engine.finalize();
        engine.reset();
        engine.update(b"first");
        let h2 = engine.finalize();
        assert_eq!(h1, h2);
    }

    #[test]
    fn test_empty() {
        let hash = Blake3Engine::hash_slice(b"");
        assert_eq!(hash.len(), 64);
        let engine = Blake3Engine::new();
        let hash2 = engine.finalize();
        assert_eq!(hash, hash2);
    }

    #[test]
    fn test_thread_safety() {
        let engine = Blake3Engine::new();
        let h1 = std::thread::scope(|s| {
            let h1 = s.spawn(|| {
                engine.update(b"thread 1");
                engine.finalize()
            });
            let h2 = s.spawn(|| {
                engine.update(b"thread 2");
                engine.finalize()
            });
            (h1.join().unwrap(), h2.join().unwrap())
        });
        assert_ne!(h1.0, h1.1);
    }
}
