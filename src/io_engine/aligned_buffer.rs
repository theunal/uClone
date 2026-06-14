use std::alloc::{alloc, dealloc, Layout};
use std::ptr::NonNull;

pub const BLOCK_SIZE: usize = 65536;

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
