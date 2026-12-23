//! Damaged files give an error or a value: they never panic, take long or use much more memory than their size allows.

mod common;

use common::*;
use sb_containers::{
    bhd5, binder::Format, crypto, decompress_with, decrypt_regulation, decrypt_sl2_file, keys, read_file_with, Bhd5,
    BhdDictionary, BinderFile, BinderFileHeader, Bnd3, Bnd3Reader, Bnd4, Bnd4Reader, Bxf3, Bxf3Reader, Bxf4,
    Bxf4Reader, DcxType, Game, ReadOptions,
};
use sb_io::{Result, SoulsFile};
use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
    time::{Duration, Instant},
};

/// Counts the memory a thread has in use and the most it had at once.
struct Counting;

thread_local! {
    static USED: Cell<(isize, isize)> = const { Cell::new((0, 0)) };
}

fn count(change: isize) {
    // Fails while the thread ends, when nothing is measured
    let _ = USED.try_with(|used| {
        let (now, most) = used.get();
        used.set((now + change, most.max(now + change)));
    });
}

// SAFETY: hands everything to the system's allocator
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        count(layout.size() as isize);
        System.alloc(layout)
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        count(layout.size() as isize);
        System.alloc_zeroed(layout)
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        count(-(layout.size() as isize));
        System.dealloc(pointer, layout)
    }

    unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        count(size as isize - layout.size() as isize);
        System.realloc(pointer, layout, size)
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// Deflate makes data at most this many times smaller. Zstandard can go further, but not with the data used here.
const MOST_COMPRESSED: usize = 1032;

struct Random(u64);

impl Random {
    fn below(&mut self, limit: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 16) as usize % limit
    }
}

/// Runs a reader on the data cut off at many lengths and with bytes changed. Returns how many of these it could read.
fn damage(name: &str, data: &[u8], read: &dyn Fn(&[u8]) -> bool) -> usize {
    let mut readable = 0;
    let mut check = |damaged: &[u8], what: &dyn Fn() -> String| {
        let start = Instant::now();
        let before = USED.with(|used| {
            let now = used.get().0;
            used.set((now, now));
            now
        });
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| read(damaged)));
        let most = USED.with(|used| used.get().1) - before;
        let limit = 0x200_0000 + damaged.len() * MOST_COMPRESSED * 2;
        assert!(result.is_ok(), "{name} panics {}", what());
        assert!(most as usize <= limit, "{name} uses {most} bytes {}", what());
        assert!(start.elapsed() < Duration::from_secs(5), "{name} takes {:?} {}", start.elapsed(), what());
        readable += usize::from(result.unwrap());
    };
    check(data, &|| "undamaged".into());

    let step = (data.len() / 50).max(1);
    for length in (0..data.len().min(0x100)).chain((0x100..data.len()).step_by(step)) {
        check(&data[..length], &|| format!("cut off at 0x{length:X}"));
    }

    let mut random = Random(0x9E37_79B9_7F4A_7C15 ^ data.len() as u64);
    for i in 0..150 {
        let mut damaged = data.to_vec();
        let mut changes = Vec::new();
        for _ in 0..1 + random.below(3) {
            if data.is_empty() {
                break;
            }
            // Mostly the headers, which are at one of the ends
            let near = data.len().min(0x100);
            let offset = match i % 4 {
                0 => random.below(data.len()),
                1 => data.len() - 1 - random.below(near),
                _ => random.below(near),
            };
            if i % 3 == 0 {
                // A count, size or offset that is far off
                let bytes = [[0xFF; 4], [0x7F, 0xFF, 0xFF, 0xFF], [0xFF, 0xFF, 0xFF, 0x7F], [0, 0xFF, 0xFF, 0]];
                let bytes = bytes[random.below(4)];
                for (to, from) in damaged[offset / 4 * 4..].iter_mut().zip(bytes) {
                    *to = from;
                }
                changes.push(format!("{bytes:02X?} at 0x{:X}", offset / 4 * 4));
            } else {
                damaged[offset] ^= 1 << random.below(8);
                changes.push(format!("0x{:02X} at 0x{offset:X}", damaged[offset]));
            }
        }
        check(&damaged, &|| format!("with {}", changes.join(", ")));
    }
    readable
}

