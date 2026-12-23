//! Damaged files can be read or fail with an error. None may panic, or take up a lot of memory.

mod common;

use common::{files, fixture, read};
use sb_sound::*;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::collections::HashMap;

const MEMORY_BASE: usize = 1 << 20;
const MEMORY_FACTOR: usize = 64;

/// Counts the memory each thread has in use, and the most it had.
struct Counting;

thread_local! {
    static IN_USE: Cell<isize> = const { Cell::new(0) };
    static PEAK: Cell<isize> = const { Cell::new(0) };
}

fn track(change: isize) {
    let in_use = IN_USE.get() + change;
    IN_USE.set(in_use);
    PEAK.set(PEAK.get().max(in_use));
}

// SAFETY: only passes on to the system allocator, and the counters don't allocate.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        track(layout.size() as isize);
        System.alloc(layout)
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        track(-(layout.size() as isize));
        System.dealloc(pointer, layout);
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// Checks that using the data takes no more memory than its size allows for.
fn limited<T>(data: &[u8], what: &str, action: impl FnOnce(&[u8]) -> T) -> T {
    let before = IN_USE.get();
    PEAK.set(before);
    let result = action(data);
    let used = (PEAK.get() - before) as usize;
    assert!(used <= MEMORY_BASE + MEMORY_FACTOR * data.len(), "{what} takes {used} bytes");
    result
}

#[test]
fn damaged_files_fail_cleanly() {
    // Xorshift, so every run makes the same changes
    let mut state = 0x9E3779B97F4A7C15u64;
    let mut random = |below: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> 16) as usize % below
    };

    for name in ["fsb", "fev", "bank", "wem", "info"].into_iter().flat_map(files) {
        let data = fixture(&format!("{name}.bin"));
        for i in 0..if data.is_empty() { 0 } else { 200 } {
            let mut damaged = data.clone();
            if i % 4 == 0 {
                damaged.truncate(random(data.len()));
            }
            for _ in 0..=random(3) {
                // Most counts and offsets are at the start
                let start_only = random(2) == 0;
                let place = random(if start_only { data.len().min(0x80) } else { data.len() });
                let value = [0, 1, i32::MAX, -1, i32::MIN, -5, 0x00FFFFFF, 0x10000, 0x55555556, random(256) as i32];
                let bytes = value[random(value.len())].to_le_bytes();
                for (to, from) in damaged.iter_mut().skip(place).zip(bytes) {
                    *to = from;
                }
            }
            limited(&damaged, &format!("{name} change {i}"), |data| read(&name, data));
        }
    }
}

fn ints(values: impl IntoIterator<Item = i32>) -> Vec<u8> {
    values.into_iter().flat_map(i32::to_le_bytes).collect()
}

fn chunk(id: &[u8; 4], body: &[u8]) -> Vec<u8> {
    [id, &(body.len() as i32).to_le_bytes(), body].concat()
}

/// A size that can't be right only ends its chunk.
#[test]
fn chunks_after_a_wrong_size_are_read() {
    let objects = [ints([1]), vec![0x99], ints([i32::MAX])].concat();
    let names = [ints([1, 1, 7]), b"\x04Init".to_vec()].concat();
    let data = [chunk(b"HIRC", &objects).repeat(3), chunk(b"STID", &names)].concat();
    assert_eq!(WwiseBank::read(&data).unwrap().bank_names[&7], "Init");
}

fn replace(id: u32, wem: &[u8]) -> HashMap<u32, WwiseMediaReplacement<'_>> {
    HashMap::from([(id, WwiseMediaReplacement { wem, plugin_id: 0x00040001, old_streamed_size: 0 })])
}

fn message<T>(result: sb_io::Result<T>) -> String {
    result.err().map(|e| e.to_string()).unwrap_or_default()
}

/// Every name could be the rest of the file, and every sample the same.
#[test]
fn overlapping_names_and_samples_fail() {
    const COUNT: i32 = 10_000;
    let text = vec![b'x'; 100_000];
    let strr = [ints([COUNT]), ints(0..COUNT), text.clone()].concat();
    let body = [b"FEV ".to_vec(), chunk(b"STRR", &strr), chunk(b"LGCY", &[])].concat();
    let data = chunk(b"RIFF", &body);
    assert!(message(limited(&data, "strings", FevFile::read_strings)).contains("overlap"));
    assert!(message(limited(&data, "a project", FevFile::read)).contains("overlap"));

    let data = [b"FSB4".to_vec(), ints([i32::MAX]), vec![0; 200]].concat();
    assert!(message(limited(&data, "samples", |data| FsbFile::read(data).map(drop))).contains("overlap"));

    let header = ints([1, COUNT, COUNT * 8, 1, 0, 15, 0, 0, 0, 0, 0, 0, 0, 0]);
    let table = ints((0..COUNT).map(|i| COUNT * 4 + i));
    let data = [b"FSB5".to_vec(), header, vec![0; COUNT as usize * 8], table, text].concat();
    assert!(message(limited(&data, "samples", |data| FsbFile::read(data).map(drop))).contains("overlap"));
}

