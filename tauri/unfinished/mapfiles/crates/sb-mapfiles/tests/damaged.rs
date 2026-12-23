//! Files that are cut short or damaged fail with an error, as they do in C#. None may panic, or take up a lot of memory.

use sb_io::{SoulsFile, Writer};
use sb_mapfiles::*;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::path::PathBuf;

const FOLDERS: [&str; 18] = [
    "acb",
    "aip",
    "aith",
    "breakgeom",
    "breakobj",
    "breakobj2",
    "btpb",
    "clm2",
    "edge",
    "fvb",
    "grass",
    "hkxpwv",
    "ivinfo",
    "mfr",
    "mpw",
    "msld",
    "nojumpwall",
    "wall",
];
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

fn fixtures() -> PathBuf {
    [env!("CARGO_MANIFEST_DIR"), "tests", "fixtures"].iter().collect()
}

/// What the generator notes: a hash of what is written after reading the file, and a '+' if it looks like the format. The
/// error is there to tell a difference that is meant from one that isn't.
fn outcome<T: SoulsFile>(data: &[u8], lenient: bool) -> (String, String) {
    let matches = if T::is(data) { "+" } else { "" };
    let (outcome, error) = match T::from_bytes_with(data, lenient) {
        Err(e) => ("unreadable".to_owned(), e.to_string()),
        Ok(file) => match file.to_bytes() {
            Err(e) => ("unwritable".to_owned(), e.to_string()),
            Ok(written) => {
                let hash = written.iter().fold(2166136261u32, |h, &b| (h ^ u32::from(b)).wrapping_mul(16777619));
                (format!("{hash:08X}"), String::new())
            }
        },
    };
    (outcome + matches, error)
}

fn outcome_of(name: &str, data: &[u8], lenient: bool) -> (String, String) {
    let outcome = match name.split('/').next().unwrap() {
        "acb" => outcome::<Acb>,
        "aip" => outcome::<Aip>,
        "aith" => outcome::<Aith>,
        "breakgeom" => outcome::<BreakGeom>,
        "breakobj" => outcome::<BreakObj>,
        "breakobj2" => outcome::<BreakObj2>,
        "btpb" => outcome::<Btpb>,
        "clm2" => outcome::<Clm2>,
        "edge" => outcome::<Edge>,
        "fvb" => outcome::<Fvb>,
        "grass" => outcome::<Grass>,
        "hkxpwv" => outcome::<Hkxpwv>,
        "ivinfo" => outcome::<IvInfo>,
        "mfr" => outcome::<Mfr>,
        "mpw" => outcome::<Mpw>,
        "msld" => outcome::<Msld>,
        "nojumpwall" => outcome::<NoJumpWall>,
        "wall" => outcome::<Wall>,
        _ => panic!("{name} has no type"),
    };
    outcome(data, lenient)
}

/// Reads data and returns the most memory it took, and what came of it.
fn measure(name: &str, data: &[u8], lenient: bool) -> (usize, String) {
    let before = IN_USE.get();
    PEAK.set(before);
    let (outcome, error) = outcome_of(name, data, lenient);
    ((PEAK.get() - before) as usize, if error.is_empty() { outcome } else { error })
}

/// C# cuts 64-bit offsets and counts to their lower half, and so reads files that point to nowhere.
fn is_beyond_32_bits(error: &str) -> bool {
    let numbers = error.split([' ', ')']).filter_map(|word| u64::from_str_radix(word.strip_prefix("0x")?, 16).ok());
    numbers.max().is_some_and(|number| number > i32::MAX as u64)
}

