//! The binders of the older games, which number their files in three ways.

use super::{name, text, EffectTable};
use sb_containers::binder::FileFlags;
use sb_containers::BinderFile;
use std::cmp::Ordering;
use std::collections::BTreeMap;

/// What to change in a binder: first removals, then additions and replacements, then the tables.
#[derive(Debug, Clone, Default)]
pub struct BinderEdit<'a> {
    /// By the names in the binder.
    pub remove: Vec<&'a str>,
    /// Files that are there already are replaced.
    pub add: Vec<NewEffect<'a>>,
    /// Name and content. Every file with exactly that name is replaced: Dark Souls II has some twice.
    pub replace: Vec<(&'a str, &'a [u8])>,
    pub remove_records: Vec<i32>,
    pub add_records: Vec<RecordAdd<'a>>,
}

#[derive(Debug, Clone, Copy)]
pub struct NewEffect<'a> {
    pub name: &'a str,
    pub bytes: &'a [u8],
    pub id: i32,
}

/// The records of an effect by the names of the tables, in upper case.
pub type TableRecords = BTreeMap<String, Vec<u8>>;

/// An effect that gets a record in each table, at least where it has none.
#[derive(Debug, Clone, Copy)]
pub struct RecordAdd<'a> {
    pub id: i32,
    /// Those it had before it was removed.
    pub kept: Option<&'a TableRecords>,
    /// Whether a kept one goes in place of the one that the table has: that is of another effect that had the id.
    pub is_replacing: bool,
    /// Without one of those, a copy of what this effect had before the edit. Else it gets the commonest one.
    pub copy_of: Option<i32>,
}

/// What came of a [`BinderEdit`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EditReport {
    /// Names to replace that the binder doesn't have.
    pub missing: Vec<String>,
    /// By the id of the effect. Also those that were replaced.
    pub removed_records: BTreeMap<i32, TableRecords>,
    pub records_added: usize,
    pub records_removed: usize,
    /// Tables that are damaged or of another kind. They stay as they were.
    pub unread_tables: Vec<String>,
}

/// Changes the files of a binder.
pub fn apply(files: &mut Vec<BinderFile>, edit: &BinderEdit) -> EditReport {
    apply_with_records(files, edit, &mut BTreeMap::new())
}

/// For IDs created in the editor, keep the rows this binder actually received. An entry with
/// no rows yet means every matching row already in a table belongs to someone else.
pub(crate) fn apply_with_records(
    files: &mut Vec<BinderFile>,
    edit: &BinderEdit,
    added: &mut BTreeMap<i32, TableRecords>,
) -> EditReport {
    let mut report = EditReport::default();
    // Judged once, from the binder as it was
    let scheme = IdScheme::of(files);
    for name in &edit.remove {
        scheme.remove(files, name);
    }
    for new in &edit.add {
        let mut is_there = false;
        for file in files.iter_mut().filter(|file| text::is_same(name(file), new.name)) {
            file.bytes = new.bytes.to_vec();
            is_there = true;
        }
        if !is_there {
            scheme.add(files, new);
        }
    }
    for (replaced, bytes) in &edit.replace {
        let mut is_there = false;
        for file in files.iter_mut().filter(|file| name(file) == *replaced) {
            file.bytes = bytes.to_vec();
            is_there = true;
        }
        if !is_there {
            report.missing.push((*replaced).to_owned());
        }
    }
    if !edit.add_records.is_empty() || !edit.remove_records.is_empty() {
        edit_tables(files, edit, &mut report, added);
    }
    report
}

fn edit_tables(
    files: &mut [BinderFile],
    edit: &BinderEdit,
    report: &mut EditReport,
    added: &mut BTreeMap<i32, TableRecords>,
) {
    // A same-named second table in this binder makes the row's origin ambiguous.
    let mut names = BTreeMap::new();
    if !added.is_empty() {
        for file in files.iter().filter(|file| EffectTable::is_table(name(file))) {
            *names.entry(text::fold(name(file))).or_insert(0usize) += 1;
        }
    }
    for file in files.iter_mut().filter(|file| EffectTable::is_table(name(file))) {
        let table_name = text::fold(name(file));
        let unique = names.get(&table_name).is_none_or(|count| *count == 1);
        let Some(mut table) = EffectTable::read(&file.bytes).filter(|_| unique) else {
            report.unread_tables.push(name(file).to_owned());
            continue;
        };
        // An effect that gets another id has its record copied from one that is removed here
        let before = table.clone();
        for id in &edit.remove_records {
            if let Some(record) = remove_record(&mut table, &table_name, *id, added) {
                report.removed_records.entry(*id).or_default().insert(table_name.clone(), record);
                report.records_removed += 1;
            }
        }
        for add in &edit.add_records {
            let kept = add.kept.and_then(|kept| kept.get(&table_name));
            let is_replacing = add.is_replacing && kept.is_some_and(|kept| kept.len() == table.record_size());
            if let Some(other) = is_replacing.then(|| remove_record(&mut table, &table_name, add.id, added)).flatten() {
                report.removed_records.entry(add.id).or_default().insert(table_name.clone(), other);
            }
            let copy = || before.records().get(&add.copy_of?);
            let record = kept.or_else(copy).cloned().unwrap_or_else(|| before.commonest());
            // A kept one of another size, from another table with the name, is of no use
            let is_added = table.add(add.id, &record) || table.add(add.id, &table.commonest());
            if let Some(rows) = added.get_mut(&add.id).filter(|_| is_added) {
                rows.insert(table_name.clone(), table.records()[&add.id].clone());
            }
            report.records_added += usize::from(is_added);
        }
        file.bytes = table.to_bytes();
    }
}

