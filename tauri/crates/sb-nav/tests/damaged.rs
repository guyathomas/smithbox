//! Files that are cut short or damaged fail with an error, as they do in C#. None may panic, or take up a lot of memory.

use sb_io::{Reader, Result, SoulsFile};
use sb_nav::{Mcg, Mcp, Ngp, Nva, Nvc, Nvm};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::path::PathBuf;

const FOLDERS: [&str; 6] = ["mcg", "mcp", "ngp", "nva", "nvc", "nvm"];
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

fn read<T: SoulsFile>(data: &[u8], lenient: bool) -> Result<T> {
    let mut br = Reader::new(false, data);
    br.ignore_asserts = lenient;
    T::read_from(&mut br)
}

/// What the generator notes: a hash of what is written after reading the file. The error is there to tell a difference
/// that is meant from one that isn't.
fn outcome<T: SoulsFile>(data: &[u8], lenient: bool) -> (String, String) {
    match read::<T>(data, lenient) {
        Err(e) => ("unreadable".to_owned(), e.to_string()),
        Ok(file) => match file.to_bytes() {
            Err(e) => ("unwritable".to_owned(), e.to_string()),
            Ok(written) => {
                let hash = written.iter().fold(2166136261u32, |h, &b| (h ^ u32::from(b)).wrapping_mul(16777619));
                (format!("{hash:08X}"), String::new())
            }
        },
    }
}

fn outcome_of(name: &str, data: &[u8], lenient: bool) -> (String, String) {
    match name.split('/').next().unwrap() {
        "mcg" => outcome::<Mcg>(data, lenient),
        "mcp" => outcome::<Mcp>(data, lenient),
        "ngp" => outcome::<Ngp>(data, lenient),
        "nva" => outcome::<Nva>(data, lenient),
        "nvc" => outcome::<Nvc>(data, lenient),
        "nvm" => outcome::<Nvm>(data, lenient),
        _ => panic!("{name} has no type"),
    }
}

/// Whether an NVA or NVC has a negative number of sections, or an NVC one of entries in a section.
fn has_negative_count(name: &str, data: &[u8]) -> bool {
    let sections = get(data, 0xC);
    if name.starts_with("nva/") || sections < 0 {
        return sections < 0;
    }
    let mut section = 0x10;
    for _ in 0..sections {
        if get(data, section + 0xC) < 0 {
            return true;
        }
        section = (section as i64 + 0x10 + i64::from(get(data, section + 8))) as usize;
    }
    false
}

/// C# cuts 64-bit offsets to their lower half, and so reads files that point to nowhere. It also takes a negative number
/// of sections, or of entries in a section of an NVC, for none, and would leave them out when saving.
fn is_only_noticed_here(name: &str, damaged: &[u8], error: &str) -> bool {
    let has_sections = name.starts_with("nva/") || name.starts_with("nvc/");
    has_sections && error.starts_with("Negative count") && has_negative_count(name, damaged)
        || has_long_offsets(name)
            && error.starts_with("read of")
            && error
                .split(' ')
                .filter_map(|word| word.strip_prefix("0x"))
                .any(|hex| u64::from_str_radix(hex, 16).is_ok_and(|offset| offset > i32::MAX as u64))
}

/// Only the files of these versions have 64-bit offsets.
fn has_long_offsets(name: &str) -> bool {
    name.starts_with("nva/Duskbloods") || name.starts_with("ngp/Scholar")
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
        let lenient = words.len() == 4;
        let (actual, error) = outcome_of(name, &damaged, lenient);
        count += 1;
        written += usize::from(actual.len() == 8);

        let failed = |outcome: &str| outcome.starts_with("un");
        let same = match words[2] {
            expected if failed(expected) => failed(&actual),
            expected => expected == actual || failed(&actual) && is_only_noticed_here(name, &damaged, &error),
        };
        if !same {
            wrong.push(format!("{name} {line}: {actual} {error}"));
        }
    }
    assert!(wrong.is_empty(), "{} of {count} differ:\n{}", wrong.len(), wrong.join("\n"));
    assert!(written > 2000, "only {written} of {count} files could be read");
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
            files += 1;
            let data = std::fs::read(path).unwrap();
            for i in 0..400 {
                let mut damaged = data.clone();
                if i % 4 == 0 {
                    damaged.truncate(random(data.len()));
                } else {
                    for _ in 0..=random(3) {
                        // Most counts and offsets are at the start
                        let start_only = random(2) == 0;
                        let place = random(if start_only { data.len().min(0x100) } else { data.len() });
                        match random(3) {
                            0 => damaged[place] ^= 1 << random(8),
                            1 => damaged[place] = random(256) as u8,
                            _ => {
                                let value = [0, 1, 0x7FFFFFFF, -1, i32::MIN, 0x00FFFFFF, 0x10000][random(7)];
                                let bytes = if random(2) == 0 { value.to_le_bytes() } else { value.to_be_bytes() };
                                let start = place / 4 * 4;
                                let end = (start + 4).min(data.len());
                                damaged[start..end].copy_from_slice(&bytes[..end - start]);
                            }
                        }
                    }
                }
                let limit = MEMORY_BASE + MEMORY_FACTOR * data.len();
                let used = memory(|| drop(outcome_of(folder, &damaged, i % 5 == 0)));
                assert!(used <= limit, "{} change {i} takes {used} bytes", path.display());
            }
        }
    }
    assert!(files > 100);
}