/// Makes the same changes as the C# generator, and compares what comes of them.
#[test]
fn damaged_files_match() {
    let list = std::fs::read_to_string(fixtures().join("damaged.txt")).unwrap();
    let (mut name, mut data) = ("", Vec::new());
    let (mut count, mut written) = (0, 0);
    let mut wrong = Vec::new();
    for line in list.lines() {
        if let Some(next) = line.strip_prefix('>') {
            name = next;
            data = std::fs::read(fixtures().join(format!("{name}.bin"))).unwrap();
            continue;
        }
        let words: Vec<&str> = line.split(' ').collect();
        let position = usize::from_str_radix(words[0], 16).unwrap();
        let mut damaged = data.clone();
        if words[1] == "cut" {
            damaged.truncate(position);
        } else {
            damaged[position] = u8::from_str_radix(words[1], 16).unwrap();
        }
        let (actual, error) = outcome_of(name, &damaged, words.len() == 4);
        count += 1;
        let failed = |outcome: &str| outcome.starts_with("un");
        written += usize::from(!failed(&actual));
        let same = words[2] == actual
            || words[2].ends_with('+') == actual.ends_with('+')
                && failed(&actual)
                && (failed(words[2]) || is_beyond_32_bits(&error));
        if !same {
            wrong.push(format!("{name} {line}: {actual} {error}"));
        }
    }
    assert!(wrong.is_empty(), "{} of {count} differ:\n{}", wrong.len(), wrong.join("\n"));
    assert!(written > 1000, "only {written} of {count} files could be read");
}

/// Cuts every file short and changes it all over. Whatever comes of it, nothing may panic or take up a lot of memory.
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

    let mut files = 0;
    for folder in FOLDERS {
        let mut paths: Vec<_> =
            std::fs::read_dir(fixtures().join(folder)).unwrap().map(|f| f.unwrap().path()).collect();
        paths.sort();
        for path in paths.iter().filter(|p| p.extension().is_some_and(|e| e == "bin")) {
            let data = std::fs::read(path).unwrap();
            if data.is_empty() {
                continue;
            }
            files += 1;
            for i in 0..400 {
                let mut damaged = data.clone();
                if i % 4 == 0 {
                    damaged.truncate(random(data.len()));
                } else {
                    for _ in 0..=random(3) {
                        // Most counts and offsets are at the start
                        let start_only = random(2) == 0;
                        let place = random(if start_only { data.len().min(0x60) } else { data.len() });
                        match random(3) {
                            0 => damaged[place] ^= 1 << random(8),
                            1 => damaged[place] = random(256) as u8,
                            _ => {
                                let value = [0, 1, 0x7FFFFFFF, -1, i32::MIN, 0x00FFFFFF, 0x10000][random(7)];
                                let bytes = if random(2) == 0 { value.to_le_bytes() } else { value.to_be_bytes() };
                                let end = (place / 4 * 4 + 4).min(data.len());
                                let start = place / 4 * 4;
                                damaged[start..end].copy_from_slice(&bytes[..end - start]);
                            }
                        }
                    }
                }
                let (used, _) = measure(folder, &damaged, i % 5 == 0);
                let limit = MEMORY_BASE + MEMORY_FACTOR * data.len();
                assert!(used <= limit, "{} change {i} takes {used} bytes", path.display());
            }
        }
    }
    assert!(files > 80);
}

/// Asserts that a file fails for referring to the same data too often, without taking up a lot of memory.
#[track_caller]
fn assert_too_much(name: &str, bw: Writer) {
    let data = bw.finish().unwrap();
    let (used, outcome) = measure(name, &data, false);
    assert!(outcome.contains("too many times"), "{outcome}");
    assert!(used <= MEMORY_FACTOR * data.len(), "{used} bytes for {}", data.len());
}

const COUNT: i32 = 4000;

