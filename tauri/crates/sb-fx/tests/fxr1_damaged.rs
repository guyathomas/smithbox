//! Files that are cut short or damaged fail with an error, as they do in C#. None may panic, or take up a lot of memory.

use sb_fx::Fxr1;
use sb_io::SoulsFile;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::path::PathBuf;

const MEMORY_BASE: usize = 1 << 20;
const MEMORY_FACTOR: usize = 256;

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

/// What the generator notes: a hash of what is written after reading the file. The error is there to tell a difference
/// that is meant from one that isn't.
fn outcome(data: &[u8], lenient: bool) -> (String, String) {
    match Fxr1::from_bytes_with(data, lenient) {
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

/// Makes the same changes as the C# generator, and compares what comes of them.
#[test]
fn damaged_files_match() {
    let list = std::fs::read_to_string(fixtures().join("fxr1_damaged.txt")).unwrap();
    let (mut name, mut data) = ("", Vec::new());
    let (mut count, mut written) = (0, 0);
    let mut wrong = Vec::new();
    for line in list.lines() {
        if let Some(next) = line.strip_prefix('>') {
            name = next;
            data = std::fs::read(fixtures().join(format!("fxr1/{name}.bin"))).unwrap();
            continue;
        }
        let words: Vec<&str> = line.split(' ').collect();
        let lenient = words[1] == "lenient";
        let change = &words[1 + usize::from(lenient)..];
        let number = |i: usize| usize::from_str_radix(change[i], 16).unwrap();
        let mut damaged = data.clone();
        match change[0] {
            "cut" => damaged.truncate(number(1)),
            "copy" => damaged.copy_within(number(2)..number(2) + 4, number(1)),
            _ => damaged[number(1)] = number(2) as u8,
        }
        let (actual, error) = outcome(&damaged, lenient);
        count += 1;
        written += usize::from(actual.len() == 8);
        // An effect C# can read but not write may be an error earlier here
        let failed = |outcome: &str| outcome.starts_with("un");
        if words[0] != actual && !(failed(words[0]) && failed(&actual)) {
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

    let mut paths: Vec<_> =
        std::fs::read_dir(fixtures().join("fxr1")).unwrap().map(|file| file.unwrap().path()).collect();
    for file in std::fs::read_dir(fixtures().join("fxr1_unusual")).unwrap() {
        paths.push(file.unwrap().path());
    }
    paths.retain(|path| path.extension().is_some_and(|e| e == "bin"));
    paths.sort();
    assert!(paths.len() > 40);
    for path in paths {
        let data = std::fs::read(&path).unwrap();
        for i in 0..150 {
            let mut damaged = data.clone();
            if i % 8 == 0 {
                damaged.truncate(random(data.len()));
            } else {
                for _ in 0..=random(4) {
                    let place = random(data.len());
                    let word = place / 4 * 4;
                    match random(4) {
                        0 => damaged[place] ^= 1 << random(8),
                        1 => damaged[place] = random(256) as u8,
                        2 => {
                            let from = random(data.len() / 4) * 4;
                            damaged.copy_within(from..from + 4, word);
                        }
                        _ => {
                            let offset = random(data.len()) as i32;
                            let value = [0, 1, 0x100, 0x7FFFFFFF, -1, i32::MIN, 0x00FFFFFF, offset][random(8)];
                            let bytes = if random(2) == 0 { value.to_le_bytes() } else { value.to_be_bytes() };
                            damaged[word..word + 4].copy_from_slice(&bytes);
                        }
                    }
                }
            }
            PEAK.set(IN_USE.get());
            let before = IN_USE.get();
            outcome(&damaged, i % 3 == 0);
            let used = (PEAK.get() - before) as usize;
            let limit = MEMORY_BASE + MEMORY_FACTOR * data.len();
            assert!(used <= limit, "{} change {i} takes {used} bytes", path.display());
        }
    }
}
