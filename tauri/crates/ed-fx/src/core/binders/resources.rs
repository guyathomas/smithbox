//! Textures, models and animations in the sfx binders of every game. How a binder holds them is read from its own files.

use super::{name, sibling_name, text};
use sb_containers::binder::FileFlags;
use sb_containers::BinderFile;
use std::cmp::Reverse;

/// Most games number the files of a binder by their kind: effects from 0, textures from 100000, models from 200000,
/// animations from 300000 and resource lists from 400000.
pub const KIND_BAND: i32 = 100_000;

/// The number and the ending in the name of a resource: `s008500_n.tpf` is 8500 and `_n`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResourceKey {
    pub id: i32,
    /// In lower case, empty for none.
    pub suffix: String,
}

/// None if the name isn't that of a resource. Folders and extensions don't matter.
pub fn resource_key(name: &str) -> Option<ResourceKey> {
    let name = text::file_name(name);
    let stem = match name.find('.') {
        Some(dot) if dot > 0 => &name[..dot],
        _ => name,
    };
    let rest = stem.strip_prefix(['s', 'S'])?;
    let end = rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len());
    Some(ResourceKey { id: text::parse_int(&rest[..end])?, suffix: sb_io::encoding::to_lower_invariant(&rest[end..]) })
}

/// A file to add with [`add_resource`].
#[derive(Debug, Clone, Copy)]
pub struct NewResource<'a> {
    /// `s12345_a.tpf`, `s0003.flver`, `s008500.flv`, `s04002.anibnd`
    pub file_name: &'a str,
    pub bytes: &'a [u8],
    /// The name of a file of its kind in another binder of the game. The new file goes in that folder if the binder has
    /// none of the kind.
    pub template: Option<&'a str>,
    /// Without a template, the folder beside that of the binder's first file: `tex`, `model` or `hkx`.
    pub folder: &'a str,
    /// Whether the game numbers this kind from [`KIND_BAND`] or a multiple of it, for a binder where no file shows that.
    pub is_banded: bool,
}

/// Adds a resource to the files of a binder, or replaces the content of every file with its name. Gives its full name in
/// the binder.
pub fn add_resource(files: &mut Vec<BinderFile>, new: &NewResource) -> String {
    if let Some(name) = replace(files, new) {
        return name;
    }
    let extension = text::extension(new.file_name);
    let is_same_kind = |file: &BinderFile| text::extension(name(file)) == extension;
    let full_name = full_name(files, new, is_same_kind);
    let mut file = BinderFile::new(FileFlags::FLAG1, 0, Some(full_name.clone()), new.bytes.to_vec());
    if let Some(like) = files.iter().find(|file| is_same_kind(file)).or(files.first()) {
        (file.flags, file.compression_type) = (like.flags, like.compression_type);
    }
    let at = place(files, new, &extension, &mut file.id);
    files.insert(at, file);
    full_name
}

fn replace(files: &mut [BinderFile], new: &NewResource) -> Option<String> {
    let mut found = None;
    for file in files.iter_mut().filter(|file| text::is_same(text::file_name(name(file)), new.file_name)) {
        file.bytes = new.bytes.to_vec();
        found.get_or_insert_with(|| name(file).to_owned());
    }
    found
}

/// The first of those with the highest id.
fn last_of<'a>(files: impl Iterator<Item = (usize, &'a BinderFile)>) -> Option<(usize, i32)> {
    files.map(|(index, file)| (index, file.id)).max_by_key(|(index, id)| (*id, Reverse(*index)))
}

fn full_name(files: &[BinderFile], new: &NewResource, is_same_kind: impl Fn(&BinderFile) -> bool) -> String {
    let beside = last_of(files.iter().enumerate().filter(|(_, file)| is_same_kind(file)));
    let beside = beside.map(|(index, _)| name(&files[index])).or(new.template.filter(|name| !name.is_empty()));
    if let Some(beside) = beside {
        return sibling_name(beside, new.file_name, "");
    }
    // ...\sfx\effect\f000620400.fxr leads to ...\sfx\tex\s12345_a.tpf
    let near = files.first().map(name).unwrap_or_default();
    let folder = near.rfind(['/', '\\']).map_or("", |slash| &near[..slash]);
    let parent = folder.rfind(['/', '\\']).map_or("", |slash| &folder[..=slash]);
    let separator = if near.contains('/') && !near.contains('\\') { '/' } else { '\\' };
    format!("{parent}{}{separator}{}", new.folder, new.file_name)
}

