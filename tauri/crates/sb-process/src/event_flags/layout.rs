//! Where the running game keeps its event flags (`EventFlagLayout.cs`).

use std::collections::{BTreeMap, HashMap};
use std::ops::RangeInclusive;

/// Chunks that are further apart than this are read one by one.
const MERGE_GAP: u64 = 4096;

/// The bit of a flag in its chunk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BitOrder {
    /// Bit 7 - n % 8 of byte n / 8: 1000 flags in 125 bytes (ER, NR, AC6), or 10,000 in 1250 (DS2S).
    Byte,
    /// Bit 31 - n % 32 of the number n / 32, each of 32 bits: 1000 flags in 128 bytes (DS1R, DS3, SDT).
    Dword,
}

/// The flags from `first` on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Chunk {
    pub first: i64,
    pub address: u64,
    /// In the snapshot.
    pub offset: usize,
    pub length: usize,
}

/// Chunks that are read together, with what is between them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Region {
    pub address: u64,
    pub offset: usize,
    pub length: usize,
}

/// The chunks of a game, each with its place in the snapshot that the monitor takes. It comes from tables in the game's
/// memory, so it is right for each version and each mod.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventFlagLayout {
    order: BitOrder,
    flags_per_chunk: u32,
    /// In the order of the snapshot, one for each address. Several ranges of flags can share one.
    chunks: Vec<Chunk>,
    regions: Vec<Region>,
    size: usize,
    by_first: HashMap<i64, usize>,
    firsts: Vec<i64>,
}

impl EventFlagLayout {
    /// `source` has the first flag, the address and the length of each chunk. A chunk can be shorter than `chunk_bytes`; the
    /// game doesn't store its last flags then.
    pub fn new(
        order: BitOrder,
        flags_per_chunk: u32,
        chunk_bytes: usize,
        source: impl IntoIterator<Item = (i64, u64, usize)>,
    ) -> Self {
        let mut by_address: BTreeMap<u64, (Vec<i64>, usize)> = BTreeMap::new();
        for (first, address, length) in source.into_iter().filter(|(_, address, length)| *address != 0 && *length > 0) {
            by_address.entry(address).or_insert_with(|| (Vec::new(), length.min(chunk_bytes))).0.push(first);
        }

        let (mut chunks, mut regions): (Vec<Chunk>, Vec<Region>) = (Vec::new(), Vec::new());
        let mut by_first = HashMap::new();
        let mut size = 0;
        for (address, (flags, length)) in by_address {
            let near = regions.last_mut().and_then(|region| {
                let gap = address.checked_sub(region.address + region.length as u64)?;
                (gap <= MERGE_GAP).then_some((region, gap as usize))
            });
            match near {
                Some((region, gap)) => {
                    size += gap;
                    region.length += gap + length;
                }
                None => regions.push(Region { address, offset: size, length }),
            }
            for first in &flags {
                by_first.entry(*first).or_insert(chunks.len());
            }
            chunks.push(Chunk { first: flags[0], address, offset: size, length });
            size += length;
        }
        let mut firsts: Vec<_> = by_first.keys().copied().collect();
        firsts.sort_unstable();
        Self { order, flags_per_chunk, chunks, regions, size, by_first, firsts }
    }

    pub fn chunks(&self) -> &[Chunk] {
        &self.chunks
    }

    pub fn regions(&self) -> &[Region] {
        &self.regions
    }

    /// Of the snapshot.
    pub fn size(&self) -> usize {
        self.size
    }

    pub fn flags_per_chunk(&self) -> u32 {
        self.flags_per_chunk
    }

    /// The chunk with a byte of the snapshot. None between two chunks.
    pub fn chunk_at(&self, index: usize) -> Option<&Chunk> {
        let after = self.chunks.partition_point(|chunk| chunk.offset <= index);
        self.chunks[..after].last().filter(|chunk| index < chunk.offset + chunk.length)
    }

    /// The byte of the snapshot and the bit in it. None when the game doesn't store the flag.
    pub fn locate(&self, flag: i64) -> Option<(usize, u8)> {
        let count = i64::from(self.flags_per_chunk);
        let chunk =
            &self.chunks[*self.by_first.get(&(flag.checked_sub(flag.rem_euclid(count))?)).filter(|_| flag >= 0)?];
        let n = (flag % count) as usize;
        let (at, mask) = match self.order {
            BitOrder::Byte => (n / 8, 0x80 >> (n % 8)),
            BitOrder::Dword => {
                let bit = 31 - n % 32;
                (n / 32 * 4 + bit / 8, 1 << (bit % 8))
            }
        };
        (at < chunk.length).then_some((chunk.offset + at, mask))
    }

    /// Where a byte of the snapshot is in the game.
    pub fn address_of(&self, index: usize) -> Option<u64> {
        self.chunk_at(index).map(|chunk| chunk.address + (index - chunk.offset) as u64)
    }

    /// The flag with this bit of a byte that is in the chunk. None for the bits after the last flag.
    pub fn flag_at(&self, chunk: &Chunk, index: usize, bit: usize) -> Option<i64> {
        let at = index.checked_sub(chunk.offset).filter(|at| *at < chunk.length)?;
        let n = match self.order {
            BitOrder::Byte => at * 8 + 7 - bit,
            BitOrder::Dword => at / 4 * 32 + 31 - (at % 4 * 8 + bit),
        };
        (n < self.flags_per_chunk as usize).then_some(chunk.first + n as i64)
    }

    pub fn is_on(&self, data: &[u8], flag: i64) -> bool {
        self.locate(flag).is_some_and(|(index, mask)| data.get(index).is_some_and(|byte| byte & mask != 0))
    }

    /// The first flags of the chunks that have any of these, in order.
    fn firsts_in(&self, range: &RangeInclusive<i64>) -> &[i64] {
        let last_of = |first: i64| first.saturating_add(i64::from(self.flags_per_chunk) - 1);
        let start = self.firsts.partition_point(|first| last_of(*first) < *range.start());
        let end = self.firsts.partition_point(|first| first <= range.end());
        self.firsts.get(start..end).unwrap_or_default()
    }

    /// The flags that the game stores in a range, in order. Not 0, which is none.
    pub fn stored<'a>(&'a self, range: &'a RangeInclusive<i64>) -> impl Iterator<Item = i64> + 'a {
        let flags = self.firsts_in(range).iter().flat_map(|first| *first..first + i64::from(self.flags_per_chunk));
        flags.filter(move |flag| *flag > 0 && range.contains(flag))
    }

    /// The flags of a range that are on in a snapshot, in order.
    pub fn on(&self, data: &[u8], range: &RangeInclusive<i64>) -> Vec<i64> {
        let mut flags = Vec::new();
        for first in self.firsts_in(range) {
            let chunk = &self.chunks[self.by_first[first]];
            let bytes = data.iter().enumerate().skip(chunk.offset).take(chunk.length);
            for (index, byte) in bytes.filter(|(_, byte)| **byte != 0) {
                let bits = (0..8).filter(|bit| byte & (1 << bit) != 0);
                let on = bits.filter_map(|bit| self.flag_at(chunk, index, bit));
                // Of the range that was asked for, when several share the chunk
                flags.extend(on.map(|flag| first + (flag - chunk.first)).filter(|flag| range.contains(flag)));
            }
        }
        flags.sort_unstable();
        flags
    }
}
