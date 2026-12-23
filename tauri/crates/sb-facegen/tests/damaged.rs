//! Files that are cut short or damaged fail with an error, as they do in C#. None may panic, or take up a lot of memory.

use sb_facegen::{Ctl, Egm, Egt, F2tr, Tri};
use sb_io::{SoulsFile, Vector3, Writer};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::path::PathBuf;

const FOLDERS: [&str; 5] = ["ctl", "egm", "egt", "f2tr", "tri"];
const MEMORY_BASE: usize = 1 << 20;
const MEMORY_FACTOR: usize = 32;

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

/// What the generator notes, with the error to tell why it is different.
fn outcome<T: SoulsFile>(data: &[u8], lenient: bool) -> (String, String) {
    match T::from_bytes_with(data, lenient) {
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
        "ctl" => outcome::<Ctl>(data, lenient),
        "egm" => outcome::<Egm>(data, lenient),
        "egt" => outcome::<Egt>(data, lenient),
        "f2tr" => outcome::<F2tr>(data, lenient),
        "tri" => outcome::<Tri>(data, lenient),
        _ => panic!("{name} has no type"),
    }
}

/// C# cuts 64-bit offsets and counts to their lower half, and so reads files that point to nowhere.
fn is_beyond_32_bits(error: &str) -> bool {
    error.split([' ', ')']).any(|word| {
        let number = match word.strip_prefix("0x") {
            Some(hex) => i128::from_str_radix(hex, 16),
            None => word.parse(),
        };
        number.is_ok_and(|n| n.unsigned_abs() > i32::MAX as u128)
    })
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
        written += usize::from(error.is_empty());
        let same = actual == words[2] || actual.starts_with("un") && is_beyond_32_bits(&error);
        if !same {
            wrong.push(format!("{name} {line}: {actual} {error}"));
        }
    }
    assert!(wrong.is_empty(), "{} of {count} differ:\n{}", wrong.len(), wrong.join("\n"));
    assert!(written > 1000, "only {written} of {count} files could be read");
}

/// Checks that reading and using the data takes no more memory than its size allows for.
fn exercise(folder: &str, data: &[u8], size: usize, lenient: bool, what: &str) {
    let before = IN_USE.get();
    PEAK.set(before);
    outcome_of(folder, data, lenient);
    if let Ok(egm) = Egm::from_bytes(data) {
        egm.apply(&mut [Vector3::default(); 10], &[1.0; 4], &[0.5]);
        egm.symmetric_modes.iter().for_each(|mode| assert!(mode.delta(usize::MAX).is_none()));
    }
    let used = (PEAK.get() - before) as usize;
    assert!(used <= MEMORY_BASE + MEMORY_FACTOR * size, "{what} takes {used} bytes");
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

    let mut files = 0;
    for folder in FOLDERS {
        let mut paths: Vec<_> =
            std::fs::read_dir(fixtures().join(folder)).unwrap().map(|f| f.unwrap().path()).collect();
        paths.sort();
        for path in paths.iter().filter(|p| p.extension().is_some_and(|e| e == "bin")) {
            files += 1;
            let data = std::fs::read(path).unwrap();
            for i in 0..if data.len() > 10_000 { 20 } else { 200 } {
                let mut damaged = data.clone();
                if i % 4 == 0 {
                    damaged.truncate(random(data.len()));
                } else {
                    for _ in 0..=random(3) {
                        // Most counts and offsets are at the start
                        let start_only = random(2) == 0;
                        let place = random(if start_only { data.len().min(0x80) } else { data.len() });
                        match random(3) {
                            0 => damaged[place] ^= 1 << random(8),
                            1 => damaged[place] = random(256) as u8,
                            _ => {
                                let value = [0, 1, i32::MAX, -1, i32::MIN, 0x00FFFFFF, 0x10000, 0x55555556][random(8)];
                                let bytes = if random(2) == 0 { value.to_le_bytes() } else { value.to_be_bytes() };
                                let start = place / 4 * 4;
                                let end = (start + 4).min(data.len());
                                damaged[start..end].copy_from_slice(&bytes[..end - start]);
                            }
                        }
                    }
                }
                exercise(folder, &damaged, data.len(), i % 5 == 0, &format!("{} change {i}", path.display()));
            }
        }
    }
    assert!(files > 120);
}

/// Every entry could have the whole file as its name and indices.
#[test]
fn overlapping_entries_fail() {
    const COUNT: i16 = 10_000;
    let mut bw = Writer::new(false);
    bw.write_ascii("F2TR", false);
    bw.write_i16s(&[0, 4, 0, 0x18, COUNT, 0x28, 0, 0x18, 0, 0]);
    for _ in 0..COUNT {
        bw.write_i64s(&[0x18, 0x18, 0x18, 0x18, i64::from(COUNT) * 10]);
    }
    let data = bw.finish().unwrap();
    exercise("f2tr", &data, data.len(), false, "overlapping entries");
    assert!(F2tr::from_bytes(&data).unwrap_err().to_string().contains("overlap"));
}
