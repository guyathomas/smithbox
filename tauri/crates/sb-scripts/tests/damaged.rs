//! Files that are cut short, damaged or can't be written fail with an error, as they do in C#. None may panic, or take up
//! a lot of memory.

use sb_io::{Reader, Result, SoulsFile};
use sb_scripts::esd::Esd;
use sb_scripts::fmg::{Entry, FmgVersion};
use sb_scripts::gparam::{Field, FieldValue, FieldValues, Gparam, GparamVersion, Param};
use sb_scripts::tae::{Animation, Event};
use sb_scripts::{Emeld, Emevd, Fmg, LuaGnl, LuaInfo, Tae};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::path::PathBuf;

const FOLDERS: [&str; 8] = ["emeld", "emevd", "esd", "fmg", "gparam", "luagnl", "luainfo", "tae"];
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
        "emeld" => outcome::<Emeld>(data, lenient),
        "emevd" => outcome::<Emevd>(data, lenient),
        "esd" => outcome::<Esd>(data, lenient),
        "fmg" => outcome::<Fmg>(data, lenient),
        "gparam" => outcome::<Gparam>(data, lenient),
        "luagnl" => outcome::<LuaGnl>(data, lenient),
        "luainfo" => outcome::<LuaInfo>(data, lenient),
        "tae" => outcome::<Tae>(data, lenient),
        _ => panic!("{name} has no type"),
    }
}

fn exercise(folder: &str, data: &[u8], lenient: bool) {
    outcome_of(folder, data, lenient);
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
                let limit = MEMORY_BASE + MEMORY_FACTOR * data.len();
                assert!(used <= limit, "{} change {i} takes {used} bytes", path.display());
            }
        }
    }
    assert!(files > 100);
}

#[test]
fn gparam_capacity_must_match() {
    let mut gparam = Gparam::new(GparamVersion::V5);
    let values = FieldValues::Int(vec![FieldValue { id: 1, time_of_day: 0.0, value: 2 }]);
    gparam.params.push(Param { fields: vec![Field::new("Key", "Name", values)], ..Param::default() });
    assert!(gparam.to_bytes().is_ok());

    let field = &mut gparam.params[0].fields[0];
    if let FieldValues::Int(values) = &mut field.values {
        values.push(FieldValue::default());
    }
    assert!(gparam.to_bytes().is_err());
    gparam.params[0].fields[0].sync_capacity();
    assert!(gparam.to_bytes().is_ok());
}

#[test]
fn esd_groups_need_a_state() {
    let mut esd = Esd::new(true, 3);
    esd.state_groups.insert(1, Default::default());
    assert!(esd.to_bytes().is_err());
    esd.state_groups[&1].insert(0, Default::default());
    assert!(esd.to_bytes().is_ok());
}

/// C# writes these, but neither it nor this can read them again.
#[test]
fn unrecognisable_lua_files_are_not_written() {
    let mut gnl = LuaGnl { globals: vec!["g_name".to_owned()], ..LuaGnl::new(false, false) };
    assert!(gnl.to_bytes().is_err());
    gnl.globals.push("g_other".to_owned());
    assert_eq!(LuaGnl::from_bytes(&gnl.to_bytes().unwrap()).unwrap(), gnl);
    // The first offset is 0x10000
    gnl.globals.resize(0x3FFF, "g".to_owned());
    assert!(gnl.to_bytes().is_err());
    for (big_endian, long_format) in [(false, false), (false, true), (true, false), (true, true)] {
        assert!(LuaInfo::new(big_endian, long_format).to_bytes().is_err());
    }
}

/// The last event of an animation without groups has nothing that tells how long its parameters are.
#[test]
fn tae_parameters_without_groups_survive() {
    let parameters = |tae: &Tae| -> Vec<Vec<u8>> {
        tae.animations.iter().flat_map(|a: &Animation| &a.events).map(|e| e.parameter_bytes.clone()).collect()
    };
    let check = |tae: &Tae| {
        let data = tae.to_bytes().unwrap();
        let read = Tae::from_bytes(&data).unwrap();
        assert_eq!(parameters(&read).len(), parameters(tae).len());
        for (read, written) in parameters(&read).iter().zip(parameters(tae)) {
            // The padding after them can't be told apart
            let padding = read.strip_prefix(written.as_slice()).unwrap();
            assert!(padding.len() < 0x10 && padding.iter().all(|&b| b == 0), "{read:?}");
        }
        // They don't grow with the next save
        assert_eq!(read.to_bytes().unwrap(), data);
        assert_eq!(parameters(&Tae::from_bytes(&data).unwrap()), parameters(&read));
    };

    // The animation after it shares the body of an earlier one, so its file struct comes before the parameters
    let mut shared = Tae::from_bytes(&fixture("tae/sdt_shared_bodies.bin")).unwrap();
    shared.animations[1].event_groups.clear();
    shared.animations[1].events = vec![Event::new(0.0, 1.0, 1, 0, vec![7; 16])];
    check(&shared);

    // The body of the animation after it comes right after the parameters
    for name in ["des_be", "des_le"] {
        let mut interleaved = Tae::from_bytes(&fixture(&format!("tae/{name}_odd.bin"))).unwrap();
        assert!(interleaved.no_first_anim_offset);
        for animation in &mut interleaved.animations {
            animation.event_groups.clear();
            animation.events = vec![Event::new(0.0, 1.0, 1, 0, vec![7; 16])];
        }
        check(&interleaved);
    }
}

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(fixtures().join(name)).unwrap()
}

/// Taken for no entries, these would empty the file when it is saved.
#[test]
fn fmg_counts_must_fit() {
    let mut fmg = Fmg::new(FmgVersion::DarkSouls1);
    fmg.set_text(-5, Some("text".to_owned()));
    let data = fmg.to_bytes().unwrap();
    assert!(Fmg::from_bytes(&data).is_ok());

    let group_count = [&data[..0xC], &[0xFF; 4], &data[0x10..]].concat();
    assert!(Fmg::from_bytes(&group_count).is_err());

    // From i32::MAX down to i32::MIN: C# counts 2 entries, and there is only one
    let mut id_range = data;
    id_range[0x20..0x24].copy_from_slice(&i32::MAX.to_le_bytes());
    id_range[0x24..0x28].copy_from_slice(&i32::MIN.to_le_bytes());
    assert!(Fmg::from_bytes(&id_range).is_err());
}

/// C# can swap them.
#[test]
fn fmg_entries_with_the_same_id_keep_their_order() {
    let entry = |i: i32| Entry { id: i / 3, text: Some(i.to_string()) };
    let fmg = Fmg { entries: (0..60).map(entry).collect(), ..Fmg::new(FmgVersion::DarkSouls3) };
    assert_eq!(Fmg::from_bytes(&fmg.to_bytes().unwrap()).unwrap(), fmg);
}

#[test]
fn tae_header_without_asserts() {
    let mut data = fixture("tae/sdt.bin");
    let tae = Tae::from_bytes(&data).unwrap();
    data[0x4B..0x50].fill(3);
    assert!(Tae::from_bytes(&data).is_err());
    assert_eq!(read::<Tae>(&data, true).unwrap(), tae);

    // A version that isn't known is still an error
    let mut data = fixture("tae/desr.bin");
    data[0xA] = 9;
    assert!(read::<Tae>(&data, true).is_err());
}
