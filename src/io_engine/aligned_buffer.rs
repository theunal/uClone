use std::alloc::{alloc, dealloc, Layout};
use std::ptr::NonNull;

pub const BLOCK_SIZE: usize = 65536;

#[derive(Debug)]
pub struct AlignedBuffer {
    ptr: NonNull<u8>,
    layout: Layout,
}

impl AlignedBuffer {
    pub fn new() -> Self {
        let layout = Layout::from_size_align(BLOCK_SIZE, 4096).unwrap();
        let ptr = unsafe { NonNull::new(alloc(layout)).expect("aligned alloc failed") };
        Self { ptr, layout }
    }

    pub fn new_zeroed() -> Self {
        let layout = Layout::from_size_align(BLOCK_SIZE, 4096).unwrap();
        let ptr = unsafe {
            let ptr = alloc(layout);
            if ptr.is_null() {
                panic!("aligned alloc failed");
            }
            std::ptr::write_bytes(ptr, 0, BLOCK_SIZE);
            NonNull::new(ptr).unwrap()
        };
        Self { ptr, layout }
    }

    pub fn as_slice(&self) -> &[u8] {
        unsafe { std::slice::from_raw_parts(self.ptr.as_ptr(), BLOCK_SIZE) }
    }

    pub fn as_mut_slice(&mut self) -> &mut [u8] {
        unsafe { std::slice::from_raw_parts_mut(self.ptr.as_ptr(), BLOCK_SIZE) }
    }

    pub fn as_ptr(&self) -> *const u8 {
        self.ptr.as_ptr()
    }

    pub fn as_mut_ptr(&mut self) -> *mut u8 {
        self.ptr.as_ptr()
    }

    pub fn len(&self) -> usize {
        BLOCK_SIZE
    }
}

unsafe impl Send for AlignedBuffer {}
unsafe impl Sync for AlignedBuffer {}

impl Drop for AlignedBuffer {
    fn drop(&mut self) {
        unsafe { dealloc(self.ptr.as_ptr(), self.layout) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_new_allocation() {
        let buf = AlignedBuffer::new();
        assert_eq!(buf.len(), BLOCK_SIZE);
        assert!(!buf.as_ptr().is_null());
    }

    #[test]
    fn test_new_zeroed() {
        let buf = AlignedBuffer::new_zeroed();
        assert_eq!(buf.len(), BLOCK_SIZE);
        for byte in buf.as_slice() {
            assert_eq!(*byte, 0);
        }
    }

    #[test]
    fn test_write_and_read() {
        let mut buf = AlignedBuffer::new();
        let data = [0xAB; 4096];
        buf.as_mut_slice()[..4096].copy_from_slice(&data);
        assert_eq!(&buf.as_slice()[..4096], &data);
    }

    #[test]
    fn test_alignment_4096() {
        let buf = AlignedBuffer::new();
        let addr = buf.as_ptr() as usize;
        assert_eq!(addr % 4096, 0, "Pointer must be 4096-byte aligned");
    }

    #[test]
    fn test_send_sync() {
        fn assert_send<T: Send>() {}
        fn assert_sync<T: Sync>() {}
        assert_send::<AlignedBuffer>();
        assert_sync::<AlignedBuffer>();
    }

    #[test]
    fn test_drop_does_not_crash() {
        let buf = AlignedBuffer::new();
        drop(buf);
    }
}