/// Deleting an indexed effect retains the usual DS2 behavior. For an ID the editor added,
/// leave both pre-existing rows and any later external replacements intact.
fn remove_record(
    table: &mut EffectTable,
    name: &str,
    id: i32,
    added: &mut BTreeMap<i32, TableRecords>,
) -> Option<Vec<u8>> {
    if let Some(rows) = added.get_mut(&id) {
        let saved = rows.remove(name)?;
        if table.records().get(&id) != Some(&saved) {
            return None;
        }
    }
    table.remove(id)
}

/// How a binder numbers its files. It is judged from the files, not from the game.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IdScheme {
    /// The id of an effect's file is that of the effect, and the files are in that order. Demon's Souls, but for its main
    /// binder.
    EffectId,
    /// All files have the ids 0, 1, 2 in their order, first the effects by their names and then the others. The main binder
    /// of Demon's Souls.
    Position,
    /// Each kind has a range of its own: the effects from 0, the textures from 100000. All other games.
    PerKind,
}

/// `.ffx`, or `.fxr` in Bloodborne.
fn is_effect(file: &BinderFile) -> bool {
    text::ends_with(name(file), ".ffx") || text::ends_with(name(file), ".fxr")
}

/// The number in the name of an effect: `f0000030.ffx` as 30.
fn name_id(name: &str) -> Option<i64> {
    text::parse_int(text::file_stem(name).strip_prefix(['f', 'F'])?)
}

fn compare_ordinal(a: &str, b: &str) -> Ordering {
    a.encode_utf16().cmp(b.encode_utf16())
}

impl IdScheme {
    pub fn of(files: &[BinderFile]) -> Self {
        let mut effects = files.iter().filter(|file| is_effect(file)).peekable();
        if effects.peek().is_none() {
            return Self::PerKind;
        }
        if effects.all(|file| name_id(name(file)) == Some(file.id.into())) {
            return Self::EffectId;
        }
        // Only if there is something besides effects can it be told from ranges
        let is_by_position = files.iter().zip(0..).all(|(file, index)| file.id == files[0].id.wrapping_add(index));
        match is_by_position && !files.iter().all(is_effect) {
            true => Self::Position,
            false => Self::PerKind,
        }
    }

    /// Adds an effect where the game would have it, and gives its place.
    pub fn add(self, files: &mut Vec<BinderFile>, new: &NewEffect) -> usize {
        let last_effect = files.iter().rposition(is_effect);
        let like = last_effect.map(|index| &files[index]).or(files.first());
        let mut file = BinderFile::new(FileFlags::FLAG1, 0, Some(new.name.to_owned()), new.bytes.to_vec());
        if let Some(like) = like {
            (file.flags, file.compression_type) = (like.flags, like.compression_type);
        }
        // When this edit removed all effects, the new one goes where they were: at the start
        let end = last_effect.map_or(0, |last| last + 1);
        let place = |is_after: &dyn Fn(&BinderFile) -> bool| {
            files.iter().position(|file| is_effect(file) && is_after(file)).unwrap_or(end)
        };
        match self {
            Self::EffectId => {
                file.id = new.id;
                let at = place(&|file| file.id > new.id);
                files.insert(at, file);
                at
            }
            Self::Position => {
                let effects = files.iter().filter(|file| is_effect(file)).map(name);
                let is_sorted = effects.is_sorted_by(|a, b| compare_ordinal(a, b).is_lt());
                let at = match is_sorted {
                    true => place(&|file| compare_ordinal(name(file), new.name).is_gt()),
                    false => end,
                };
                let first = files.first().map_or(0, |file| file.id);
                files.insert(at, file);
                number(files, first);
                at
            }
            Self::PerKind => {
                file.id = free_id(files);
                files.insert(end, file);
                end
            }
        }
    }

