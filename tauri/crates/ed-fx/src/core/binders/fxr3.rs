//! The binders of the games since Dark Souls III: the effects have the ids 0, 1, 2 in the order of the files, and the
//! resource lists 400000, 400001 and so on.

use super::{name, sibling_name, text};
use sb_containers::binder::FileFlags;
use sb_containers::BinderFile;

fn is_effect(file: &BinderFile) -> bool {
    text::ends_with(name(file), ".fxr")
}

fn is_list(file: &BinderFile) -> bool {
    text::ends_with(name(file), ".ffxreslist")
}

/// Where the resource list of an effect is among the files.
pub fn resource_list(files: &[BinderFile], stem: &str) -> Option<usize> {
    files.iter().position(|file| is_list(file) && text::is_same(text::file_stem(name(file)), stem))
}

/// What the resource list of a new effect has, in a binder that has lists.
#[derive(Debug, Clone, Copy, Default)]
pub struct NewList<'a> {
    pub content: Option<&'a [u8]>,
    /// Without content, a copy of the list of the effect with this stem. The list is empty if there is none.
    pub copy_of: Option<&'a str>,
}

/// Adds an effect after the others, and its resource list after the other lists if the binder has any.
pub fn add_effect(files: &mut Vec<BinderFile>, file_name: &str, stem: &str, bytes: Vec<u8>, list: NewList) {
    insert_effect(files, file_name, bytes);
    add_list(files, stem, list);
}

fn insert_effect(files: &mut Vec<BinderFile>, file_name: &str, bytes: Vec<u8>) -> usize {
    let flags = files.iter().find(|file| is_effect(file)).map_or(FileFlags::FLAG1, |file| file.flags);
    let after = files.iter().rposition(is_effect).map_or(files.len(), |last| last + 1);
    let file = BinderFile::new(flags, next_id(files, is_effect), Some(file_name.to_owned()), bytes);
    files.insert(after, file);
    after
}

/// Restore the removed member even in a now listless binder. If other lists remain, their IDs may have closed up.
pub fn restore_effect(
    files: &mut Vec<BinderFile>,
    file_name: &str,
    stem: &str,
    bytes: Vec<u8>,
    kept: &BinderFile,
) -> bool {
    let effect = insert_effect(files, file_name, bytes);
    if resource_list(files, stem).is_some() {
        return true; // Another occurrence of this effect already restored its list.
    }
    let mut list = kept.clone();
    let mut after = effect;
    if let Some(last) = files.iter().rposition(is_list) {
        list.id = next_id(files, is_list);
        after = last;
    }
    if list.id >= 0 && files.iter().any(|file| file.id == list.id) {
        return false;
    }
    files.insert(after + 1, list);
    true
}

fn add_list(files: &mut Vec<BinderFile>, stem: &str, list: NewList) {
    let Some(first) = files.iter().find(|file| is_list(file)) else { return };
    let (flags, list_name) = (first.flags, sibling_name(name(first), stem, ".ffxreslist"));
    if files.iter().any(|file| text::is_same(name(file), &list_name)) {
        return;
    }
    let copy = || list.copy_of.and_then(|stem| resource_list(files, stem)).map(|index| files[index].bytes.clone());
    let content = list.content.map(<[u8]>::to_vec).or_else(copy).unwrap_or_default();
    let new = BinderFile::new(flags, next_id(files, is_list), Some(list_name), content);
    let last = files.iter().rposition(is_list).unwrap_or(files.len() - 1);
    files.insert(last + 1, new);
}

/// One more than the highest of a kind, 0 without any.
fn next_id(files: &[BinderFile], is_kind: impl Fn(&BinderFile) -> bool) -> i32 {
    files.iter().filter(|file| is_kind(file)).map(|file| file.id).max().map_or(0, |id| id.wrapping_add(1))
}

/// Removes an effect and its resource list. What follows takes the next lower ids, unless they weren't in a row. Tells
/// whether the effect was there.
pub fn remove_effect(files: &mut Vec<BinderFile>, file_name: &str, stem: &str) -> bool {
    take_effect(files, file_name, stem).0
}

/// The removed list belongs to this effect in this binder only.
pub fn take_effect(files: &mut Vec<BinderFile>, file_name: &str, stem: &str) -> (bool, Option<BinderFile>) {
    let Some(effect) = files.iter().position(|file| text::is_same(name(file), file_name)) else { return (false, None) };
    remove_and_close_gap(files, effect, is_effect);
    let list = resource_list(files, stem).map(|index| remove_and_close_gap(files, index, is_list));
    (true, list)
}

fn remove_and_close_gap(
    files: &mut Vec<BinderFile>,
    index: usize,
    is_kind: impl Fn(&BinderFile) -> bool,
) -> BinderFile {
    let is_in_a_row = super::is_in_a_row(files.iter().filter(|file| is_kind(file)));
    let removed = files.remove(index);
    if is_in_a_row {
        for file in files.iter_mut().filter(|file| is_kind(file) && file.id > removed.id) {
            file.id -= 1;
        }
    }
    removed
}
