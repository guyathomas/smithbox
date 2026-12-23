//! DLSE files that are cut short or damaged fail with an error, as they do in C#. None may panic, or take up a lot of
//! memory.

use sb_fx::{EsdDlse, FfxDlse};
use sb_io::SoulsFile;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::path::PathBuf;

const MEMORY_BASE: usize = 1 << 16;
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

/// What the generator notes: a hash of what is written after reading the file. The error is there to tell a difference
/// that is meant from one that isn't.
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

fn outcome_of(folder: &str, data: &[u8], lenient: bool) -> (String, String) {
    match folder {
        "ffxdlse_esd" => outcome::<EsdDlse>(data, lenient),
        _ => outcome::<FfxDlse>(data, lenient),
    }
}

/// Makes the same changes as the C# generator, and compares what comes of them.
#[test]
fn damaged_files_match() {
    let list = std::fs::read_to_string(fixtures().join("ffxdlse_damaged.txt")).unwrap();
    let (mut folder, mut data) = ("", Vec::new());
    let (mut count, mut written) = (0, 0);
    let mut wrong = Vec::new();
    for line in list.lines() {
        if let Some(name) = line.strip_prefix('>') {
            folder = name.split('/').next().unwrap();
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
        let (actual, error) = outcome_of(folder, &damaged, words.len() == 4);
        count += 1;
        written += usize::from(actual.len() == 8);
        if actual != words[2] {
            wrong.push(format!("{folder} {line}: {actual} {error}"));
        }
    }
    assert!(wrong.is_empty(), "{} of {count} differ:\n{}", wrong.len(), wrong.join("\n"));
    assert!(written > 1000, "only {written} of {count} files could be read");
}

/// Reads and writes a file, and checks the memory it takes.
fn exercise(name: &str, folder: &str, data: &[u8], lenient: bool) {
    PEAK.set(IN_USE.get());
    let before = IN_USE.get();
    outcome_of(folder, data, lenient);
    let used = (PEAK.get() - before) as usize;
    assert!(used <= MEMORY_BASE + MEMORY_FACTOR * data.len(), "{name} takes {used} bytes for {}", data.len());
}

/// Cuts every file short and changes it all over.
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
    for folder in ["ffxdlse", "ffxdlse_lenient", "ffxdlse_esd"] {
        let mut paths: Vec<_> =
            std::fs::read_dir(fixtures().join(folder)).unwrap().map(|f| f.unwrap().path()).collect();
        paths.sort();
        for path in paths.iter().filter(|p| p.extension().is_some_and(|e| e == "bin")) {
            files += 1;
            let data = std::fs::read(path).unwrap();
            for i in 0..200 {
                let mut damaged = data.clone();
                if i % 8 == 0 {
                    damaged.truncate(random(data.len()));
                } else {
                    for _ in 0..=random(3) {
                        let place = random(data.len());
                        match random(3) {
                            0 => damaged[place] ^= 1 << random(8),
                            1 => damaged[place] = random(256) as u8,
                            _ => {
                                let value = [0, 1, 0x7FFFFFFF, -1, i32::MIN, 0x00FFFFFF, 0x10000][random(7)];
                                let bytes =
                                    if folder == "ffxdlse_esd" { value.to_be_bytes() } else { value.to_le_bytes() };
                                let end = (place + 4).min(data.len());
                                damaged[place..end].copy_from_slice(&bytes[..end - place]);
                            }
                        }
                    }
                }
                let name = format!("{} change {i}", path.display());
                exercise(&name, folder, &damaged, folder == "ffxdlse_lenient" || i % 2 == 0);
            }
        }
    }
    assert!(files > 140);
}

/// Deep nesting would use up the stack, and end the program. The main thread has 1 MB on Windows.
#[test]
fn deep_nesting_fails() {
    // Without class names every object has class 0, and the constant of the vector still is 2
    let start = |version: i32| {
        let mut data = b"DLSE\x02\0\x01\0\0\0".to_vec();
        data.extend([0, 0]);
        data.extend(version.to_le_bytes());
        data
    };
    let plain: Vec<u8> =
        [0i32, 1, 0, 0, 2].iter().flat_map(|v| v.to_le_bytes()).chain([0, 0, 2, 0, 0, 0, 0, 0]).collect();
    let object = |values: &[i32]| -> Vec<u8> {
        [0, 0, 1, 0, 0, 0].into_iter().chain(values.iter().flat_map(|v| v.to_le_bytes())).collect()
    };
    let calls: Vec<u8> = [object(&[1]), object(&[32, 5])].concat().repeat(50_000);
    let conditions = object(&[20, 1]).repeat(50_000);
    let empty_list = object(&[0]);
    let in_state = [object(&[1]), object(&[0, 1]), object(&[3])].concat();
    let variant: Vec<u8> = [
        [0, 0].as_slice(),
        &4i32.to_le_bytes(),
        &[1, 0, 0, 0, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 1, 0, 6, 0, 0, 0],
    ]
    .concat();

    for (name, data) in [
        ("calls", [start(4), plain.clone(), calls].concat()),
        ("conditions", [start(4), plain, empty_list.clone(), empty_list, in_state, conditions].concat()),
        ("variants", [b"DLSE\x02\0\x01\0\0\0".to_vec(), variant.repeat(50_000)].concat()),
    ] {
        let read = move || FfxDlse::from_bytes(&data).unwrap_err().to_string();
        let error = std::thread::Builder::new().stack_size(1 << 20).spawn(read).unwrap().join().unwrap();
        assert!(error.contains("nested"), "{name}: {error}");
    }
}
