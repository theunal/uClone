use crossbeam_channel::{bounded, Receiver, Sender};

use super::aligned_buffer::AlignedBuffer;

pub struct BlockTask {
    pub buffer: AlignedBuffer,
    pub sector_start: u64,
    pub len: usize,
}

pub struct IoRing {
    tx: Sender<BlockTask>,
    rx: Receiver<BlockTask>,
}

impl IoRing {
    pub fn new(capacity: usize) -> Self {
        let (tx, rx) = bounded(capacity);
        Self { tx, rx }
    }

    pub fn push(&self, task: BlockTask) -> Result<(), BlockTask> {
        self.tx.send(task).map_err(|e| e.into_inner())
    }

    pub fn pop(&self) -> Option<BlockTask> {
        self.rx.try_recv().ok()
    }

    pub fn pop_blocking(&self) -> Result<BlockTask, crossbeam_channel::RecvError> {
        self.rx.recv()
    }

    pub fn sender(&self) -> Sender<BlockTask> {
        self.tx.clone()
    }

    pub fn receiver(&self) -> Receiver<BlockTask> {
        self.rx.clone()
    }
}
