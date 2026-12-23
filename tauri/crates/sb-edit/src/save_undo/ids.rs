use std::collections::BTreeMap;
use std::ops::Range;

/// Turns the ids of a document's objects into the document's own index of them, and back: a Havok `ObjectId`, a slot of
/// rows. An index belongs to an object for as long as the document is open; the place of a row in its param, which
/// changes when others are added, isn't one.
///
/// ```
/// # use sb_edit::IdMap;
/// # let project = sb_contract::Project::new(sb_contract::ProjectId(1), Default::default());
/// let mut map = IdMap::default();
/// map.add(project.ids(3));                       // when it is loaded: 0, 1, 2
/// let four = project.new_id();
/// assert_eq!(map.add(four..four + 1), 3..4);     // when one is added
/// assert_eq!(map.index(four), Some(3));
/// assert_eq!(map.id(3), Some(four));
/// ```
#[derive(Debug, Clone, Default)]
pub struct IdMap {
    /// By id and by index at once, because both only go up.
    blocks: Vec<Block>,
    len: u32,
}

#[derive(Debug, Clone, Copy)]
struct Block {
    id: u32,
    index: u32,
    count: u32,
}

impl IdMap {
    /// Gives the next indices to a block of ids that was just taken from the project.
    ///
    /// # Panics
    /// When a block isn't newer than the ones before it.
    pub fn add(&mut self, ids: Range<u32>) -> Range<u32> {
        let (index, count) = (self.len, ids.end.saturating_sub(ids.start));
        if count == 0 {
            return index..index;
        }
        self.len += count;
        match self.blocks.last_mut() {
            Some(last) if last.id + last.count == ids.start => last.count += count,
            Some(last) => {
                assert!(last.id + last.count < ids.start, "ids are added in the order they are taken");
                self.blocks.push(Block { id: ids.start, index, count });
            }
            None => self.blocks.push(Block { id: ids.start, index, count }),
        }
        index..self.len
    }

    /// `None` for an id of another document.
    pub fn index(&self, id: u32) -> Option<u32> {
        let after = self.blocks.partition_point(|block| block.id <= id);
        let block = self.blocks.get(after.checked_sub(1)?)?;
        let offset = id - block.id;
        (offset < block.count).then(|| block.index + offset)
    }

    pub fn id(&self, index: u32) -> Option<u32> {
        let after = self.blocks.partition_point(|block| block.index <= index);
        let block = self.blocks.get(after.checked_sub(1)?)?;
        let offset = index - block.index;
        (offset < block.count).then(|| block.id + offset)
    }

    /// How many ids were added.
    pub fn len(&self) -> u32 {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }
}

/// What each block of ids belongs to, such as the document of a row. A part of a project has one for all its documents.
#[derive(Debug, Clone)]
pub struct IdBlocks<T>(BTreeMap<u32, (u32, T)>);

impl<T> Default for IdBlocks<T> {
    fn default() -> Self {
        Self(BTreeMap::new())
    }
}

impl<T> IdBlocks<T> {
    pub fn insert(&mut self, ids: Range<u32>, owner: T) {
        if !ids.is_empty() {
            self.0.insert(ids.start, (ids.end, owner));
        }
    }

    /// `None` when the document is closed.
    pub fn get(&self, id: u32) -> Option<&T> {
        let (_, (end, owner)) = self.0.range(..=id).next_back()?;
        (id < *end).then_some(owner)
    }

    /// Removes the blocks of owners that don't satisfy `keep`.
    pub fn retain(&mut self, keep: impl Fn(&T) -> bool) {
        self.0.retain(|_, (_, owner)| keep(owner));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_and_indices_of_several_blocks() {
        let mut map = IdMap::default();
        assert_eq!(map.index(0), None);
        assert_eq!(map.add(10..13), 0..3);
        assert_eq!(map.add(13..14), 3..4);
        assert_eq!(map.add(14..14), 4..4);
        assert_eq!(map.add(20..22), 4..6);
        assert_eq!((map.blocks.len(), map.len()), (2, 6));
        for (index, id) in [10, 11, 12, 13, 20, 21].into_iter().enumerate() {
            assert_eq!(map.id(index as u32), Some(id));
            assert_eq!(map.index(id), Some(index as u32));
        }
        assert_eq!([9, 14, 19, 22].map(|id| map.index(id)), [None; 4]);
        assert_eq!(map.id(6), None);
    }

    #[test]
    fn owners_of_blocks() {
        let mut blocks = IdBlocks::default();
        blocks.insert(5..8, 'a');
        blocks.insert(8..9, 'b');
        blocks.insert(20..22, 'a');
        assert_eq!(
            [4, 5, 7, 8, 9, 21, 22].map(|id| blocks.get(id).copied().unwrap_or('-')).iter().collect::<String>(),
            "-aab-a-"
        );
        blocks.retain(|owner| *owner != 'a');
        assert_eq!([5, 8, 21].map(|id| blocks.get(id).copied()), [None, Some('b'), None]);
    }
}
