//! A pool of reusable buffers with a fixed number of idle buffers. Returned buffers beyond the cap are dropped,
//! so the memory a pool holds on to is bounded by its cap times the buffer size.

/// Idle buffers of one element type, at most `max` of them.
#[derive(Debug)]
pub struct BufferPool<T> {
    idle: Vec<Vec<T>>,
    max: usize,
}

impl<T: Default + Clone> BufferPool<T> {
    /// An empty pool that keeps at most `max` idle buffers.
    pub fn new(max: usize) -> Self {
        Self { idle: Vec::new(), max }
    }

    /// A buffer of `len` default values. An idle buffer is reused when there is one.
    pub fn take(&mut self, len: usize) -> Vec<T> {
        let mut buf = self.idle.pop().unwrap_or_default();
        buf.clear();
        buf.resize(len, T::default());
        buf
    }

    /// Hands a buffer back. It is kept while fewer than `max` buffers are idle, and dropped otherwise.
    pub fn give(&mut self, buf: Vec<T>) {
        if self.idle.len() < self.max {
            self.idle.push(buf);
        }
    }

    /// Number of idle buffers held right now.
    pub fn idle(&self) -> usize {
        self.idle.len()
    }

    /// Drops every idle buffer at once (window lost focus, or minimised).
    pub fn clear(&mut self) {
        self.idle.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn returned_buffers_are_reused_with_their_capacity() {
        let mut pool: BufferPool<f32> = BufferPool::new(2);
        let first = pool.take(1024);
        let capacity = first.capacity();
        pool.give(first);
        assert_eq!(pool.idle(), 1);
        let again = pool.take(8);
        assert_eq!(again.len(), 8);
        assert!(again.iter().all(|&v| v == 0.0));
        assert_eq!(again.capacity(), capacity);
        assert_eq!(pool.idle(), 0);
    }

    #[test]
    fn pool_keeps_at_most_its_cap_of_idle_buffers() {
        let mut pool: BufferPool<u8> = BufferPool::new(2);
        for _ in 0..5 {
            pool.give(vec![0u8; 16]);
        }
        assert_eq!(pool.idle(), 2);
        pool.clear();
        assert_eq!(pool.idle(), 0);
    }

    #[test]
    fn zero_cap_keeps_nothing() {
        let mut pool: BufferPool<u16> = BufferPool::new(0);
        pool.give(vec![1u16; 4]);
        assert_eq!(pool.idle(), 0);
        assert_eq!(pool.take(3), vec![0u16; 3]);
    }
}
