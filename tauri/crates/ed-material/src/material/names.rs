//! The names of material files. A path in a binder is a full one of FromSoftware's machines, such as
//! `N:\GR\data\INTERROOT_win64\material\matbin\c4800_Body.matbin`; models find a material by its short name, `c4800_Body`.

use std::ops::Range;

/// Where the file name begins. FromSoftware's paths have backslashes on every system.
fn name_start(path: &str) -> usize {
    path.rfind(['\\', '/']).map_or(0, |at| at + 1)
}

/// The file name without its folder and last extension.
pub fn short_name(path: &str) -> &str {
    let name = &path[name_start(path)..];
    name.rfind('.').map_or(name, |dot| &name[..dot])
}

/// The path with another short name, in the same folder and with the same extension.
pub fn with_short_name(path: &str, name: &str) -> String {
    let (folder, old) = path.split_at(name_start(path));
    let extension = old.rfind('.').map_or("", |dot| &old[dot..]);
    // A dot at the end is no extension
    format!("{folder}{name}{}", if extension == "." { "" } else { extension })
}

/// Whether two names are the same when case doesn't count (`StringComparison.OrdinalIgnoreCase`).
pub fn same_name(a: &str, b: &str) -> bool {
    if a.is_ascii() && b.is_ascii() {
        a.eq_ignore_ascii_case(b)
    } else {
        name_key(a) == name_key(b)
    }
}

/// Equal for names that [`same_name`] calls the same, and sorts as `StringComparer.OrdinalIgnoreCase` does.
pub fn name_key(name: &str) -> Vec<u16> {
    let mut units = Vec::with_capacity(name.len());
    for c in name.chars() {
        units.extend_from_slice(upper(c).encode_utf16(&mut [0; 2]));
    }
    units
}

/// .NET changes one character for one, and none that isn't ASCII into one that is.
fn upper(c: char) -> char {
    let mut upper = c.to_uppercase();
    match (upper.next(), upper.next()) {
        (Some(one), None) if one.is_ascii() == c.is_ascii() && one.len_utf16() == c.len_utf16() => one,
        _ => c,
    }
}

/// Where a text has another in it when case doesn't count, as a range of bytes. An empty one is nowhere.
pub fn find_name(text: &str, part: &str) -> Option<Range<usize>> {
    if part.is_empty() {
        return None;
    }
    if text.is_ascii() && part.is_ascii() {
        let mut windows = text.as_bytes().windows(part.len());
        let start = windows.position(|window| window.eq_ignore_ascii_case(part.as_bytes()))?;
        return Some(start..start + part.len());
    }
    let matches = |rest: &str| {
        let mut chars = rest.chars();
        let is_same = part.chars().all(|c| chars.next().is_some_and(|other| upper(other) == upper(c)));
        is_same.then(|| rest.len() - chars.as_str().len())
    };
    text.char_indices().find_map(|(start, _)| Some(start..start + matches(&text[start..])?))
}