fn all_options() -> [ReadOptions; 2] {
    [ReadOptions::default(), ReadOptions { ignore_asserts: true, dcx_fallback: DcxType::fallback_for(Game::Ds3) }]
}

/// Reads the files one by one through the headers.
fn read_each(
    files: &[BinderFileHeader],
    read: impl Fn(&BinderFileHeader) -> Result<usize>,
    stored: impl Fn(&BinderFileHeader) -> Result<usize>,
) -> bool {
    files.iter().filter(|file| read(file).is_ok() & stored(file).is_ok()).count() > 0
}

macro_rules! read_lazily {
    ($reader:expr) => {
        $reader.is_ok_and(|r| read_each(&r.files, |f| Ok(r.read_file(f)?.len()), |f| Ok(r.stored_bytes(f)?.len())))
    };
}

fn small_files(folder: &str) -> Vec<(String, Vec<u8>)> {
    let mut names: Vec<_> =
        std::fs::read_dir(path(folder)).unwrap().map(|f| f.unwrap().file_name().into_string().unwrap()).collect();
    names.sort();
    let files = names.into_iter().filter(|name| !name.ends_with(".json") && !name.contains("151552"));
    files.map(|name| (name.clone(), bytes(&format!("{folder}/{name}")))).collect()
}

#[test]
fn dcx() {
    let mut readable = 0;
    for (name, file) in small_files("dcx") {
        // Oodle is a library of its own and not there
        for options in all_options() {
            readable += damage(&name, &file, &|data| decompress_with(data, &options).is_ok());
        }
    }
    assert!(readable > 1000);
}

/// A few of the binders the generator wrote, and one with compressed files.
fn binders(kind: &str) -> Vec<(String, Vec<u8>, Vec<u8>)> {
    let blob = bytes(&format!("binder/{kind}.bin"));
    let mut binders = Vec::new();
    for (i, case) in cases(&json(&format!("binder/{kind}.json"))).iter().enumerate() {
        let format = Format::from_bits_retain(get(&case["Source"]["Format"]));
        if case["Read"].is_null() || i % 3 != 0 && !format.has_compression() {
            continue;
        }
        let part = &case["Written"];
        let [offset, bhd, bdt]: [usize; 3] = [get(&part["Offset"]), get(&part["Bhd"]), get(&part["Bdt"])];
        let (bhd, bdt) = blob[offset..offset + bhd + bdt].split_at(bhd);
        binders.push((format!("{kind} case {i}"), bhd.to_vec(), bdt.to_vec()));
    }
    let bdt = if kind.starts_with("BXF") { bytes(&format!("binder/{kind}_compressed.bdt")) } else { vec![] };
    binders.push((format!("compressed {kind}"), bytes(&format!("binder/{kind}_compressed.bhd")), bdt));
    binders
}

/// Reads a file and, if that works, writes it, which mustn't panic for odd values either.
fn read_and_write<T: SoulsFile>(data: &[u8], options: &ReadOptions) -> bool {
    read_file_with::<T>(data, options).is_ok_and(|(file, _)| {
        let _ = file.to_bytes();
        true
    })
}

fn is_written<T>(file: Result<T>, files: impl Fn(&T) -> &[BinderFile], write: impl Fn(&T) -> bool) -> bool {
    file.is_ok_and(|file| {
        write(&file);
        !files(&file).is_empty()
    })
}

#[test]
fn bnd3() {
    let mut readable = 0;
    for options in all_options() {
        for (name, file, _) in binders("BND3") {
            readable += damage(&name, &file, &|data| read_and_write::<Bnd3>(data, &options));
            readable += damage(&name, &file, &|data| read_lazily!(Bnd3Reader::new(data.to_vec(), &options)));
        }
    }
    assert!(readable > 1000);
}

#[test]
fn bnd4() {
    let mut readable = 0;
    for options in all_options() {
        let mut files = binders("BND4");
        for name in ["binder/BND4.bnd.dcx", "binder/hash_table_13_13.bnd"] {
            files.push((name.into(), bytes(name), vec![]));
        }
        for (name, file, _) in files {
            readable += damage(&name, &file, &|data| read_and_write::<Bnd4>(data, &options));
            readable += damage(&name, &file, &|data| read_lazily!(Bnd4Reader::new(data.to_vec(), &options)));
        }
    }
    assert!(readable > 1000);
}

