//! Fixed-capacity ring buffer for sampling history.

/// A preallocated circular buffer of `SamplePoint`s (or any `T`).
///
/// Memory is allocated once at construction and never grows: once full, a push
/// overwrites the oldest point. `next_seq` keeps increasing so callers can use
/// a globally monotonic sequence number instead of a wrapping array index.
#[derive(Debug, Clone)]
pub struct RingBuffer<T> {
    buf: Vec<T>,
    head: usize,
    len: usize,
    next_seq: u64,
    total_count: u64,
}

impl<T> RingBuffer<T> {
    /// Creates a buffer with `capacity` slots. The caller fills slots via
    /// `push`; unwritten slots are never handed out by `range`/`iter`.
    pub fn new(capacity: usize) -> Self {
        assert!(capacity > 0, "ring capacity must be positive");
        Self {
            buf: Vec::with_capacity(capacity),
            head: 0,
            len: 0,
            next_seq: 0,
            total_count: 0,
        }
    }

    /// Appends a point, overwriting the oldest one once full.
    pub fn push(&mut self, value: T) {
        if self.len < self.buf.capacity() {
            self.buf.push(value);
            self.len += 1;
        } else {
            self.buf[self.head] = value;
        }
        self.head = (self.head + 1) % self.buf.capacity();
        self.next_seq = self.next_seq.wrapping_add(1);
        self.total_count = self.total_count.wrapping_add(1);
    }

    /// Number of points currently retained (never exceeds capacity).
    pub fn len(&self) -> usize {
        self.len
    }

    #[allow(dead_code)]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn capacity(&self) -> usize {
        self.buf.capacity()
    }

    /// Sequence number that will be assigned to the next pushed point.
    pub fn next_seq(&self) -> u64 {
        self.next_seq
    }

    /// Sequence number of the oldest retained point.
    pub fn oldest_seq(&self) -> u64 {
        self.next_seq - self.len as u64
    }

    /// Cumulative number of pushes, independent of `len()`.
    pub fn total_count(&self) -> u64 {
        self.total_count
    }

    /// Maps a global sequence number to a physical slot, if retained.
    fn slot_of(&self, seq: u64) -> Option<usize> {
        if seq < self.oldest_seq() || seq >= self.next_seq {
            return None;
        }
        let from_oldest = (seq - self.oldest_seq()) as usize;
        let start = if self.len < self.capacity() {
            0
        } else {
            self.head
        };
        Some((start + from_oldest) % self.capacity())
    }

    /// Returns points with `seq_from <= seq < seq_to`, clipped to what is
    /// retained. Handles the wrap-around boundary correctly.
    pub fn range(&self, seq_from: u64, seq_to: u64) -> Vec<&T> {
        let start = seq_from.max(self.oldest_seq());
        let end = seq_to.min(self.next_seq);
        if start >= end {
            return Vec::new();
        }
        (start..end)
            .filter_map(|seq| self.slot_of(seq).map(|slot| &self.buf[slot]))
            .collect()
    }

    /// The most recently pushed point, if any.
    pub fn latest(&self) -> Option<&T> {
        if self.len == 0 {
            return None;
        }
        let slot = (self.head + self.capacity() - 1) % self.capacity();
        self.buf.get(slot)
    }

    /// Iterates retained points from oldest to newest.
    pub fn iter(&self) -> impl Iterator<Item = &T> {
        let start = if self.len < self.capacity() {
            0
        } else {
            self.head
        };
        (0..self.len).map(move |offset| &self.buf[(start + offset) % self.capacity()])
    }

    pub fn clear(&mut self) {
        self.buf.clear();
        self.head = 0;
        self.len = 0;
        self.next_seq = 0;
        self.total_count = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_buffer_has_no_points() {
        let ring: RingBuffer<u32> = RingBuffer::new(4);
        assert!(ring.is_empty());
        assert_eq!(ring.len(), 0);
        assert_eq!(ring.latest(), None);
        assert_eq!(ring.next_seq(), 0);
        assert_eq!(ring.oldest_seq(), 0);
        assert!(ring.range(0, 10).is_empty());
    }

    #[test]
    fn pushes_before_full_are_in_order() {
        let mut ring = RingBuffer::new(4);
        for value in [10, 20, 30] {
            ring.push(value);
        }
        assert_eq!(ring.iter().copied().collect::<Vec<_>>(), [10, 20, 30]);
        assert_eq!(ring.latest(), Some(&30));
        assert_eq!(ring.next_seq(), 3);
        assert_eq!(ring.oldest_seq(), 0);
    }

    #[test]
    fn overwrite_keeps_seq_and_total_monotonic() {
        let mut ring = RingBuffer::new(4);
        for value in 0..6u32 {
            ring.push(value);
        }
        assert_eq!(ring.len(), 4);
        assert_eq!(ring.iter().copied().collect::<Vec<_>>(), [2, 3, 4, 5]);
        assert_eq!(ring.next_seq(), 6);
        assert_eq!(ring.oldest_seq(), 2);
        assert_eq!(ring.total_count(), 6);
        assert_eq!(ring.latest(), Some(&5));
    }

    #[test]
    fn range_crosses_wrap_and_clips_to_retained() {
        let mut ring = RingBuffer::new(4);
        for value in 0..10u32 {
            ring.push(value);
        }
        // retained: seq 6..10 -> values 6,7,8,9
        let values: Vec<u32> = ring.range(0, 100).into_iter().copied().collect();
        assert_eq!(values, [6, 7, 8, 9]);
        let tail: Vec<u32> = ring.range(8, 12).into_iter().copied().collect();
        assert_eq!(tail, [8, 9]);
        assert!(ring.range(0, 5).is_empty());
        assert!(ring.range(9, 9).is_empty());
    }

    #[test]
    fn clear_resets_everything() {
        let mut ring = RingBuffer::new(3);
        ring.push(1);
        ring.push(2);
        ring.clear();
        assert!(ring.is_empty());
        assert_eq!(ring.next_seq(), 0);
        assert_eq!(ring.total_count(), 0);
        assert_eq!(ring.latest(), None);
    }

    #[test]
    fn capacity_is_never_exceeded() {
        let mut ring = RingBuffer::new(8);
        for value in 0..1000u32 {
            ring.push(value);
            assert!(ring.len() <= 8);
            assert!(ring.buf.len() <= 8);
        }
        assert_eq!(
            ring.iter().copied().collect::<Vec<_>>(),
            (992..1000).collect::<Vec<_>>()
        );
    }
}