/// A name that many definitions have is stored once.
#[test]
fn definitions_share_their_name() {
    const COUNT: i32 = 20_000;
    let strr = [ints([1, 0]), vec![b'x'; 60_001], vec![0]].concat();
    let first = [ints([COUNT, 0, 0, 1, 0, 100, 2]), b"a\0".to_vec(), ints([0, 0, 0])].concat();
    let lgcy = [first, ints([0, 0, 0].repeat(COUNT as usize - 1))].concat();
    let body = [b"FEV ".to_vec(), chunk(b"STRR", &strr), chunk(b"LGCY", &lgcy)].concat();
    let fev = limited(&chunk(b"RIFF", &body), "definitions", FevFile::read).unwrap();
    assert_eq!((fev.sound_defs.len(), fev.sound_defs[9].name.len()), (COUNT as usize, 60_001));
}

/// Every definition looks like the start of a table with as many definitions as the sound before it is long, and all these
/// tables break off at the same place.
#[test]
fn tables_that_break_off_are_read_once() {
    const COUNT: usize = 20_000;
    let strr = [ints([1, 0]), b"a\0".to_vec()].concat();
    let def = [ints([0, 0, 1, 0, 100, 2]), b"a\0".to_vec(), ints([0, 0, 200_000])].concat();
    let table = [ints([200_000]), def.repeat(COUNT), ints([-1, 0, 0, 0, 0, 0, 0, 0])].concat();
    let riff = chunk(b"RIFF", &[b"FEV ".to_vec(), chunk(b"STRR", &strr), chunk(b"LGCY", &table)].concat());

    let name = |text: &str| [ints([text.len() as i32 + 1]), text.as_bytes().to_vec(), vec![0]].concat();
    let def = [name("/a"), ints([0, 1, 0, 100]), name("a"), name("b"), ints([0, 200_000])].concat();
    let legacy = [b"FEV1".to_vec(), ints([0, 200_000]), def.repeat(COUNT), vec![0; 40]].concat();
    for data in [riff, legacy] {
        let fev = limited(&data, "a project", FevFile::read).unwrap();
        assert_eq!(fev.error.as_deref(), Some("Sound definitions: table not found"));
    }
}

/// The limits of C#, in files that are too large for the fixtures.
#[test]
fn tables_have_limits() {
    let strr = chunk(b"STRR", &[ints([1, 0]), b"a\0".to_vec()].concat());
    let riff = |first: i32, defs: i32| {
        let def = [ints([0, 0, first, 0, 100, 2]), b"a\0".to_vec(), ints([0, 0, 0])].concat();
        let waveforms = [ints([0, 100, 1]), vec![0], ints([0, 0, 0])].concat().repeat(first as usize - 1);
        let table = [ints([defs]), def, waveforms, ints([0, 0, 0].repeat(defs as usize - 1))].concat();
        chunk(b"RIFF", &[b"FEV ".to_vec(), strr.clone(), chunk(b"LGCY", &table)].concat())
    };
    let name = |text: &str| [ints([text.len() as i32 + 1]), text.as_bytes().to_vec(), vec![0]].concat();
    let legacy = |first: i32, defs: i32| {
        let waveforms = [ints([0, 100]), name("a"), name("b"), ints([0, 0])].concat().repeat(first as usize);
        let others = [name("a"), ints([0, 0])].concat().repeat(defs as usize - 1);
        [b"FEV1".to_vec(), ints([0, defs]), name("/a"), ints([0, first]), waveforms, others].concat()
    };
    let count = |data: Vec<u8>| {
        let fev = FevFile::read(&data).unwrap();
        fev.sound_defs.first().map(|def| (def.waveforms.len(), fev.sound_defs.len()))
    };
    let name_of_second = [name("a"), ints([0])].concat();
    for count_of_second in [4096, 4097] {
        let first = [ints([0, 0, 1, 0, 100, 2]), b"a\0".to_vec(), ints([0, 0, 0])].concat();
        let waveforms = [ints([0, 100, 1]), vec![0], ints([0, 0, 0])].concat().repeat(count_of_second as usize);
        let table = [ints([2]), first, ints([0, 0, count_of_second]), waveforms].concat();
        let riff = chunk(b"RIFF", &[b"FEV ".to_vec(), strr.clone(), chunk(b"LGCY", &table)].concat());
        let waveforms = [ints([0, 100]), name("a"), name("b"), ints([0, 0])].concat().repeat(count_of_second as usize);
        let second = [name_of_second.clone(), ints([count_of_second]), waveforms].concat();
        let legacy = [b"FEV1".to_vec(), ints([0, 2]), name("/a"), ints([0, 0]), second].concat();
        for data in [riff, legacy] {
            let is_read = !FevFile::read(&data).unwrap().sound_defs.is_empty();
            assert_eq!(is_read, count_of_second == 4096, "{count_of_second} waveforms in the second definition");
        }
    }
    for (first, defs) in [(4096, 1), (4097, 1), (1, 200_000), (1, 200_001)] {
        let expected = (first <= 4096 && defs <= 200_000).then_some((first as usize, defs as usize));
        assert_eq!(count(riff(first, defs)), expected, "{first} waveforms, {defs} definitions");
        assert_eq!(count(legacy(first, defs)), expected, "{first} waveforms, {defs} definitions in FEV1");
    }
}