#[test]
fn bxf3() {
    let mut readable = 0;
    for options in all_options() {
        for (name, bhd, bdt) in binders("BXF3") {
            let read = |bhd: &[u8], bdt: &[u8]| {
                is_written(Bxf3::read_with(bhd, bdt, &options), |b| &b.files, |b| b.write().is_ok())
            };
            readable += damage(&name, &bhd, &|bhd| read(bhd, &bdt));
            readable += damage(&name, &bdt, &|bdt| read(&bhd, bdt));
            readable += damage(&name, &bhd, &|bhd| read_lazily!(Bxf3Reader::new(bhd, bdt.clone(), &options)));
        }
    }
    assert!(readable > 1000);
}

#[test]
fn bxf4() {
    let mut readable = 0;
    for options in all_options() {
        for (name, bhd, bdt) in binders("BXF4") {
            let read = |bhd: &[u8], bdt: &[u8]| {
                is_written(Bxf4::read_with(bhd, bdt, &options), |b| &b.files, |b| b.write().is_ok())
            };
            readable += damage(&name, &bhd, &|bhd| read(bhd, &bdt));
            readable += damage(&name, &bdt, &|bdt| read(&bhd, bdt));
            readable += damage(&name, &bhd, &|bhd| read_lazily!(Bxf4Reader::new(bhd, bdt.clone(), &options)));
        }
    }
    assert!(readable > 1000);
}

#[test]
fn archives() {
    let mut readable = 0;
    for case in cases(&json("bhd5.json")) {
        let game: bhd5::Game = get(&case["Game"]);
        readable += damage(&format!("BHD5 {game:?}"), &hex(&case["File"]), &|data| {
            Bhd5::read(data, game).is_ok_and(|bhd| {
                let _ = bhd.write();
                true
            })
        });
    }
    for (name, game) in [("DS3/Data1", bhd5::Game::DarkSouls3), ("ER/sd/sd", bhd5::Game::EldenRing)] {
        let bdt = bytes(&format!("archive/{name}.bdt"));
        let hash = BhdDictionary::compute_hash("/chr/c0000.anibnd.dcx", game);
        readable += damage(name, &bytes(&format!("archive/{name}.bhd")), &|data| {
            Bhd5::read(data, game).is_ok_and(|bhd| {
                let files: Vec<_> = bhd.buckets.iter().flatten().map(|file| (file, file.read_file(&bdt))).collect();
                files.iter().any(|(file, data)| file.file_name_hash == hash && data.is_ok())
            })
        });
    }
    assert!(readable > 1000);
}

#[test]
fn encrypted_files() {
    let options = ReadOptions::default();
    let mut readable = 0;
    for case in cases(&json("regulations.json")) {
        let game: Game = get(&case["Game"]);
        for data in [&case["Encrypted"], &case["Plain"]] {
            readable += damage(&format!("{game:?} regulation"), &hex(data), &|data| {
                decrypt_regulation(data, game, &options).is_ok()
            });
        }
    }
    for case in cases(&json("crypto.json")["Saves"]) {
        readable +=
            damage("save", &hex(&case["Encrypted"]), &|data| decrypt_sl2_file(data, &keys::DS3_SAVE_KEY).is_ok());
    }

    let header = bytes("archive/DS2S/GameDataEbl.bhd");
    readable += damage("RSA key", &bytes("archive/DS2S/GameDataKeyCode.pem"), &|pem| {
        let key = std::str::from_utf8(pem).ok().and_then(|pem| crypto::RsaKey::from_pem(pem).ok());
        key.is_some_and(|key| crypto::decrypt_rsa(&header, &key).is_ok())
    });
    let key = crypto::RsaKey::from_pem(std::str::from_utf8(&bytes("archive/DS2S/GameDataKeyCode.pem")).unwrap());
    let key = key.unwrap();
    readable += damage("RSA data", &header, &|data| crypto::decrypt_rsa(data, &key).is_ok());
    assert!(readable > 1000);
}
