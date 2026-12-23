//! Compares every reader with the C# one (tauri/parity/GameReadFixtures.cs): whole reports of files made by hand, and hashes of
//! the reports of many damaged ones. `GROUP=flver` runs the files of one group.

use std::collections::{BTreeMap, HashMap};
use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::{env, fs};

use sb_containers::Game;
use sb_gameread::{testing, GameReadReport};
use serde::de::DeserializeOwned;
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Case {
    name: String,
    reader: String,
    game: Game,
    r#as: String,
    file: String,
    length: usize,
    edits: Vec<Change>,
    report: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Change {
    at: usize,
    bytes: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Fuzz {
    reader: String,
    game: Game,
    r#as: String,
    file: String,
    hashes: String,
}

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

/// The groups that have a file with this ending, with what is in it.
fn groups<T: DeserializeOwned>(ending: &str) -> BTreeMap<String, Vec<T>> {
    let wanted = env::var("GROUP").ok();
    let files = fs::read_dir(fixtures()).unwrap().map(|entry| entry.unwrap().path());
    let groups = files.filter_map(|path| {
        let group = path.file_name()?.to_str()?.strip_suffix(ending)?.to_owned();
        let is_wanted = wanted.as_ref().is_none_or(|wanted| *wanted == group);
        is_wanted.then(|| (group, serde_json::from_slice(&fs::read(&path).unwrap()).unwrap()))
    });
    groups.collect()
}

/// `sb-nav/nva/er.bin` is in the fixtures of sb-nav.
fn load(path: &str) -> Vec<u8> {
    let (name, file) = path.split_once('/').unwrap();
    fs::read(fixtures().join("../../..").join(name).join("tests/fixtures").join(file)).unwrap()
}

fn describe(reader: &str, game: Game, name: &str, data: &[u8]) -> Vec<String> {
    let report = match testing::read(reader, game, name, data) {
        Ok(Some(report)) => report,
        Ok(None) => return vec!["not for this reader".to_owned()],
        Err(_) => return vec!["the check failed".to_owned()],
    };
    let mut lines = Vec::new();
    for issue in &report.issues {
        lines.push(format!("- {:?} {} {} {}", issue.severity, issue.rule, issue.offset, issue.message));
    }
    let mut counts: Vec<_> = report.counts.iter().filter(|(_, count)| **count > GameReadReport::MAX_PER_RULE).collect();
    counts.sort_unstable();
    lines.extend(counts.iter().map(|(rule, count)| format!("{count} of {rule}")));
    lines.push(if report.broken { "broken" } else { "loads" }.to_owned());
    lines
}

#[test]
fn reports_of_files_made_by_hand() {
    let mut wrong = String::new();
    for (group, cases) in groups::<Case>(".cases.json") {
        for case in cases {
            let mut data = load(&case.file);
            data.resize(case.length, 0);
            for edit in case.edits {
                let bytes = (0..edit.bytes.len()).step_by(2).map(|at| u8::from_str_radix(&edit.bytes[at..at + 2], 16));
                for (at, byte) in bytes.enumerate() {
                    data[edit.at + at] = byte.unwrap();
                }
            }
            let found = describe(&case.reader, case.game, &case.r#as, &data);
            if found != case.report {
                writeln!(wrong, "\n{group}: {} ({:?})", case.name, case.game).unwrap();
                for (mark, lines, others) in [("C# only", &case.report, &found), ("Rust only", &found, &case.report)] {
                    for line in lines.iter().filter(|line| !others.contains(line)) {
                        writeln!(wrong, "  {mark}: {line}").unwrap();
                    }
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong}");
}

#[test]
fn reports_of_damaged_files() {
    let mut wrong = String::new();
    let mut count = 0;
    for (group, entries) in groups::<Fuzz>(".fuzz.json") {
        for (entry, fuzz) in entries.iter().enumerate() {
            let file = load(&fuzz.file);
            let hashes = fuzz.hashes.as_bytes().chunks(8).map(|hash| std::str::from_utf8(hash).unwrap());
            for (seed, hash) in hashes.enumerate().filter(|(_, hash)| *hash != "--slow--") {
                let report =
                    describe(&fuzz.reader, fuzz.game, &fuzz.r#as, &damage(file.clone(), seed as u64)).join("\n");
                if format!("{:08x}", fnv(&report)) == hash {
                    continue;
                }
                count += 1;
                if count <= 5 {
                    let what = format!("{group}:{entry}:{seed}");
                    writeln!(
                        wrong,
                        "\n{what} ({:?} {}). GAMEREAD_SHOW={what} shows it in C#. Rust:\n{report}",
                        fuzz.game, fuzz.file
                    )
                    .unwrap();
                }
            }
        }
    }
    assert!(count == 0, "{count} reports differ{wrong}");
}

#[test]
fn every_reader_is_compared() {
    if env::var("GROUP").is_ok() {
        return;
    }
    let mut cases: HashMap<_, usize> = HashMap::new();
    for case in groups::<Case>(".cases.json").into_values().flatten() {
        *cases.entry(case.reader).or_default() += 1;
    }
    let missing: Vec<_> = testing::readers().filter(|reader| !cases.contains_key(*reader)).collect();
    assert!(missing.is_empty(), "no cases for {missing:?}");
}

/// FNV-1a, folded to 32 bits.
fn fnv(text: &str) -> u32 {
    let hash = text
        .bytes()
        .fold(0xCBF2_9CE4_8422_2325_u64, |hash, byte| (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01B3));
    (hash ^ (hash >> 32)) as u32
}

/// The same as `Damage` in GameReadFixtures.cs.
fn damage(mut data: Vec<u8>, seed: u64) -> Vec<u8> {
    if seed == 0 || data.len() < 8 {
        return data;
    }
    let mut state = seed;
    let mut next = |below: u64| {
        state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        (z ^ (z >> 31)) % below
    };
    for _ in 0..1 + next(3) {
        let length = data.len() as u64;
        if next(24) == 0 {
            data.truncate(8 + next(length - 7) as usize);
            continue;
        }
        let width = 1_usize << next(4);
        let range = match next(3) {
            0 => length.min(0x80),
            1 => length.min(0x400),
            _ => length,
        };
        let at = (next(range) as usize & width.wrapping_neg()).min(data.len() - width);
        let mut old = [0; 8];
        old[..width].copy_from_slice(&data[at..at + width]);
        let old = u64::from_le_bytes(old);
        let value = match next(12) {
            0 => 0,
            1 => 1,
            2 => u64::MAX,
            3 => u64::MAX >> (65 - 8 * width),
            4 => 1 << (8 * width - 1),
            5 => old.wrapping_add(1),
            6 => old.wrapping_sub(1),
            7 => old ^ 1 << next(width as u64 * 8),
            8 => next(0x100),
            9 => next(length),
            10 => next(length) & !7,
            _ => next(u64::MAX),
        };
        data[at..at + width].copy_from_slice(&value.to_le_bytes()[..width]);
    }
    data
}