/// Finds the id of a new file and where it goes. Others may get higher ids to make room.
fn place(files: &mut [BinderFile], new: &NewResource, extension: &str, id: &mut i32) -> usize {
    let before_higher = |files: &[BinderFile], id| files.iter().position(|file| file.id > id).unwrap_or(files.len());
    let is_same_kind = |file: &BinderFile| text::extension(name(file)) == extension;
    if let Some(offset) = offset_id(files, new.file_name, extension) {
        *id = offset;
        return before_higher(files, offset);
    }

    if let Some((last, last_id)) = last_of(files.iter().enumerate().filter(|(_, file)| is_same_kind(file))) {
        *id = last_id.wrapping_add(1);
        // A binder that is numbered by position: what follows moves up
        if files.iter().any(|file| file.id == *id) {
            for file in files.iter_mut().filter(|file| file.id > last_id) {
                file.id = file.id.wrapping_add(1);
            }
        }
        return last + 1;
    }

    let is_banded = new.is_banded || files.iter().any(|file| file.id >= KIND_BAND && file.id % KIND_BAND == 0);
    let band = match extension {
        ".tpf" => Some(KIND_BAND),
        ".flver" | ".flv" => Some(2 * KIND_BAND),
        ".anibnd" => Some(3 * KIND_BAND),
        _ => None,
    };
    if let Some(band) = band.filter(|band| is_banded && files.iter().all(|file| file.id != *band)) {
        *id = band;
        return before_higher(files, band);
    }
    *id = files.iter().map(|file| file.id).max().map_or(0, |id| id.wrapping_add(1));
    files.len()
}

/// Dark Souls II: the ids are those of the resources plus a number for each kind and ending, such as `s008510.tpf` 10,
/// `s008500_n.tpf` 250 and `s008500.flv` 1250. None if the binder isn't like that, or if the id is taken or among files
/// of another kind.
fn offset_id(files: &[BinderFile], file_name: &str, extension: &str) -> Option<i32> {
    let key = resource_key(file_name)?;
    let same: Vec<_> = files.iter().filter(|file| text::extension(name(file)) == extension).collect();
    // Ids in a row are those of a binder that is numbered by position
    let (lowest, highest) = (same.iter().map(|file| file.id).min()?, same.iter().map(|file| file.id).max()?);
    if same.len() < 2 || i64::from(highest) - i64::from(lowest) + 1 == same.len() as i64 {
        return None;
    }
    let mut offsets: Vec<(String, i64)> = Vec::new();
    for file in &same {
        let Some(key) = resource_key(name(file)) else { continue };
        let offset = i64::from(file.id) - i64::from(key.id);
        match offsets.iter().find(|(suffix, _)| *suffix == key.suffix) {
            Some((_, known)) if *known != offset => return None,
            Some(_) => {}
            None => offsets.push((key.suffix, offset)),
        }
    }
    let (_, offset) = offsets.iter().find(|(suffix, _)| *suffix == key.suffix)?;
    let id = i32::try_from(i64::from(key.id) + offset).ok().filter(|id| *id >= 0)?;
    if files.iter().any(|file| file.id == id) {
        return None;
    }
    let is_same_kind = |file: &BinderFile| text::extension(name(file)) == extension;
    let before = files.iter().rev().filter(|file| file.id < id).max_by_key(|file| file.id);
    let after = files.iter().filter(|file| file.id > id).min_by_key(|file| file.id);
    (before.is_some_and(is_same_kind) || after.is_some_and(is_same_kind)).then_some(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_of_resources() {
        let key = |name| resource_key(name).map(|key| (key.id, key.suffix));
        assert_eq!(key("N:\\sfx\\S008500_N.tpf.dcx"), Some((8500, "_n".to_owned())));
        assert_eq!(key("s0003.flver"), Some((3, String::new())));
        assert_eq!(key("s12x"), Some((12, "x".to_owned())));
        for wrong in ["", "s", "s.tpf", "f0003.flver", "s_a.tpf", "s99999999999.tpf", ".s1"] {
            assert_eq!(key(wrong), None, "{wrong}");
        }
    }
}
