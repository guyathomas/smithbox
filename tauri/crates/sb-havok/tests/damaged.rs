//! Reads damaged copies of every fixture. Some are compared with what the C# library makes of them
//! (tauri/parity, HavokFixtures).

use sb_havok::{file, profile, tagfile, HavokDocument, HavokFileInfo, HavokProfile, ObjectGraph, ObjectId};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

/// Counts what each thread holds, to notice when a damaged count makes reading take far more memory than the file has.
struct Counting;

thread_local! {
    static HELD: Cell<isize> = const { Cell::new(0) };
    static MOST: Cell<isize> = const { Cell::new(0) };
}

fn count(size: isize) {
    // Fails while the thread ends, which doesn't matter
    let _ = HELD.try_with(|held| {
        held.set(held.get() + size);
        let _ = MOST.try_with(|most| most.set(most.get().max(held.get())));
    });
}

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        count(layout.size() as isize);
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        count(-(layout.size() as isize));
        unsafe { System.dealloc(pointer, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

fn most_memory(action: impl FnOnce()) -> isize {
    let before = HELD.get();
    MOST.set(before);
    action();
    MOST.get() - before
}

fn directory() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(directory().join(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
}

/// FNV-1a, folded to 32 bits.
fn hash(data: &[u8]) -> u32 {
    let hash = data.iter().fold(0xCBF29CE484222325u64, |hash, &b| (hash ^ u64::from(b)).wrapping_mul(0x100000001B3));
    (hash ^ (hash >> 32)) as u32
}

struct Random(u64);

impl Random {
    fn below(&mut self, limit: usize) -> usize {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 33) as usize % limit
    }

    /// Changes one to three places: bytes anywhere, or whole words that are replaced by one from a table row nearby,
    /// which mostly gives files that still make sense but whose pointers, counts and types are mixed up. The same as
    /// Damage in HavokFixtures.
    fn damage(&mut self, data: &[u8], words: bool) -> Vec<u8> {
        let mut damaged = data.to_vec();
        let times = 1 + self.below(3);
        for _ in 0..times {
            if words {
                let word = self.below(data.len() / 4) * 4;
                let row = if self.below(2) == 0 { 8 } else { 12 };
                let other = word as i64 + row * (self.below(17) as i64 - 8);
                if let Some(other) = usize::try_from(other).ok().filter(|other| other + 4 <= data.len()) {
                    damaged[word..word + 4].copy_from_slice(&data[other..other + 4]);
                }
                continue;
            }
            let at = self.below(data.len());
            match self.below(4) {
                0 => {
                    let bit = self.below(8);
                    damaged[at] ^= 1 << bit;
                }
                1 => damaged[at] = [0, 1, 0x7F, 0x80, 0xFF][self.below(5)],
                kind => {
                    let from = self.below(data.len());
                    let (at, from, length) = if kind == 2 { (at / 4 * 4, from / 4 * 4, 4) } else { (at, from, 8) };
                    let length = length.min(data.len() - at.max(from));
                    damaged[at..at + length].copy_from_slice(&data[from..from + length]);
                }
            }
        }
        damaged
    }
}

fn profile_of(name: &str) -> &'static HavokProfile {
    let name = name.rsplit('/').next().unwrap().trim_end_matches(".hkx");
    let names = [("des_51", &profile::DES_51), ("db_nt", &profile::DB_NT)];
    let found = names.iter().find(|(prefix, _)| name.starts_with(prefix)).map(|(_, profile)| *profile);
    found.or_else(|| HavokProfile::from_game(name.split('_').next().unwrap())).unwrap()
}

/// Any damage must give an error or odd values: never a panic, an endless loop or gigabytes of memory.
#[test]
fn damaged_files_do_not_panic() {
    let compendium = Arc::new(file::read_compendium(&fixture("tagfile/er_compendium.hkx"), &profile::ER).unwrap());
    let mut names = Vec::new();
    for folder in ["packfile", "tagfile"] {
        for entry in std::fs::read_dir(directory().join(folder)).unwrap() {
            let name = entry.unwrap().file_name().into_string().unwrap();
            if name.ends_with(".hkx") {
                names.push(format!("{folder}/{name}"));
            }
        }
    }
    names.sort();
    assert!(names.len() >= 58, "only {} fixtures were found", names.len());

    let mut random = Random(2);
    for name in &names {
        let data = fixture(name);
        let game = profile_of(name);
        let try_read = |data: &[u8], what: &dyn Fn() -> String| {
            let most = most_memory(|| {
                HavokFileInfo::read(data);
                if let Ok(document) = HavokDocument::read(data, game, Some(&compendium)) {
                    // It may not be writable, for example with a string that is as long as its field no more
                    let _ = document.write();
                }
                let _ = file::read_compendium(data, game);
                let _ = tagfile::read_type_descriptions(data);
            });
            // The limit on array contents is 4 times the file and 1 MB; as values they take several times that
            assert!(most < 64 << 20, "{name}, {}: took {} MB", what(), most >> 20);
        };
        for i in 0..64 {
            let length = data.len() * i / 64 + i % 4;
            try_read(&data[..length.min(data.len())], &|| format!("cut at {length}"));
        }
        for i in 0..150 {
            let words = i % 2 == 0;
            try_read(&random.damage(&data, words), &|| format!("damage {i}"));
        }
    }
}

/// The C# library reads a pointer back to an object it is still reading in a tagfile as null. This does the same to the
/// objects as they are here.
fn clear_pointers_back(graph: &mut ObjectGraph) {
    fn visit(graph: &mut ObjectGraph, id: ObjectId, finished: &mut HashMap<ObjectId, bool>) {
        if finished.contains_key(&id) {
            return;
        }
        finished.insert(id, false);
        let mut targets = Vec::new();
        graph[id].visit_pointers_mut(&mut |pointer| targets.push(*pointer));
        for (index, target) in targets.into_iter().enumerate() {
            let Some(target) = target else { continue };
            if finished.get(&target) == Some(&false) {
                let mut at = 0;
                graph[id].visit_pointers_mut(&mut |pointer| {
                    if at == index {
                        *pointer = None;
                    }
                    at += 1;
                });
            } else {
                visit(graph, target, finished);
            }
        }
        finished.insert(id, true);
    }
    let mut finished = HashMap::new();
    for id in graph.iter().map(|(id, _)| id).collect::<Vec<_>>() {
        visit(graph, id, &mut finished);
    }
}

/// A file the C# library can read must never be written back as anything else. It may be refused here, since the library
/// ignores some damage.
#[test]
fn damaged_files_are_written_as_csharp_does() {
    let json: serde_json::Value = serde_json::from_slice(&fixture("damaged.json")).unwrap();
    let compendium = Arc::new(file::read_compendium(&fixture("tagfile/er_compendium.hkx"), &profile::ER).unwrap());
    let (mut same, mut refused) = (0, 0);
    for file in json.as_array().unwrap() {
        let name = file["File"].as_str().unwrap();
        let data = fixture(&format!("{name}.hkx"));
        let compendium = name.ends_with("compendium").then_some(&compendium);
        for (kind, words) in [("Bytes", false), ("Words", true)] {
            let mut random = Random(1);
            for (i, expected) in file[kind].as_array().unwrap().iter().enumerate() {
                let damaged = random.damage(&data, words);
                let expected = u32::from_str_radix(expected.as_str().unwrap(), 16).unwrap();
                if expected == 0 {
                    continue;
                }
                let written = HavokDocument::read(&damaged, profile_of(name), compendium).and_then(|mut document| {
                    if name.starts_with("tagfile") {
                        clear_pointers_back(&mut document.objects);
                    }
                    document.write()
                });
                match written {
                    Ok(written) => {
                        assert_eq!(hash(&written), expected, "{name}, {kind} {i} is written differently");
                        same += 1;
                    }
                    Err(_) => refused += 1,
                }
            }
        }
    }
    assert!(same > 1500 && refused < same / 20, "{same} are the same and {refused} were refused");
}
