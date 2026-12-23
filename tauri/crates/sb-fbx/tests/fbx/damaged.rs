//! Damaged files: read as in C#, or an error where C# fails.

use crate::ascii;
use crate::common::{bytes, damage, has_same_math, hash, text, Rng};
use crate::dump;
use crate::scenes::{scene_text, UNREADABLE};
use sb_fbx::{FbxDocument, FbxNode};

/// The first half of the hash of what a file is read as, or - if it can't be read.
fn read(bytes: &[u8]) -> String {
    FbxDocument::from_bytes(bytes).map_or("-".to_owned(), |d| hash(dump::document(&d).as_bytes())[..8].to_owned())
}

/// Every byte changed in four ways, and the file cut off at every length.
#[test]
fn binary_files_with_a_changed_byte() {
    for line in text("binary/damaged.txt").lines() {
        let [name, at, expected @ ..] = &line.split(' ').collect::<Vec<_>>()[..] else { panic!("{line}") };
        let at: usize = at.parse().unwrap();
        let mut file = bytes(&format!("binary/{name}.fbx"));
        let mut actual = vec![read(&file[..at])];
        for value in [file[at] ^ 1, file[at] ^ 0x80, 0, 0xFF] {
            let before = std::mem::replace(&mut file[at], value);
            actual.push(read(&file));
            file[at] = before;
        }
        assert_eq!(actual, expected, "{name} at {at}");
    }
}

#[test]
fn ascii_files_with_changes() {
    let cases = ascii::cases();
    for line in text("ascii_damaged.txt").lines() {
        let mut expected = line.split(' ');
        let name = expected.next().unwrap();
        let (_, bytes, _) = cases.iter().find(|case| case.0 == name).unwrap();
        for (seed, expected) in expected.enumerate() {
            let damaged = damage(bytes, seed as u64);
            let shown = String::from_utf8_lossy(&damaged);
            assert_eq!(read(&damaged), expected, "{name}, seed {seed}: {shown}");
        }
    }
}

#[test]
fn scenes_with_changes() {
    for line in text("scenes/damaged.txt").lines() {
        let mut expected = line.split(' ');
        let name = expected.next().unwrap();
        let file = bytes(&format!("scenes/{name}.fbx"));
        for (seed, expected) in expected.enumerate() {
            let actual = scene_text(&damage(&file, seed as u64));
            if has_same_math() {
                let short = if actual == UNREADABLE { "-" } else { &hash(actual.as_bytes())[..8] };
                assert_eq!(short, expected, "{name}, seed {seed}: {actual}");
            } else {
                assert_eq!(actual == UNREADABLE, expected == "-", "{name}, seed {seed}");
            }
        }
    }
}

/// Arrays whose compressed bytes just fill .NET's buffer of 8 KB, with one of the last bytes changed. It depends on
/// where the buffer ends whether the wrong checksum is noticed.
#[test]
fn arrays_with_a_wrong_checksum() {
    for line in text("binary/checksums.txt").lines() {
        let (count, expected) = line.split_once(' ').unwrap();
        let count: usize = count.parse().unwrap();
        let mut rng = Rng(count as u64);
        let values: Vec<i32> = (0..count).map(|_| rng.next() as i32).collect();
        let document = FbxDocument { nodes: vec![FbxNode::new("Array").with(values)], ..FbxDocument::default() };
        let file = document.to_bytes().unwrap();
        let end = u32::from_le_bytes(*file[27..].first_chunk().unwrap()) as usize;
        let changed = |back: usize| {
            let mut changed = file.clone();
            changed[end - back] ^= 1;
            read(&changed)
        };
        assert_eq!((1..9).map(changed).collect::<Vec<_>>().join(" "), expected, "{count} values");
    }
}
