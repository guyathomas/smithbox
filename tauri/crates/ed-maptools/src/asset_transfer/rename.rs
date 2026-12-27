//! A map piece's file under another name (`MapPieceRename.cs`).

use ed_material::containers::Containers;
use sb_containers::{is_dcx, unwrap_dcx};
use sb_contract::Result;
use sb_project::project_model::compress_for_save;
use sb_project::vfs::Text;

/// What a map piece and its map were called, and are now.
#[derive(Debug, Clone, Copy)]
pub struct NewNames<'a> {
    pub stem: (&'a str, &'a str),
    pub map: (&'a str, &'a str),
}

/// The file with the new name of the model in the files of a binder and inside of them, or in a loose model. The compression
/// stays.
pub fn rename(data: &[u8], names: &NewNames, containers: &Containers, text: &Text) -> Result<Vec<u8>> {
    let (plain, compression) = unwrap_dcx(data, &containers.options)?;
    let (old, new) = names.stem;
    let is_old = plain.starts_with(b"BND3");
    let renamed = if is_old || plain.starts_with(b"BND4") {
        let (mut binder, _) = containers.read(&plain, is_old)?;
        for file in binder.files_mut() {
            if let Some(name) = &mut file.name {
                *name = replace_ignoring_case(&replace_ignoring_case(name, old, new), names.map.0, names.map.1);
            }
            replace_stem(&mut file.bytes, old, new);
        }
        binder.write()?
    } else {
        let mut data = plain.into_owned();
        replace_stem(&mut data, old, new);
        data
    };
    compress_for_save(renamed, compression, text)
}

fn replace_ignoring_case(text: &str, old: &str, new: &str) -> String {
    if old.is_empty() {
        return text.to_owned();
    }
    let (lower, old) = (text.to_ascii_lowercase(), old.to_ascii_lowercase());
    let mut result = String::with_capacity(text.len());
    let mut from = 0;
    for (at, found) in lower.match_indices(&old) {
        result.push_str(&text[from..at]);
        result.push_str(new);
        from = at + found.len();
    }
    result + &text[from..]
}

/// Puts a name in the place of another one of the same length wherever it is a whole word, in UTF-16 or in ASCII. Each letter
/// keeps its case. Compressed data stays as it is.
pub fn replace_stem(data: &mut [u8], old: &str, new: &str) {
    if old.is_empty() || old.len() != new.len() || is_dcx(data) {
        return;
    }
    for wide in [true, false] {
        let width = if wide { 2 } else { 1 };
        let length = old.len() * width;
        let mut at = 0;
        while at + length <= data.len() {
            let is_word = matches(&data[at..], old, wide)
                && at.checked_sub(width).is_none_or(|before| !is_alphanumeric(&data[before..], wide))
                && !is_alphanumeric(&data[at + length..], wide);
            if !is_word {
                at += 1;
                continue;
            }
            for (index, letter) in new.bytes().enumerate() {
                let place = &mut data[at + index * width];
                *place =
                    if place.is_ascii_uppercase() { letter.to_ascii_uppercase() } else { letter.to_ascii_lowercase() };
            }
            at += length;
        }
    }
}

fn matches(data: &[u8], text: &str, wide: bool) -> bool {
    let width = if wide { 2 } else { 1 };
    let mut letters = data.chunks_exact(width).zip(text.bytes());
    letters.all(|(at, letter)| at[0].eq_ignore_ascii_case(&letter) && (!wide || at[1] == 0))
}

fn is_alphanumeric(data: &[u8], wide: bool) -> bool {
    match data {
        [letter, 0, ..] if wide => letter.is_ascii_alphanumeric(),
        [letter, ..] if !wide => letter.is_ascii_alphanumeric(),
        _ => false,
    }
}
