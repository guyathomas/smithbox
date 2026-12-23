use std::collections::BTreeSet;

/// Elements of the same size in one block of memory. Adding and removing elements doesn't move the others, so an
/// index stays valid until its element is removed.
#[derive(Debug, Clone, Default)]
pub(super) struct StridedByteArray {
    backing: Vec<u8>,
    stride: usize,
    count: usize,
    /// Removed elements, which are reused before the array grows. Always zeroed.
    free: BTreeSet<usize>,
}

impl StridedByteArray {
    pub fn new(stride: usize) -> Self {
        Self { stride, ..Self::default() }
    }

    pub fn with_capacity(capacity: usize, stride: usize) -> Self {
        Self { backing: Vec::with_capacity(capacity * stride), ..Self::new(stride) }
    }

    pub fn add_zeroed(&mut self) -> usize {
        if let Some(index) = self.free.pop_first() {
            return index;
        }
        self.count += 1;
        self.backing.resize(self.count * self.stride, 0);
        self.count - 1
    }

    pub fn remove(&mut self, index: usize) {
        self.element_mut(index).fill(0);
        self.free.insert(index);
    }

    pub fn clear(&mut self) {
        *self = Self::new(self.stride);
    }

    /// Indices only come from `add_zeroed`, and the rows drop theirs when they are removed, so they are in range.
    pub fn element(&self, index: usize) -> &[u8] {
        &self.backing[index * self.stride..(index + 1) * self.stride]
    }

    pub fn element_mut(&mut self, index: usize) -> &mut [u8] {
        &mut self.backing[index * self.stride..(index + 1) * self.stride]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn removed_elements_are_reused_and_zeroed() {
        let mut array = StridedByteArray::new(2);
        let indices: Vec<usize> = (0..3).map(|_| array.add_zeroed()).collect();
        assert_eq!(indices, [0, 1, 2]);
        for i in 0..3 {
            array.element_mut(i).fill(i as u8 + 1);
        }
        array.remove(1);
        assert_eq!(array.element(0), [1, 1]);
        assert_eq!(array.element(2), [3, 3]);
        assert_eq!(array.add_zeroed(), 1);
        assert_eq!(array.element(1), [0, 0]);
        assert_eq!(array.add_zeroed(), 3);
    }
}