/// C# runs out of stack.
#[test]
fn lists_can_be_nested_deeply() {
    let strr = chunk(b"STRR", &[ints([1, 0]), b"a\0".to_vec()].concat());
    let list = |inside: i32| [b"LIST".to_vec(), ints([4 + inside * 12 + strr.len() as i32]), b"list".to_vec()].concat();
    let lists = (0..200_000).rev().flat_map(list).collect();
    let data = chunk(b"RIFF", &[b"FEV ".to_vec(), lists, strr.clone()].concat());
    assert_eq!(FevFile::read_strings(&data).unwrap(), ["a".into()]);
}

/// A negative size leads back to the same objects.
#[test]
fn objects_in_a_circle_fail() {
    let object = [ints([i32::MAX]), vec![2], ints([-5]), vec![0; 40]].concat();
    let data = chunk(b"HIRC", &object);
    assert!(message(limited(&data, "a bank", WwiseBank::read)).contains("overlap"));
    assert!(message(limited(&data, "objects", |data| WwiseHirc::read(data, 8, 135))).contains("overlap"));
    assert!(message(limited(&data, "writing", |data| write_bank(data, &HashMap::new()))).contains("overlap"));
}

/// Every chunk could lead to the same objects or names.
#[test]
fn overlapping_chunks_fail() {
    const COUNT: i32 = 3_000;
    // The first object of each chunk ends where the events start
    let to_events = |i| chunk(b"HIRC", &[ints([COUNT + 1]), vec![0x99], ints([(COUNT - 1 - i) * 17 + 8])].concat());
    let events = (0..COUNT).flat_map(|id| [vec![4], ints([4, id])].concat()).collect::<Vec<_>>();
    let data = [(0..COUNT).flat_map(to_events).collect(), chunk(b"JUNK", &events)].concat();
    assert!(message(limited(&data, "events", WwiseBank::read)).contains("overlap"));

    // Each name has the start of the next chunk
    let names = |i| chunk(b"STID", &[ints([1, COUNT - i, 7]), vec![16]].concat());
    let data = (0..COUNT).flat_map(names).chain([0; 16]).collect::<Vec<_>>();
    assert!(message(limited(&data, "names", WwiseBank::read)).contains("overlap"));

    let track = [ints([1]), vec![11], ints([14009, 5]), vec![0], ints([1000]), vec![0; 2]].concat();
    let data = [chunk(b"HIRC", &track).repeat(COUNT as usize), chunk(b"JUNK", &[0; 14_009])].concat();
    assert!(message(limited(&data, "places", |data| write_bank(data, &replace(0, &[1])))).contains("overlap"));
}

/// Every entry could have all the data or the same new wem, and every DATA chunk gets all of it.
#[test]
fn overlapping_media_fail() {
    const COUNT: usize = 2_000;
    let wem = [1; 50_000];
    let bank = |entries, size, data: &[u8]| {
        [chunk(b"DIDX", &ints([7, 0, size].repeat(entries))), chunk(b"DATA", data)].concat()
    };
    for (data, wems) in [
        (bank(COUNT, 50_000, &wem), HashMap::new()),
        (bank(COUNT, 0, &[]), replace(7, &wem)),
        ([bank(1, 50_000, &wem), chunk(b"DATA", &[]).repeat(COUNT)].concat(), HashMap::new()),
    ] {
        assert!(message(limited(&data, "writing", |data| write_bank(data, &wems))).contains("overlap"));
    }
}

/// A clip count that is negative in 32 bits leads back to before the track. All of them could read the same list there.
#[test]
fn tracks_that_go_back_are_left_out() {
    const COUNT: i32 = 2_000;
    let list = [ints([0, COUNT]), vec![0; COUNT as usize * 12 + 2]].concat();
    let track = |i: i32| {
        let back = u64::from((-(list.len() as i32 + 22 + i * 20)) as u32);
        let clips = (0..44).map(|i| (i << 32) + back).find(|bytes| bytes % 44 == 0).unwrap() / 44;
        [vec![11], ints([15, i]), vec![0], ints([0, clips as i32]), vec![0; 2]].concat()
    };
    let data = [list.clone(), ints([COUNT]), (0..COUNT).flat_map(track).collect()].concat();
    let hirc = WwiseHirc::read(&data, list.len(), 135).unwrap();
    assert_eq!((hirc.nodes.len(), hirc.parse_errors), (0, COUNT as u32));
}

