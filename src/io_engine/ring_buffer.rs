use crossbeam_channel::{bounded, Receiver, Sender};

use super::aligned_buffer::AlignedBuffer;

#[derive(Debug)]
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::io_engine::aligned_buffer::AlignedBuffer;

    fn dummy_task(sector: u64) -> BlockTask {
        let mut buf = AlignedBuffer::new();
        buf.as_mut_slice()[..8].copy_from_slice(&sector.to_le_bytes());
        BlockTask {
            buffer: buf,
            sector_start: sector,
            len: 8,
        }
    }

    #[test]
    fn test_push_pop() {
        let ring = IoRing::new(4);
        let task = dummy_task(100);
        assert!(ring.push(task).is_ok());
        let popped = ring.pop();
        assert!(popped.is_some());
        assert_eq!(popped.unwrap().sector_start, 100);
    }

    #[test]
    fn test_pop_empty() {
        let ring = IoRing::new(4);
        assert!(ring.pop().is_none());
    }

    #[test]
    fn test_pop_blocking() {
        let ring = IoRing::new(4);
        let task = dummy_task(200);
        ring.push(task).unwrap();
        let popped = ring.pop_blocking().unwrap();
        assert_eq!(popped.sector_start, 200);
    }

    #[test]
    fn test_sender_receiver() {
        let ring = IoRing::new(4);
        let tx = ring.sender();
        let rx = ring.receiver();
        tx.send(dummy_task(1)).unwrap();
        let task = rx.recv().unwrap();
        assert_eq!(task.sector_start, 1);
    }

    #[test]
    fn test_capacity() {
        let ring = IoRing::new(2);
        ring.push(dummy_task(0)).unwrap();
        ring.push(dummy_task(1)).unwrap();
        // third push should fail on non-blocking try_send
        let result = ring.tx.try_send(dummy_task(2));
        assert!(result.is_err());
    }

    #[test]
    fn test_send_recv_across_threads() {
        let ring = IoRing::new(64);
        let tx = ring.sender();
        let rx = ring.receiver();

        let producer = std::thread::spawn(move || {
            for i in 0..10 {
                tx.send(dummy_task(i)).unwrap();
            }
        });

        let consumer = std::thread::spawn(move || {
            let mut count = 0;
            while let Ok(task) = rx.recv() {
                assert_eq!(task.sector_start, count);
                count += 1;
                if count == 10 {
                    break;
                }
            }
            count
        });

        producer.join().unwrap();
        assert_eq!(consumer.join().unwrap(), 10);
    }
}
