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
