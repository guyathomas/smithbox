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
    let bank = |i| ints([i, COUNT, 0x18, 0]);
    let start = [b"SBI\0".to_vec(), ints([1, 0x18, 0, 1, 0]), vec![0; 16], ints([COUNT, 0, 0x38, 0])].concat();
    let data = [start, (0..COUNT).flat_map(bank).collect()].concat();
    assert!(message(limited(&data, "banks", SoundBanksInfo::read)).contains("don't fit"));
}

/// C# writes question marks for them.
#[test]
fn chunks_keep_unusual_ids() {
    let data = [chunk(b"BKHD", &[0; 8]), chunk(&[0xFF, b'A', 0, 0x80], &[1, 2, 3])].concat();
    assert_eq!(write_bank(&data, &HashMap::new()).unwrap().bytes, data);
}