/// An event can have the same action again and again.
#[test]
fn repeated_actions_are_followed_once() {
    const SOUNDS: i32 = 3_000;
    const REPEATS: usize = 50_000;
    let object = |kind: u8, body: Vec<u8>| [vec![kind], ints([body.len() as i32]), body].concat();
    let parent = |id| [vec![0; 7], ints([id])].concat();
    let sound = |i| object(2, [ints([i + 10, 0x00040001]), vec![0], ints([i, 0]), vec![0], parent(1)].concat());
    let node = object(7, [ints([1]), parent(0)].concat());
    let action = object(3, [ints([2, 0x0001_0403]), vec![0; 2]].concat());
    let event = object(4, [ints([3, REPEATS as i32]), ints([2].repeat(REPEATS))].concat());
    let objects = [node, action, event, (0..SOUNDS).flat_map(sound).collect()].concat();
    let hirc = WwiseHirc::read(&[ints([SOUNDS + 3]), objects].concat(), 0, 120).unwrap();
    assert_eq!((hirc.parse_errors, hirc.events[0].action_ids.len()), (0, REPEATS));
    assert!(hirc.event_media(&hirc.events[0]).into_iter().eq(0..SOUNDS as u32));
}

/// Counts for which nothing could be there aren't tried.
#[test]
fn objects_with_impossible_counts_are_left_out() {
    let event = |id| [vec![4], ints([9, id]), vec![0x8F, 0xFF, 0xFF, 0xFF, 0x7F]].concat();
    let track = |id| [vec![11], ints([17, id]), vec![0], ints([0, 0, i32::MAX])].concat();
    let sources = |id| [vec![11], ints([9, id]), vec![0], ints([-1])].concat();
    let objects = [event(1), track(2), sources(3)].concat().repeat(20_000);
    let data = [ints([60_000]), objects].concat();
    let hirc = limited(&data, "objects", |data| WwiseHirc::read(data, 0, 135)).unwrap();
    assert_eq!((hirc.nodes.len(), hirc.events.len(), hirc.parse_errors), (0, 0, 60_000));
}

/// Every section could have all the banks, and every bank all the events.
#[test]
fn overlapping_bank_lists_fail() {
    const COUNT: i32 = 5_000;
    let info = |sections: i32, events| {
        let banks = 0x18 + sections * 0x20;
        let section = [vec![0; 16], ints([COUNT, 0, banks, 0])].concat().repeat(sections as usize);
        let bank = |i| ints([i, events, 0x18, 0]);
        let start = [b"SBI\0".to_vec(), ints([1, 0x18, 0, sections, 0])].concat();
        [start, section, (0..COUNT).flat_map(bank).collect()].concat()
    };
    assert!(message(limited(&info(1, COUNT), "events", SoundBanksInfo::read)).contains("overlap"));
    assert!(message(limited(&info(100, 0), "banks", SoundBanksInfo::read)).contains("don't fit"));
    // Lists that start a little later than the one before
    let mut random = 1u32;
    for (step, banks) in [(1, 15), (8, 15), (8, 100)] {
        const SIZE: i32 = 922_000;
        let start = 0x18 + 0x20 + banks * 16;
        let bank = |i| ints([i, (SIZE - start - banks * step) / 8, start + i * step, 0]);
        let data: Vec<u8> = [b"SBI\0".to_vec(), ints([1, 0x18, 0, 1, 0]), vec![0; 16], ints([banks, 0, 0x38, 0])]
            .into_iter()
            .chain((0..banks).map(bank))
            .flatten()
            .chain((start..SIZE).map(|_| {
                random = random.wrapping_mul(1664525).wrapping_add(1013904223);
                (random >> 24) as u8
            }))
            .collect();
        let message = message(limited(&data, "shifted lists", SoundBanksInfo::read));
        assert!(message.contains("overlap"), "{step} {banks}: {message}");
    }
    // Languages may have the same banks
    assert_eq!(limited(&info(10, 1), "banks", SoundBanksInfo::read).unwrap().bank_count, 10 * COUNT as usize);
}

/// C# writes question marks for them.
#[test]
fn chunks_keep_unusual_ids() {
    let data = [chunk(b"BKHD", &[0; 8]), chunk(&[0xFF, b'A', 0, 0x80], &[1, 2, 3])].concat();
    assert_eq!(write_bank(&data, &HashMap::new()).unwrap().bytes, data);
}
