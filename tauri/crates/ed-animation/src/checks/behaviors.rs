use std::collections::HashSet;

use sb_containers::{Bnd4Reader, ReadOptions};
use sb_contract::Result;
use sb_project::project_model::{FileEntry, FileKind, Locator};
use sb_project::vfs::FileSystem;
use sb_settings::Localization;

/// The animations that the behaviors of some characters name. `None` when none of them has any, so that nothing can be said.
///
/// The files are searched for names of clips, which is far quicker than reading the graphs. A name that is there for another
/// reason counts too.
pub fn behavior_clips(
    files: &dyn FileSystem,
    locator: &Locator,
    options: &ReadOptions,
    words: &Localization,
    characters: &[&str],
) -> Option<HashSet<i64>> {
    let is_wanted = |entry: &&FileEntry| characters.iter().any(|name| entry.name.eq_ignore_ascii_case(name));
    let entries: Vec<_> = locator.list(FileKind::HavokBehaviors).iter().filter(is_wanted).collect();
    if entries.is_empty() {
        return None;
    }
    let mut found = HashSet::new();
    for entry in entries {
        let mut read = || -> Result<()> {
            let Some(data) = files.try_read(&entry.path)? else { return Ok(()) };
            let binder = Bnd4Reader::new(data.to_vec(), options)?;
            for file in &binder.files {
                if file.name.as_deref().is_some_and(|name| name.to_ascii_lowercase().ends_with(".hkx")) {
                    let data = binder.read_file(file)?;
                    add_clips(&sb_containers::unwrap_dcx(&data, options)?.0, &mut found);
                }
            }
            Ok(())
        };
        if let Err(error) = read() {
            let message = words.format("ANIM_Used_Behavior_Failed", &[&entry.path.as_str()]);
            tracing::error!(priority = "high", details = %error, "{message}");
        }
    }
    Some(found)
}

/// Every `a000_003000` in a file.
fn add_clips(data: &[u8], found: &mut HashSet<i64>) {
    const LENGTH: usize = "a000_003000".len();
    let mut rest = data;
    while let Some(at) = rest.iter().position(|byte| *byte == b'a') {
        rest = &rest[at..];
        match rest.get(..LENGTH).and_then(id_of) {
            Some(id) => {
                found.insert(id);
                rest = &rest[LENGTH..];
            }
            None => rest = &rest[1..],
        }
    }
}

fn id_of(name: &[u8]) -> Option<i64> {
    let digits = |digits: &[u8]| {
        let digit = |all: i64, byte: &u8| byte.is_ascii_digit().then(|| all * 10 + i64::from(byte - b'0'));
        digits.iter().try_fold(0, digit)
    };
    (name[4] == b'_').then_some(())?;
    Some(digits(&name[1..4])? * 1_000_000 + digits(&name[5..])?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_names_in_any_bytes() {
        let mut found = HashSet::new();
        add_clips(b"\xffaa000_003000\0a012_345678a01_3000 a001_00300 A002_000001a003_00000", &mut found);
        assert_eq!(found, HashSet::from([3000, 12_345_678]));
    }
}
