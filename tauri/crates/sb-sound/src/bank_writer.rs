use crate::bank::{Chunk, Chunks, Object, Objects};
use crate::data::{Budget, Data};
use sb_io::{Error, Result};
use std::collections::{HashMap, HashSet};

/// New audio for a wem.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WwiseMediaReplacement<'a> {
    pub wem: &'a [u8],
    /// The plug-in ID of its codec, for the objects that play it.
    pub plugin_id: u32,
    /// The size of the streamed file that is replaced, or 0 if there is none. A bank that has less than that has only the
    /// start of the sound, even if the object that says so is in another bank.
    pub old_streamed_size: i32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct WwiseBankWriteResult {
    pub bytes: Vec<u8>,
    /// The number of wems that were replaced whole.
    pub media_replaced: usize,
    /// The number of wems of which the bank has only the start.
    pub prefixes_replaced: usize,
    /// The number of places in sound objects and music tracks that were changed.
    pub sources_patched: usize,
}

impl WwiseBankWriteResult {
    pub fn changed(&self) -> bool {
        self.media_replaced + self.prefixes_replaced + self.sources_patched > 0
    }
}

const DATA_ALIGNMENT: usize = 16;

/// Where an object says which wem it plays.
struct Source {
    /// Of the plug-in ID (u32).
    plugin_at: i64,
    stream_type: u8,
    source_id: u32,
    /// Of the wem's size (u32).
    size_at: i64,
}

/// Writes a bank with some of its wems replaced, by their IDs. Everything else stays as it is.
///
/// The bank gets the wems in the order they had, each at a multiple of 16 bytes. What plays them gets the new codec, and by
/// its stream type:
///
/// - 0, in the bank: the size of the new wem, also if it is in another bank.
/// - 1, streamed with its start in the bank: the size of that start. As much of the new wem goes into the bank as was
///   there of the old one.
/// - 2, streamed: nothing else. What the size means then isn't known.
///
/// The length that music tracks have for a wem isn't changed.
pub fn write_bank(data: &[u8], replace: &HashMap<u32, WwiseMediaReplacement>) -> Result<WwiseBankWriteResult> {
    let d = Data(data);
    let mut iter = Chunks::new(d);
    let chunks: Vec<Chunk> = iter.by_ref().collect::<Result<_>>()?;
    let tail = d.bytes(iter.position, d.len() - iter.position)?;

    let mut sources = Vec::new();
    let mut budget = d.budget();
    for chunk in chunks.iter().filter(|chunk| &chunk.id == b"HIRC") {
        read_sources(d, chunk, replace, &mut sources, &mut budget)?;
    }
    let prefetched: HashSet<u32> = sources.iter().filter(|s| s.stream_type == 1).map(|s| s.source_id).collect();

    let mut result =
        WwiseBankWriteResult { bytes: Vec::new(), media_replaced: 0, prefixes_replaced: 0, sources_patched: 0 };
    let mut new_sizes = HashMap::new();
    let mut new_media = None;
    let find = |id| chunks.iter().find(|chunk| &chunk.id == id);
    if let (Some(index), Some(media)) = (find(b"DIDX"), find(b"DATA")) {
        let mut new = NewMedia::default();
        for entry in (0..index.size / 12).map(|i| index.body + i * 12) {
            let id = d.u32(entry)?;
            let size = d.i32(entry + 8)?;
            let mut wem = d.bytes(media.body + i64::from(d.i32(entry + 4)?), size.into())?;
            if let Some(with) = replace.get(&id) {
                if prefetched.contains(&id) || with.old_streamed_size > 0 && size < with.old_streamed_size {
                    wem = &with.wem[..wem.len().min(with.wem.len())];
                    result.prefixes_replaced += 1;
                } else {
                    wem = with.wem;
                    result.media_replaced += 1;
                }
                new_sizes.insert(id, size32(wem.len())?);
            }
            new.add(id, wem);
        }
        new_media = Some(new);
    }

    let mut patched = data.to_vec();
    for source in &sources {
        let new = &replace[&source.source_id];
        let size = match source.stream_type {
            0 => Some(new_sizes.get(&source.source_id).copied().map_or_else(|| size32(new.wem.len()), Ok)?),
            1 => Some(match new_sizes.get(&source.source_id) {
                Some(&size) => size,
                None => d.i32(source.size_at)?.min(size32(new.wem.len())?),
            }),
            _ => None,
        };
        patch(&mut patched, source.plugin_at, new.plugin_id.to_le_bytes())?;
        if let Some(size) = size {
            patch(&mut patched, source.size_at, size.to_le_bytes())?;
        }
        result.sources_patched += 1;
    }

    let new_size = |chunk: &Chunk| match (&chunk.id, &new_media) {
        (b"DIDX", Some(media)) => media.index.len(),
        (b"DATA", Some(media)) => media.size,
        _ => chunk.size as usize,
    };
    let size = size32(chunks.iter().fold(tail.len(), |sum, chunk| sum.saturating_add(8 + new_size(chunk))))?;
    // In a damaged bank every entry of DIDX could have the same wem
    Budget::new(d.len() + replace.values().map(|new| new.wem.len() as i64).sum::<i64>()).take(size.into(), 0)?;

    let bytes = &mut result.bytes;
    bytes.reserve_exact(size as usize);
    for chunk in &chunks {
        bytes.extend(chunk.id);
        bytes.extend((new_size(chunk) as i32).to_le_bytes());
        match (&chunk.id, &new_media) {
            (b"DIDX", Some(media)) => bytes.extend(&media.index),
            (b"DATA", Some(media)) => {
                let start = bytes.len();
                for (offset, wem) in &media.wems {
                    bytes.resize(start + offset, 0);
                    bytes.extend(*wem);
                }
                bytes.resize(start + media.size, 0);
            }
            _ => bytes.extend(Data(&patched).bytes(chunk.body, chunk.size)?),
        }
    }
    bytes.extend(tail);
    Ok(result)
}

