//! The ESDs in a binder: which are kept, replaced, added and removed on saving, and how new ones are named.
//!
//! FromSoftware sorts them by name, with IDs that count up from the first, one folder and the same flags, and each ESD has
//! the name of its file. A binder that is laid out like that stays so when ESDs are added or removed. Others, such as
//! some of DS1R's, keep their order, and an added ESD goes last with the next ID.

use regex::Regex;
use sb_containers::BinderFile;
use sb_io::encoding::to_lower_invariant;
use sb_io::{Error, Result, SoulsFile};
use sb_scripts::esd::{Condition, Esd, State};
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

/// The bytecode of a condition that always passes: `1`.
pub const ALWAYS: [u8; 2] = [0x41, 0xA1];

pub fn is_esd(file: &BinderFile) -> bool {
    file.name.as_deref().is_some_and(|name| to_lower_invariant(name).ends_with(".esd"))
}

/// The file's name without its folder.
pub fn entry_name(file: &BinderFile) -> &str {
    split_name(file).1
}

fn split_name(file: &BinderFile) -> (&str, &str) {
    let name = file.name.as_deref().unwrap_or_default();
    name.split_at(name.rfind(['\\', '/']).map_or(0, |separator| separator + 1))
}

/// Whether they are sorted by name, with IDs that count up by one.
pub fn is_canonical<'a>(esds: impl IntoIterator<Item = &'a BinderFile>) -> bool {
    let mut esds = esds.into_iter();
    let Some(mut last) = esds.next() else { return true };
    esds.all(|esd| {
        let last = std::mem::replace(&mut last, esd);
        entry_name(last).encode_utf16().lt(entry_name(esd).encode_utf16()) && esd.id == last.id.wrapping_add(1)
    })
}

/// An ESD that a binder should have.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WantedEsd {
    /// With the extension.
    pub entry_name: String,
    /// `None` keeps the bytes of the one that is there.
    pub bytes: Option<Vec<u8>>,
}

/// Makes the ESDs among the files of a binder the wanted ones. `retarget` is for a binder made from another: the names of the old and the
/// new one, for the folder that is named after it. After an error the binder can be half changed.
pub fn apply(files: &mut Vec<BinderFile>, wanted: Vec<WantedEsd>, retarget: Option<(&str, &str)>) -> Result<()> {
    let error = |problem: &str| Err(Error::invalid_operation(problem));
    if let Some((from, to)) = retarget {
        for file in files.iter_mut().filter(|file| is_esd(file)) {
            let (folder, name) = split_name(file);
            file.name = Some(retarget_prefix(folder, from, to) + name);
        }
    }
    let Some(template) = files.iter().find(|file| is_esd(file)) else {
        return error("the binder has no .esd entry to copy the layout from");
    };
    let (flags, compression_type, first_id) = (template.flags, template.compression_type, template.id);
    let folder = split_name(template).0.to_owned();
    let is_canonical = is_canonical(files.iter().filter(|file| is_esd(file)));

    let mut there = HashSet::new();
    for file in files.iter().filter(|file| is_esd(file)) {
        if !there.insert(to_lower_invariant(entry_name(file))) {
            return error(&format!("the binder has two entries named {}", entry_name(file)));
        }
    }
    let count = wanted.len();
    let mut wanted_names = HashSet::with_capacity(count);
    let mut replaced = HashMap::new();
    let mut added = Vec::new();
    for WantedEsd { entry_name, bytes } in wanted {
        let key = to_lower_invariant(&entry_name);
        wanted_names.insert(key.clone());
        match (there.contains(&key), bytes) {
            (true, None) => {}
            (true, Some(bytes)) => drop(replaced.insert(key, bytes)),
            (false, bytes) => added.push((entry_name, bytes)),
        }
    }
    if wanted_names.len() != count {
        return error("two ESDs have the same name");
    }

    let is_changed = !added.is_empty() || there.len() + added.len() != count;
    files.retain_mut(|file| {
        if !is_esd(file) {
            return true;
        }
        let key = to_lower_invariant(entry_name(file));
        if let Some(bytes) = replaced.remove(&key) {
            file.bytes = bytes;
        }
        wanted_names.contains(&key)
    });
    let mut next_id = files.iter().map(|file| file.id).max().map_or(first_id, |last| last.wrapping_add(1));
    for (name, bytes) in added {
        let Some(bytes) = bytes else { return error(&format!("no bytes for the new entry {name}")) };
        let file =
            BinderFile { compression_type, ..BinderFile::new(flags, next_id, Some(folder.clone() + &name), bytes) };
        next_id = next_id.wrapping_add(1);
        files.push(file);
    }

    if is_changed && is_canonical {
        // What isn't an ESD comes first
        let (mut esds, others): (Vec<_>, Vec<_>) = files.drain(..).partition(is_esd);
        esds.sort_by_cached_key(|file| entry_name(file).encode_utf16().collect::<Vec<_>>());
        let mut id = first_id;
        for esd in &mut esds {
            esd.id = id;
            id = id.wrapping_add(1);
        }
        files.extend(others.into_iter().chain(esds));
    }
    Ok(())
}

