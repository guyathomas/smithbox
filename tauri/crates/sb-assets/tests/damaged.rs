//! Files that are cut short or damaged fail with an error, as they do in C#. None may panic, or take up a lot of memory.

use sb_assets::flver::{flver0::Flver0, flver2::Flver2};
use sb_assets::tpf::{Platform, Texture};
use sb_assets::{Btab, Btl, Enfl, Matbin, Mtd, Tpf};
use sb_io::{Reader, Result, SoulsFile};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::path::PathBuf;

const FOLDERS: [&str; 8] = ["btab", "btl", "enfl", "flver0", "flver2", "matbin", "mtd", "tpf"];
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
        "btab" => outcome::<Btab>(data, lenient),
        "btl" => outcome::<Btl>(data, lenient),
        "enfl" => outcome::<Enfl>(data, lenient),
        "flver0" => outcome::<Flver0>(data, lenient),
        "flver2" => outcome::<Flver2>(data, lenient),
        "matbin" => outcome::<Matbin>(data, lenient),
        "mtd" => outcome::<Mtd>(data, lenient),
        "tpf" => outcome::<Tpf>(data, lenient),
        _ => panic!("{name} has no type"),
    }
}

/// Uses what could be read as an editor would.
fn exercise(folder: &str, data: &[u8], lenient: bool) {
    outcome_of(folder, data, lenient);
    match folder {
        "flver2" => {
            for mesh in read::<Flver2>(data, lenient).iter().flat_map(|model| &model.meshes) {
                mesh.faces(0);
                for face_set in &mesh.face_sets {
                    face_set.triangulate(true, true);
                    face_set.triangulate(false, false);
                }
            }
        }
        "tpf" => {
            for texture in read::<Tpf>(data, lenient).iter().flat_map(|tpf| &tpf.textures) {
                let Ok(dds) = texture.headerize() else { continue };
                for platform in [Platform::Pc, Platform::Ps3, Platform::Ps4] {
                    let _ = Texture::from_dds("name", 0, 0, dds.clone(), platform);
                }
            }
        }
        _ => {}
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
        let lenient = words.len() == 4;
        let (actual, error) = outcome_of(name, &damaged, lenient);
        count += 1;
        written += usize::from(actual.len() == 8);

        let failed = |outcome: &str| outcome.starts_with("un");
        let same = match words[2] {
            expected if failed(expected) => failed(&actual),
            expected => expected == actual || failed(&actual) && is_beyond_32_bits(&error),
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
            for i in 0..100 {
                let mut damaged = data.clone();
                if i % 4 == 0 {
                    damaged.truncate(random(data.len()));
                } else {
                    for _ in 0..=random(3) {
                        // Most counts and offsets are at the start
                        let start_only = random(2) == 0;
                        let place = random(if start_only { data.len().min(0x180) } else { data.len() });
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

                PEAK.set(IN_USE.get());
                let before = IN_USE.get();
                exercise(folder, &damaged, i % 5 == 0);
                let used = (PEAK.get() - before) as usize;
                // Up to 256 MB of a Switch 2 texture may be blank, as in C#, and the result is copied once
                let is_switch2 = path.to_string_lossy().contains("NintendoSwitch2");
                let base = if is_switch2 { 520 << 20 } else { MEMORY_BASE };
                let limit = base + MEMORY_FACTOR * data.len();
                assert!(used <= limit, "{} change {i} takes {used} bytes", path.display());
            }
        }
    }
    assert!(files > 100);
}

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(fixtures().join(name)).unwrap()
}

/// The data inside is read as leniently as the file around it.
#[test]
fn compressed_data_without_asserts() {
    // The first byte of the zlib stream
    let mut enfl = fixture("enfl/40.bin");
    let expected = Enfl::from_bytes(&enfl).unwrap();
    enfl[0x10] = 0x79;
    assert!(Enfl::from_bytes(&enfl).is_err());
    assert_eq!(read::<Enfl>(&enfl, true).unwrap(), expected);

    // A value in the header of the compressed texture
    let mut tpf = fixture("tpf/compressed_2.bin");
    let expected = Tpf::from_bytes(&tpf).unwrap();
    let header = tpf.windows(8).position(|w| w == b"DCP\0EDGE").unwrap();
    tpf[header + 0xB] = 0x21;
    assert!(Tpf::from_bytes(&tpf).is_err());
    assert_eq!(read::<Tpf>(&tpf, true).unwrap().textures[0].bytes, expected.textures[0].bytes);
}

/// These decide what is read, and the rest would be lost.
#[test]
fn unknown_kinds_fail_without_asserts_too() {
    let mtd = fixture("mtd/full.bin");
    // Marker of the extended texture's block, after its version
    let extended = mtd.windows(8).position(|w| w == [0, 0x20, 0, 0, 5, 0, 0, 0]).unwrap();
    let mut damaged = mtd.clone();
    damaged[extended + 4] = 4;
    assert!(read::<Mtd>(&mtd, true).is_ok());
    assert!(read::<Mtd>(&damaged, true).is_err());

    let mut flver = fixture("flver0/12_le.bin");
    assert!(read::<Flver0>(&flver, true).is_ok());
    flver[0x48] = 24;
    assert!(read::<Flver0>(&flver, true).is_err());
}

/// A vertex takes up more memory than its data in the file, so a count that a large file could have in bytes is still
/// far too much.
#[test]
fn damaged_vertex_counts_take_no_memory() {
    for (folder, kind) in [("flver2", "FLVER2"), ("flver0", "FLVER0")] {
        let mut checked = 0;
        let mut paths: Vec<_> =
            std::fs::read_dir(fixtures().join(folder)).unwrap().map(|f| f.unwrap().path()).collect();
        paths.sort();
        for path in paths.iter().filter(|p| p.extension().is_some_and(|e| e == "bin")) {
            let mut data = std::fs::read(path).unwrap();
            let sound_length = data.len();
            data.resize(4 << 20, 0);
            let big_endian = data[6] == b'B';
            // Every number that could be a vertex count, in turn
            for place in (0x80..sound_length.min(0x800)).step_by(4) {
                let original: [u8; 4] = data[place..place + 4].try_into().unwrap();
                let value = 4i32 << 20;
                data[place..place + 4].copy_from_slice(&if big_endian {
                    value.to_be_bytes()
                } else {
                    value.to_le_bytes()
                });
                PEAK.set(IN_USE.get());
                let before = IN_USE.get();
                exercise(folder, &data, false);
                let used = (PEAK.get() - before) as usize;
                assert!(used <= 16 * data.len(), "{kind} {} at 0x{place:X} takes {used} bytes", path.display());
                data[place..place + 4].copy_from_slice(&original);
                checked += 1;
            }
        }
        assert!(checked > 100, "{kind}");
    }
}