/// Without a limit these would all take the square of their size.
#[test]
fn shared_data_is_limited() {
    // Each asset has the same long path
    let mut bw = Writer::new(false);
    let paths = 0x10 + COUNT * (4 + 0x10);
    bw.write_ascii("ACB\0", false);
    bw.write_i32s(&[0x102, COUNT, 0]);
    (0..COUNT).for_each(|i| bw.write_i32(0x10 + COUNT * 4 + i * 0x10));
    (0..COUNT).for_each(|_| bw.write_i32s(&[paths, paths, 1, 0]));
    bw.write_utf16(&"a".repeat(0x4000), true);
    assert_too_much("acb", bw);

    // Each asset has the same pieces
    let mut bw = Writer::new(false);
    bw.write_ascii("BOEG", false);
    bw.write_i32s(&[0, COUNT, 0]);
    (0..COUNT).for_each(|_| bw.write_i64s(&[0, i64::from(0x10 + COUNT * 0x10)]));
    bw.write_bytes(&[1 | 0x1F << 3, 0xFB, 0xFF]);
    bw.write_u64s(&[0; BreakPieces::MAX_PIECES]);
    assert_too_much("breakgeom", bw);

    // Each mesh has the headers of the other meshes as its entries
    let mut bw = Writer::new(false);
    bw.write_ascii("CLM2", false);
    bw.write_i32s(&[0, 0x10001, 0, 0, COUNT, 0x28, 0, 0, 0x28]);
    (0..COUNT).for_each(|_| bw.write_i32s(&[0, COUNT * 4, 0x28, 0]));
    assert_too_much("clm2", bw);

    // Each group has the same probes
    let mut bw = Writer::new(false);
    bw.write_i32s(&[2, 1, COUNT, 0x1C * COUNT, 0, 0x40, 0x1C]);
    bw.write_i32s(&[0; 8]);
    bw.write_pattern(0x1C * COUNT as usize, 0);
    for _ in 0..COUNT {
        bw.write_i32s(&[0, 0, COUNT]);
        bw.write_i32s(&[0; 13]);
    }
    assert_too_much("btpb", bw);

    // Each volume has the same properties
    let mut bw = Writer::new(false);
    bw.write_i32s(&[1, 1, COUNT, COUNT * 0x10, 0, 0x60]);
    bw.write_i32s(&[0; 9]);
    bw.write_pattern(COUNT as usize * 0x10, 0);
    for _ in 0..COUNT {
        bw.write_i32s(&[0; 21]);
        bw.write_i32s(&[COUNT, 0, 0]);
    }
    assert_too_much("fvb", bw);
}

fn wall(children_offset: i64, child_count: u8, cells: &[(i64, u8)]) -> Vec<u8> {
    let mut bw = Writer::new(false);
    bw.write_i32s(&[3, 0]);
    bw.write_i64s(&[0x48, 100, 0x48, 0x48, 0x70]);
    bw.write_i32s(&[0, 1, cells.len() as i32, 0, 1, 0]);
    let cell = |bw: &mut Writer, offset: i64, count: u8| {
        bw.write_i64s(&[offset, 0]);
        bw.write_u16s(&[0, 1, 2]);
        bw.write_bytes(&[count, 2]);
    };
    cell(&mut bw, children_offset, child_count);
    bw.write_i64(0x48);
    bw.write_i32s(&[0, 0]);
    cells.iter().for_each(|&(offset, count)| cell(&mut bw, offset, count));
    bw.finish().unwrap()
}

/// C# reads these until its stack is full, or for as good as ever.
#[test]
fn endless_cells() {
    let (_, outcome) = measure("wall", &wall(0x48, 1, &[]), false);
    assert!(outcome.contains("split too many times"), "{outcome}");

    // Each cell has the next one's cells twice
    let cells: Vec<_> = (1..=60).flat_map(|i| [(0x70 + i * 0x30, 2); 2]).chain([(0, 0); 2]).collect();
    let data = wall(0x70, 2, &cells);
    let (used, outcome) = measure("wall", &data, false);
    assert!(outcome.contains("too many times"), "{outcome}");
    assert!(used < 1 << 20, "{used}");

    // Nested as deep as is allowed
    let cells: Vec<_> = (1..100).map(|i| (0x70 + i * 0x18, 1)).chain([(0, 0)]).collect();
    let data = wall(0x70, 1, &cells);
    assert_eq!(Wall::from_bytes(&data).unwrap().to_bytes().unwrap().len(), data.len() + 0x18);
}

#[test]
fn many_objects() {
    let mut bw = Writer::new(false);
    bw.write_ascii("BJBO", false);
    bw.write_u32(BreakObj::VERSION_DES);
    bw.write_i32(1 << 24);
    bw.write_pattern(1 << 21, 0);
    let (used, outcome) = measure("breakobj", &bw.finish().unwrap(), false);
    assert!(outcome.contains("too many objects"), "{outcome}");
    assert!(used < 1 << 20);
}
