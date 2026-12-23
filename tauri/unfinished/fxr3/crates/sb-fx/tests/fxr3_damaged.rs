//! Files that are cut short or damaged fail with an error, as they do in C#. None may panic, or take up a lot of memory.

use sb_fx::fxr3::{Fxr, FxrCurve, FxrNode};
use sb_io::{Reader, SoulsFile};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::path::PathBuf;

const MEMORY_BASE: usize = 2 << 20;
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

fn folder() -> PathBuf {
    [env!("CARGO_MANIFEST_DIR"), "tests", "fixtures", "fxr3"].iter().collect()
}

fn hash(data: &[u8]) -> String {
    format!("{:08X}", data.iter().fold(2166136261u32, |h, &b| (h ^ u32::from(b)).wrapping_mul(16777619)))
}

/// Makes the same changes as the C# generator, and compares what is written after reading the file.
#[test]
fn damaged_files_match() {
    let list = std::fs::read_to_string(folder().join("damaged.txt")).unwrap();
    let (mut name, mut data) = ("", Vec::new());
    let (mut count, mut written) = (0, 0);
    let mut wrong = Vec::new();
    for line in list.lines() {
        if let Some(next) = line.strip_prefix('>') {
            name = next;
            data = std::fs::read(folder().join(format!("{name}.fxr"))).unwrap();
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
        count += 1;
        let file = Fxr::from_bytes(&damaged);
        let actual = match &file {
            Ok(file) => hash(&file.to_bytes().unwrap()),
            Err(_) => "unreadable".to_owned(),
        };
        written += usize::from(file.is_ok());
        let is_right = match words[2] {
            // Nodes that contain themselves
            "endless" => file.is_err(),
            // C# may not be able to read what it writes
            "split" => {
                let file = file.unwrap();
                Fxr::from_bytes(&file.to_bytes().unwrap()).unwrap().root == file.root
            }
            expected => expected == actual,
        };
        if !is_right {
            wrong.push(format!("{name} {line}: {actual}"));
        }
    }
    assert!(wrong.is_empty(), "{} of {count} differ:\n{}", wrong.len(), wrong.join("\n"));
    assert!(written > 2000, "only {written} of {count} files could be read");
}

/// Uses what could be read as an editor would.
fn exercise(data: &[u8], ignore_asserts: bool) {
    let mut br = Reader::new(false, data);
    br.ignore_asserts = ignore_asserts;
    let Ok(mut file) = Fxr::read_from(&mut br) else { return };
    file.to_bytes().unwrap();
    file.rebuild_references();
    for property in file.root.walk().flat_map(FxrNode::all_actions).flat_map(|action| action.properties()) {
        if let Ok(curve) = FxrCurve::decode(property) {
            curve.evaluate(0.5);
        }
    }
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

    let mut paths: Vec<_> = std::fs::read_dir(folder()).unwrap().map(|f| f.unwrap().path()).collect();
    paths.sort();
    let mut files = 0;
    for path in paths.iter().filter(|p| p.extension().is_some_and(|e| e == "fxr")) {
        files += 1;
        let data = std::fs::read(path).unwrap();
        for i in 0..300 {
            let mut damaged = data.clone();
            if i % 6 == 0 {
                damaged.truncate(random(data.len()));
            } else {
                for _ in 0..=random(3) {
                    let start_only = random(2) == 0;
                    let place = random(if start_only { data.len().min(0x180) } else { data.len() });
                    match random(3) {
                        0 => damaged[place] ^= 1 << random(8),
                        1 => damaged[place] = random(256) as u8,
                        _ => {
                            // Counts, limits, and offsets that make records overlap
                            let value = match random(8) {
                                0 => 0,
                                1 => 2,
                                2 => 0x7FFFFFFF,
                                3 => -1,
                                4 => i32::MIN,
                                5 => 0x10000,
                                _ => (random(data.len()) / 8 * 8) as i32,
                            };
                            let start = place / 4 * 4;
                            let end = (start + 4).min(data.len());
                            damaged[start..end].copy_from_slice(&value.to_le_bytes()[..end - start]);
                        }
                    }
                }
            }

            PEAK.set(IN_USE.get());
            let before = IN_USE.get();
            exercise(&damaged, i % 5 == 0);
            let used = (PEAK.get() - before) as usize;
            let limit = MEMORY_BASE + MEMORY_FACTOR * data.len();
            assert!(used <= limit, "{} change {i} takes {used} bytes", path.display());
        }
    }
    assert!(files > 60);
}

/// Many records that all have the same large list.
#[test]
fn overlapping_records_do_not_multiply() {
    use sb_fx::fxr3::{FxrAction, FxrProperty};
    let property = FxrProperty { fields: vec![0; 4000], ..FxrProperty::default() };
    let mut properties = vec![FxrProperty::default(); 4000];
    properties.push(property);
    let mut file = Fxr::default();
    file.root.actions.push(FxrAction { properties1: properties, ..FxrAction::default() });
    let mut data = file.to_bytes().unwrap();
    let start = u32::from_le_bytes(data[0x40..0x44].try_into().unwrap()) as usize;
    let (mut first, last) = data[start..].split_at_mut(4000 * 0x28);
    while let Some((record, rest)) = first.split_at_mut_checked(0x28) {
        record.copy_from_slice(&last[..0x28]);
        first = rest;
    }

    PEAK.set(IN_USE.get());
    let before = IN_USE.get();
    assert!(Fxr::from_bytes(&data).is_err());
    let used = (PEAK.get() - before) as usize;
    assert!(used <= MEMORY_BASE + MEMORY_FACTOR * data.len(), "{used} bytes");
}