/// The most memory something has in use at once.
fn memory(run: impl FnOnce()) -> usize {
    let before = IN_USE.get();
    PEAK.set(before);
    run();
    (PEAK.get() - before) as usize
}

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(fixtures().join(name)).unwrap()
}

fn get(data: &[u8], offset: usize) -> i32 {
    Reader::new(false, data).get_i32(offset as i64).unwrap()
}

fn put(data: &mut [u8], offset: usize, value: i32) {
    data[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

/// A tree that contains itself, which would never end, or take 4^100 boxes until it is too deep.
#[test]
fn trees_that_contain_themselves_fail() {
    let mut nvm = fixture("nvm/le_empty.bin");
    let root = get(&nvm, 0x14);
    put(&mut nvm, root as usize + 0x20, root);
    assert!(read::<Nvm>(&nvm, false).is_err());
    for i in 1..4 {
        put(&mut nvm, root as usize + 0x20 + i * 4, root);
    }
    assert!(read::<Nvm>(&nvm, false).is_err());

    let mut ngp = fixture("ngp/Vanilla_le_empty_leaf.bin");
    let mesh = get(&ngp, 0x30) as usize;
    let nodes = get(&ngp, mesh + 0x44) as usize;
    put(&mut ngp, nodes + 4, 0x00010001);
    put(&mut ngp, nodes + 0xC + 4, 0);
    assert!(read::<Ngp>(&ngp, false).is_err());
}

/// Every box has the next one as all of its children, so there are more of them than atoms.
#[test]
fn shared_trees_do_not_multiply() {
    let boxes = 90;
    let mut nvm = vec![0; 0x80 + boxes * 0x40];
    put(&mut nvm, 0, 1);
    put(&mut nvm, 0x8, 0x80);
    put(&mut nvm, 0x10, 0x80);
    put(&mut nvm, 0x14, 0x80);
    for i in 0..boxes - 1 {
        for child in 0..4 {
            put(&mut nvm, 0x80 + i * 0x40 + 0x20 + child * 4, (0x80 + (i + 1) * 0x40) as i32);
        }
    }
    assert!(memory(|| assert!(read::<Nvm>(&nvm, false).is_err())) < MEMORY_BASE);
}

/// Every navmesh has the whole file as its list.
#[test]
fn shared_lists_do_not_multiply() {
    let count = 5000;
    let mut nva = vec![0; 0x20 + count * 0x60];
    nva[..4].copy_from_slice(b"NVMA");
    put(&mut nva, 4, 5);
    put(&mut nva, 0xC, 1);
    put(&mut nva, 0x14, 4);
    put(&mut nva, 0x18, (count * 0x60) as i32);
    put(&mut nva, 0x1C, count as i32);
    assert!(read::<Nva>(&nva, false).is_ok());
    let whole = (nva.len() / 4) as i32;
    for i in 0..count {
        put(&mut nva, 0x20 + i * 0x60 + 0x44, whole);
    }
    assert!(memory(|| assert!(read::<Nva>(&nva, false).is_err())) < 16 * nva.len());
}

/// A section whose length leads back to itself, as often as there are sections.
#[test]
fn sections_that_repeat_end() {
    for (name, section) in [("nva/default.bin", 0x10), ("nvc/empty.bin", 0x10 + 0x20)] {
        let mut data = fixture(name);
        put(&mut data, 0xC, i32::MAX);
        put(&mut data, section + 8, -0x10);
        assert_eq!(outcome_of(name, &data, false).0, "unreadable");
    }
}

/// These decide what is read, and the rest would be lost.
#[test]
fn unknown_kinds_fail_without_asserts_too() {
    for (name, offset) in [("nva/default.bin", 4), ("nva/default.bin", 0x10), ("nvc/empty.bin", 0x10)] {
        let mut data = fixture(name);
        assert_eq!(outcome_of(name, &data, true).0.len(), 8);
        put(&mut data, offset, 99);
        assert_eq!(outcome_of(name, &data, true).0, "unreadable");
    }
    let mut ngp = fixture("ngp/Scholar_le.bin");
    assert!(read::<Ngp>(&ngp, true).is_ok());
    ngp[4] = 3;
    assert!(read::<Ngp>(&ngp, true).is_err());
}
