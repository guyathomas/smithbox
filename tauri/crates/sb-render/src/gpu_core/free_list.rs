use std::collections::BTreeMap;

/// Hands out ranges of a buffer, without holding any memory itself. The first free block that is large enough is used,
/// oldest first, as `FreeListAllocator.cs` does.
#[derive(Debug)]
pub struct FreeList {
    capacity: u64,
    blocks: BTreeMap<u64, Block>,
    /// The free blocks by address, in the order they are tried
    free: Vec<u64>,
}

#[derive(Debug, Clone, Copy)]
struct Block {
    size: u64,
    free: bool,
}

impl FreeList {
    pub fn new(capacity: u64) -> Self {
        let mut list = Self { capacity: 0, blocks: BTreeMap::new(), free: Vec::new() };
        list.grow(capacity);
        list
    }

    pub fn capacity(&self) -> u64 {
        self.capacity
    }

    /// The start of `size` bytes at a multiple of `align`, or `None` when no free block is large enough
    pub fn alloc(&mut self, size: u64, align: u64) -> Option<u64> {
        if size == 0 {
            return None;
        }
        let (position, block, skipped) = self.free.iter().enumerate().find_map(|(position, &address)| {
            let skipped = address.next_multiple_of(align.max(1)) - address;
            let block = self.blocks[&address].size;
            (block >= skipped && block - skipped >= size).then_some((position, block, skipped))
        })?;

        let start = self.free.remove(position);
        let address = start + skipped;
        if skipped > 0 {
            self.insert_free(start, skipped);
        }
        self.blocks.insert(address, Block { size, free: false });
        let rest = block - skipped - size;
        if rest > 0 {
            self.insert_free(address + size, rest);
        }
        Some(address)
    }

    /// Gives back what [`FreeList::alloc`] returned. False, and nothing happens, if it isn't in use.
    pub fn free(&mut self, address: u64) -> bool {
        let Some(&Block { size, free: false }) = self.blocks.get(&address) else { return false };
        let before = self.blocks.range(..address).next_back().filter(|(_, b)| b.free).map(|(&a, b)| (a, b.size));
        let after = self.blocks.range(address + 1..).next().filter(|(_, b)| b.free).map(|(&a, b)| (a, b.size));

        self.blocks.remove(&address);
        let start = before.map_or(address, |(a, _)| a);
        let whole = before.map_or(0, |(_, s)| s) + size + after.map_or(0, |(_, s)| s);
        // A merged block keeps the later one's turn
        match (before, after) {
            (_, Some((after, _))) => {
                self.blocks.remove(&after);
                if before.is_some() {
                    self.free.retain(|&a| a != start);
                }
                if let Some(turn) = self.free.iter_mut().find(|a| **a == after) {
                    *turn = start;
                }
            }
            (Some(_), None) => {}
            (None, None) => self.free.push(start),
        }
        self.blocks.insert(start, Block { size: whole, free: true });
        true
    }

    /// The capacity with which [`FreeList::alloc`] can put this at the end. `None` for a number that is too large.
    pub fn capacity_for(&self, size: u64, align: u64) -> Option<u64> {
        let end =
            self.blocks.last_key_value().filter(|(_, block)| block.free).map_or(self.capacity, |(&start, _)| start);
        end.checked_next_multiple_of(align.max(1))?.checked_add(size)
    }

    /// Adds room at the end. What is in use stays where it is.
    pub fn grow(&mut self, capacity: u64) {
        let Some(added) = capacity.checked_sub(self.capacity).filter(|&added| added > 0) else { return };
        match self.blocks.last_entry() {
            Some(mut last) if last.get().free => last.get_mut().size += added,
            _ => self.insert_free(self.capacity, added),
        }
        self.capacity = capacity;
    }

    fn insert_free(&mut self, address: u64, size: u64) {
        self.blocks.insert(address, Block { size, free: true });
        self.free.push(address);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The blocks cover the buffer without gaps or overlaps, no two free ones touch, and `free` names each once
    fn check(list: &FreeList) {
        let (mut end, mut last_free) = (0, false);
        for (&address, block) in &list.blocks {
            assert_eq!(address, end);
            assert!(block.size > 0 && !(last_free && block.free), "{list:?}");
            (end, last_free) = (address + block.size, block.free);
        }
        assert_eq!(end, list.capacity);
        let mut free = list.free.clone();
        free.sort();
        assert!(free.iter().eq(list.blocks.iter().filter(|(_, b)| b.free).map(|(a, _)| a)));
    }

    #[test]
    fn random_use_never_overlaps() {
        let mut list = FreeList::new(1000);
        let mut used: Vec<u64> = Vec::new();
        let mut state = 7u64;
        let mut random = |below: u64| {
            state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            (state >> 33) % below
        };
        for step in 0..20_000 {
            if random(5) < 3 {
                let align = [1, 4, 48, 96][random(4) as usize];
                match list.alloc(1 + random(150), align) {
                    Some(address) => {
                        assert_eq!(address % align, 0);
                        used.push(address);
                    }
                    None if list.capacity() < 20_000 => list.grow(list.capacity() + 1 + random(300)),
                    None => {}
                }
            } else if !used.is_empty() {
                assert!(list.free(used.swap_remove(random(used.len() as u64) as usize)));
            }
            if step % 50 == 0 {
                check(&list);
            }
        }
        used.into_iter().for_each(|address| assert!(list.free(address)));
        check(&list);
        assert_eq!(list.free, [0]);
    }

    #[test]
    fn grows_by_what_is_needed() {
        let mut list = FreeList::new(100);
        let first = list.alloc(50, 1).unwrap();
        for (size, align, expected) in [(100, 1, 150), (100, 40, 180), (10, 60, 70)] {
            assert_eq!(list.capacity_for(size, align), Some(expected));
        }
        assert_eq!(list.capacity_for(u64::MAX, 4), None);
        list.grow(180);
        assert_eq!(list.alloc(100, 40), Some(80));
        assert_eq!(list.capacity_for(1, 1), Some(181));
        assert!(list.free(first));
        assert_eq!(list.capacity_for(1, 1), Some(181), "the start doesn't help");
    }

    #[test]
    fn refuses_what_makes_no_sense() {
        let mut list = FreeList::new(100);
        assert_eq!(list.alloc(0, 4), None);
        assert_eq!(list.alloc(101, 1), None);
        assert_eq!(list.alloc(u64::MAX, 4), None);
        let address = list.alloc(100, 4).unwrap();
        assert!(!list.free(address + 1));
        assert!(list.free(address));
        assert!(!list.free(address));
        assert_eq!(FreeList::new(0).alloc(1, 1), None);
    }
}