    /// Removes every file with this name, and the gap in the ids if the game would have none. Tells whether there was one.
    pub fn remove(self, files: &mut Vec<BinderFile>, removed: &str) -> bool {
        let first = files.first().map_or(0, |file| file.id);
        let is_in_a_row = super::is_in_a_row(files.iter().filter(|file| is_effect(file)));
        let mut removed_effects = Vec::new();
        let count = files.len();
        files.retain(|file| {
            let is_removed = text::is_same(name(file), removed);
            if is_removed && is_effect(file) {
                removed_effects.push(file.id);
            }
            !is_removed
        });
        if files.len() == count {
            return false;
        }
        match self {
            Self::Position => number(files, first),
            Self::PerKind if is_in_a_row => {
                for file in files.iter_mut().filter(|file| is_effect(file)) {
                    file.id -= removed_effects.iter().filter(|id| **id < file.id).count() as i32;
                }
            }
            Self::PerKind | Self::EffectId => {}
        }
        true
    }
}

/// Numbers all files in their order.
fn number(files: &mut [BinderFile], first: i32) {
    for (file, index) in files.iter_mut().zip(0..) {
        file.id = first.wrapping_add(index);
    }
}

/// The next one after those of the effects. If a file of another kind has it, the next one after all files.
fn free_id(files: &[BinderFile]) -> i32 {
    let after = |ids: Option<i32>| ids.map_or(0, |id| id.wrapping_add(1));
    let id = after(files.iter().filter(|file| is_effect(file)).map(|file| file.id).max());
    match files.iter().any(|file| file.id == id) {
        true => after(files.iter().map(|file| file.id).max()),
        false => id,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn binder(files: &[(i32, &str)]) -> Vec<BinderFile> {
        files
            .iter()
            .map(|(id, name)| BinderFile { id: *id, name: Some((*name).into()), ..Default::default() })
            .collect()
    }

    fn ids(files: &[BinderFile]) -> Vec<(i32, &str)> {
        files.iter().map(|file| (file.id, name(file))).collect()
    }

    #[test]
    fn a_second_copy_of_a_ds2_table_makes_the_edited_row_ambiguous() {
        let mut files = binder(&[(50_000, "sfxDebugParameter.sfxparam"), (50_001, "SfxDebugParameter.SFXPARAM")]);
        let row = vec![7, 0, 0, 0, 42, 0, 0, 0];
        let mut table = b"sfxd\x01\0\0\0\x01\0\0\0\x20\0\0\0".to_vec();
        table.resize(32, 0);
        table.extend_from_slice(&row);
        for file in &mut files {
            file.bytes.clone_from(&table);
        }
        let mut added = BTreeMap::from([(7, TableRecords::from([(text::fold(name(&files[0])), row)]))]);
        let edit = BinderEdit { remove_records: vec![7], ..Default::default() };
        let report = apply_with_records(&mut files, &edit, &mut added);
        assert_eq!(report.unread_tables.len(), 2);
        assert!(files.iter().all(|file| file.bytes == table));
    }

    /// C# fails here.
    #[test]
    fn an_effect_is_added_after_all_others_were_removed() {
        for (files, expected) in [
            (binder(&[(5, "f5.ffx")]), vec![(7, "f7.ffx")]),
            (binder(&[(0, "f5.ffx"), (1, "a.tpf")]), vec![(0, "f7.ffx"), (1, "a.tpf")]),
        ] {
            let mut files = files;
            let new = NewEffect { name: "f7.ffx", bytes: &[], id: 7 };
            apply(&mut files, &BinderEdit { remove: vec!["f5.ffx"], add: vec![new], ..Default::default() });
            assert_eq!(ids(&files), expected);
        }
    }

    #[test]
    fn a_binder_without_names_or_files_is_fine() {
        let mut files = vec![BinderFile::default(), BinderFile::default()];
        assert_eq!(IdScheme::of(&files), IdScheme::PerKind);
        assert!(!IdScheme::PerKind.remove(&mut files, "f1.ffx"));
        for scheme in [IdScheme::EffectId, IdScheme::Position, IdScheme::PerKind] {
            assert!(!scheme.remove(&mut Vec::new(), "f1.ffx"));
            assert_eq!(scheme.add(&mut Vec::new(), &NewEffect { name: "f1.ffx", bytes: &[], id: 1 }), 0);
        }
    }
}