/// What the DIDX and DATA chunks get. The sizes are only right if they fit in 32 bits, which is checked before writing.
#[derive(Default)]
struct NewMedia<'a> {
    index: Vec<u8>,
    /// Those that aren't empty, with their place in DATA.
    wems: Vec<(usize, &'a [u8])>,
    /// Of DATA.
    size: usize,
}

impl<'a> NewMedia<'a> {
    fn add(&mut self, id: u32, wem: &'a [u8]) {
        let offset = self.size.next_multiple_of(DATA_ALIGNMENT);
        self.index.extend([id, offset as u32, wem.len() as u32].into_iter().flat_map(u32::to_le_bytes));
        self.size = offset + wem.len();
        if !wem.is_empty() {
            self.wems.push((offset, wem));
        }
    }
}

fn size32(size: usize) -> Result<i32> {
    i32::try_from(size).map_err(|_| Error::invalid_operation("The bank would be larger than 2 GB."))
}

fn patch(bytes: &mut [u8], at: i64, value: [u8; 4]) -> Result<()> {
    let place = usize::try_from(at).ok().and_then(|at| bytes.get_mut(at..)?.first_chunk_mut());
    *place.ok_or_else(|| Error::invalid_data(format!("The object at 0x{at:X} is cut short")))? = value;
    Ok(())
}

/// Finds the places that play a wem which is replaced. Sound objects (type 2) have one after their ID, music tracks (type
/// 11) a list after their ID and flags (u8). A place is u32 plug-in ID, u8 stream type, u32 ID of the wem and u32 size,
/// with one more byte in the list.
fn read_sources(
    d: Data,
    chunk: &Chunk,
    replace: &HashMap<u32, WwiseMediaReplacement>,
    sources: &mut Vec<Source>,
    budget: &mut Budget,
) -> Result<()> {
    let mut add = |at| {
        let source_id = d.u32(at + 5)?;
        if replace.contains_key(&source_id) {
            sources.push(Source { plugin_at: at, stream_type: d.u8(at + 4)?, source_id, size_at: at + 9 });
        }
        Ok::<_, Error>(())
    };
    for object in Objects::new(d, chunk.body, chunk.body + chunk.size, budget)? {
        let Object { kind, body, end } = object?;
        if kind == 2 && end - body >= 17 {
            add(body + 4)?;
        } else if kind == 11 && end - body >= 9 {
            let places = (body + 9..=end - 14).step_by(14);
            for (_, at) in (0..d.i32(body + 5)?.min(1000)).zip(places) {
                add(at)?;
            }
        }
    }
    Ok(())
}