/// The folder of a binder's files with the part that is named after the binder renamed, if there is one.
pub fn retarget_prefix(folder: &str, from: &str, to: &str) -> String {
    let from = to_lower_invariant(from);
    let mut parts: Vec<_> = folder.split('\\').collect();
    if let Some(part) = parts.iter_mut().rfind(|part| to_lower_invariant(part) == from) {
        *part = to;
    }
    parts.join("\\")
}

/// A copy for a new file. It gets the name of the file if the original has that of its own.
pub fn copy(source: &Esd, source_name: &str, new_name: &str) -> Result<Esd> {
    let mut copy = Esd::from_bytes(&source.to_bytes()?)?;
    if let Some(name) = renamed_internal_name(source, source_name, new_name) {
        copy.name = Some(name);
    }
    Ok(copy)
}

/// The name an ESD gets when its file is renamed, or `None` when it stays as it is.
pub fn renamed_internal_name(esd: &Esd, old_name: &str, new_name: &str) -> Option<String> {
    let follows = esd.name.as_deref().is_some_and(|name| to_lower_invariant(name) == to_lower_invariant(old_name));
    follows.then(|| new_name.to_owned())
}

/// A new ESD in the format of another. Machine 1 goes from state 0 to state 1 and stops there, as the smallest original talk
/// ESDs do.
pub fn blank(sibling: Option<&Esd>, name: &str) -> Esd {
    let mut esd = match sibling {
        Some(sibling) => Esd {
            unk70: sibling.unk70,
            unk74: sibling.unk74,
            unk78: sibling.unk78,
            unk7c: sibling.unk7c,
            ..Esd::new(sibling.long_format, sibling.dark_souls_count)
        },
        None => Esd::new(true, 3),
    };
    esd.name = match sibling {
        Some(sibling) if sibling.name.as_deref().unwrap_or_default().is_empty() => sibling.name.clone(),
        _ => Some(name.to_owned()),
    };
    let always = Condition { target_state: Some(1), evaluator: ALWAYS.to_vec(), ..Condition::default() };
    let start = State { conditions: vec![esd.add_condition(always)], ..State::default() };
    esd.state_groups.insert(1, [(0, start), (1, State::default())].into_iter().collect());
    esd
}

/// Letters, digits and `_`, each a single UTF-16 unit for C#.
fn is_file_name(name: &str) -> bool {
    static NAME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\A[\p{L}\p{Nd}_]+\z").expect("the pattern is fixed"));
    NAME.is_match(name) && name.chars().all(|c| c.len_utf16() == 1)
}

fn is_taken<'a>(name: &str, taken: impl IntoIterator<Item = &'a str>) -> bool {
    let name = to_lower_invariant(name);
    taken.into_iter().any(|taken| to_lower_invariant(taken) == name)
}

/// Why a new binder or loose file can't have this name (without extensions), as a localization key. Binders of talk ESDs
/// are named after their map.
pub fn container_name_refusal<'a>(
    name: &str,
    is_talk_binder: bool,
    taken: impl IntoIterator<Item = &'a str>,
) -> Option<&'static str> {
    static MAP: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"\Am\d\d_\d\d_\d\d_\d\d\z").expect("the pattern is fixed"));
    if !is_file_name(name) {
        return Some("ESD_File_Name_Invalid");
    }
    if is_talk_binder && !MAP.is_match(name) {
        return Some("ESD_File_Binder_Name_Map");
    }
    is_taken(name, taken).then_some("ESD_File_Name_Taken")
}

/// Why a new ESD in a binder can't have this name (without the extension), as a localization key. Talk ESDs are named `t`
/// and digits.
pub fn name_refusal<'a>(name: &str, taken: impl IntoIterator<Item = &'a str>, is_talk: bool) -> Option<&'static str> {
    static TALK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\At\d+\z").expect("the pattern is fixed"));
    if !is_file_name(name) {
        return Some("ESD_File_Name_Invalid");
    }
    if is_talk && !TALK.is_match(name) {
        return Some("ESD_File_Name_Talk");
    }
    is_taken(name, taken).then_some("ESD_File_Name_Taken")
}

/// A free name for a copy: of a talk ESD the next free ID, otherwise with `_copy`.
pub fn suggest_name<'a>(source: &str, taken: impl IntoIterator<Item = &'a str>) -> String {
    let taken: HashSet<_> = taken.into_iter().map(to_lower_invariant).collect();
    let is_free = |name: &String| !taken.contains(&to_lower_invariant(name));
    if let Some((digits, id)) = source.strip_prefix('t').and_then(|id| Some((id, parse_id(id)?))) {
        let width = digits.encode_utf16().count();
        let mut next = id.wrapping_add(1);
        let end = id.wrapping_add(100_000);
        while next < end {
            let id = next.to_string();
            let candidate = format!("t{}{id}", "0".repeat(width.saturating_sub(id.len())));
            if is_free(&candidate) {
                return candidate;
            }
            next += 1;
        }
    }
    let copy = format!("{source}_copy");
    match is_free(&copy) {
        true => copy,
        false => (2..).map(|number: u32| format!("{copy}{number}")).find(is_free).unwrap_or(copy),
    }
}

/// As `long.TryParse`, which allows spaces around the number, a sign, and nulls behind it.
fn parse_id(text: &str) -> Option<i64> {
    let is_space = |c: char| matches!(c, ' ' | '\t'..='\r');
    text.trim_end_matches('\0').trim_matches(is_space).parse().ok()
}
