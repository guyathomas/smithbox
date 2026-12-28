//! What a patch does to a param (`ParamDeltaImporter.cs`). It only computes, on the state of the param that it is given, so
//! it can run outside of any lock.

use std::borrow::Cow;
use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};

use sb_contract::{AppError, DocId, Result};
use sb_params::{Column, DetachedRow, Param};
use sb_settings::{Localization, Settings};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::convert::{given_groups, whole_groups, GroupRow, WholeGroup};
use super::export::{position_map, positions};
use super::patch::{DeltaState, FieldDelta, ParamDelta, RowDelta};
use crate::bank::ParamDoc;
use crate::edit_core::row_groups;

/// How many rows the file of a param can have.
const MOST_ROWS: usize = u16::MAX as usize;

/// Which changes of a patch are made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImportOptions {
    pub add_rows: bool,
    pub modify_rows: bool,
    pub delete_rows: bool,
    /// An added row whose ID is there already is left out.
    pub restrict_add: bool,
    /// A row that differs from the game's already keeps its values.
    pub restrict_modify: bool,
    /// An added row takes the place of the one that has its ID and index.
    pub allow_overwrite: bool,
    pub mode: ImportMode,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum ImportMode {
    /// Modified rows and groups are added too.
    Overwrite,
    #[default]
    Conditional,
}

impl ImportOptions {
    /// For the result of a merge, which holds the rows as they shall be: everything is applied.
    pub const MERGE: Self = Self {
        add_rows: true,
        modify_rows: true,
        delete_rows: true,
        restrict_add: false,
        restrict_modify: false,
        allow_overwrite: true,
        mode: ImportMode::Conditional,
    };

    pub fn from_settings(settings: &Settings, mode: ImportMode) -> Self {
        let settings = &settings.param_editor;
        Self {
            add_rows: settings.ParamEditor_DeltaPatcher_Import_Added_Rows,
            modify_rows: settings.ParamEditor_DeltaPatcher_Import_Modified_Rows,
            delete_rows: settings.ParamEditor_DeltaPatcher_Import_Deleted_Rows,
            restrict_add: settings.ParamEditor_DeltaPatcher_Import_Restrict_Row_Add,
            restrict_modify: settings.ParamEditor_DeltaPatcher_Import_Restrict_Row_Modify,
            allow_overwrite: settings.ParamEditor_DeltaPatcher_Import_Allow_Row_Overwrite,
            mode,
        }
    }
}

/// The param that gets the changes, and what is known of it.
#[derive(Debug, Clone, Copy)]
pub struct ImportTarget<'a> {
    pub doc: &'a ParamDoc,
    pub vanilla: Option<&'a Param>,
    pub is_table: bool,
    /// The rows that differ from the game's, for [`ImportOptions::restrict_modify`].
    pub modified: &'a HashSet<u32>,
}

/// What changes in a param. The rows that stay keep their order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParamChange {
    pub doc: DocId,
    /// The new bytes and names. A row that another takes the place of is one of these, so that views go on showing it.
    pub changed: Vec<(u32, Vec<u8>, Option<String>)>,
    pub removed: Vec<u32>,
    /// With the index each has afterwards.
    pub added: Vec<(usize, DetachedRow)>,
}

impl ParamChange {
    pub fn is_empty(&self) -> bool {
        self.changed.is_empty() && self.removed.is_empty() && self.added.is_empty()
    }
}

/// Every row that a change is for is found before anything changes, so that no change moves the next one to another row.
/// A param without rows stays as it is, as in C#: the size of its rows isn't known.
pub fn import_param(
    target: &ImportTarget,
    delta: &ParamDelta,
    options: ImportOptions,
    words: &Localization,
) -> Result<ParamChange> {
    apply(target, delta, options, words, false)
}

/// Merge rows are deltas against the game. A modification can explicitly win over the
/// project's deletion, unlike a conditional patch that edits only existing rows.
pub(crate) fn import_merged(target: &ImportTarget, delta: &ParamDelta, words: &Localization) -> Result<ParamChange> {
    apply(target, delta, ImportOptions::MERGE, words, true)
}

fn apply(
    target: &ImportTarget,
    delta: &ParamDelta,
    options: ImportOptions,
    words: &Localization,
    merge: bool,
) -> Result<ParamChange> {
    let doc = target.doc;
    let check = |count: usize| match count > MOST_ROWS.max(doc.rows().len()) {
        true => Err(AppError::refused(words.format("PARAM_Edit_Too_Many_Rows", &[&doc.name, &count, &MOST_ROWS]))),
        false => Ok(()),
    };
    let mut work = Work::new(target, options);
    if !doc.rows().is_empty() || merge {
        if doc.rows().is_empty()
            && doc.param().row_size().unwrap_or_default() == 0
            && (delta.rows.iter().any(|r| r.state != DeltaState::Deleted) || delta.groups.iter().any(|g| !g.deletes()))
        {
            return Err(AppError::invalid(format!("Missing row layout for {}", doc.name)));
        }
        let (groups, rows) = match target.is_table {
            true => (whole_groups(delta, doc.param())?, &[][..]),
            false => (given_groups(delta), &*delta.rows),
        };
        // Before they are made, because each can be a hundred times as large as in the file
        let in_groups: usize = groups.iter().map(|group| group.rows.len()).sum();
        check(in_groups + rows.iter().filter(|row| row.state != DeltaState::Deleted).count())?;
        work.import_groups(&groups)?;
        work.import_rows(rows, merge)?;
    }
    check(work.order.len())?;
    Ok(work.finish())
}

struct WorkRow<'a> {
    /// `None` for a new one.
    uid: Option<u32>,
    id: i32,
    name: Option<Cow<'a, str>>,
    /// Borrowed while nothing has changed it.
    data: Cow<'a, [u8]>,
}

/// The rows while a patch is applied.
struct Work<'a> {
    target: &'a ImportTarget<'a>,
    options: ImportOptions,
    fields: FieldWriter<'a>,
    rows: Vec<WorkRow<'a>>,
    /// Indices in `rows`.
    order: Vec<usize>,
    /// Stays true, as every row goes to its ID or by the order.
    is_sorted: bool,
}

impl<'a> Work<'a> {
    fn new(target: &'a ImportTarget<'a>, options: ImportOptions) -> Self {
        let param = target.doc.param();
        let rows = target.doc.rows().iter().zip(param.rows()).enumerate().map(|(index, (uid, row))| WorkRow {
            uid: Some(*uid),
            id: row.id,
            name: row.name.as_deref().map(Cow::Borrowed),
            data: Cow::Borrowed(param.row_data(index).unwrap_or_default()),
        });
        Self {
            target,
            options,
            fields: FieldWriter::new(param),
            rows: rows.collect(),
            order: (0..param.rows().len()).collect(),
            is_sorted: param.rows().is_sorted_by_key(|row| row.id),
        }
    }

    fn id_at(&self, place: usize) -> i32 {
        self.rows[self.order[place]].id
    }

    /// Where the rows with an ID are.
    fn places(&self, id: i32) -> impl DoubleEndedIterator<Item = usize> + '_ {
        let all = match self.is_sorted {
            true => self.order.partition_point(|row| self.rows[*row].id < id)..self.sorted_place(id),
            false => 0..self.order.len(),
        };
        all.filter(move |place| self.id_at(*place) == id)
    }

    /// Before the first row with a greater ID.
    fn sorted_place(&self, id: i32) -> usize {
        if self.is_sorted {
            return self.order.partition_point(|row| self.rows[*row].id <= id);
        }
        (0..self.order.len()).find(|place| self.id_at(*place) > id).unwrap_or(self.order.len())
    }

    fn import_groups(&mut self, groups: &[WholeGroup]) -> Result<()> {
        let options = self.options;
        let vanilla = self.target.vanilla.filter(|_| !groups.is_empty()).map(row_groups).unwrap_or_default();
        for group in groups {
            let places: Vec<_> = self.places(group.id).collect();
            let theirs = vanilla.get(&group.id).map_or(&[][..], |rows| rows);
            if group.state == DeltaState::Deleted {
                if options.delete_rows {
                    self.replace_group(group.id, &places, Vec::new());
                }
                continue;
            }
            let is_there = !places.is_empty();
            let is_applied = if options.mode == ImportMode::Overwrite || group.state == DeltaState::Added {
                options.add_rows && !(is_there && options.restrict_add && !options.allow_overwrite)
            } else {
                let is_changed = || is_there && !self.is_vanilla_group(&places, theirs);
                options.modify_rows && !(options.restrict_modify && is_changed())
            };
            if is_applied {
                let rows = self.group_rows(group, &places, theirs)?;
                self.replace_group(group.id, &places, rows);
            }
        }
        Ok(())
    }

    /// Whether the rows at these places are the game's with these indices.
    fn is_vanilla_group(&self, places: &[usize], theirs: &[usize]) -> bool {
        let Some(vanilla) = self.target.vanilla else { return false };
        let is_same = |(place, row): (&usize, &usize)| {
            vanilla.row_data(*row).is_ok_and(|data| data == &*self.rows[self.order[*place]].data)
        };
        places.len() == theirs.len() && places.iter().zip(theirs).all(is_same)
    }

    /// The rows a group shall have (`CreateGroupRows`). Each begins as a copy of the old row at its place, or else of the
    /// first one, for the fields that the patch doesn't have. The game's are the old ones when the param has no such group.
    fn group_rows(&self, group: &WholeGroup, places: &[usize], theirs: &[usize]) -> Result<Vec<WorkRow<'a>>> {
        let param = self.target.doc.param();
        let vanilla = self.target.vanilla.unwrap_or(param);
        let old: Vec<(&[u8], Option<&str>)> = match places {
            [] => theirs
                .iter()
                .map(|row| Ok((vanilla.row_data(*row)?, vanilla.rows()[*row].name.as_deref())))
                .collect::<Result<_>>()?,
            _ => places
                .iter()
                .map(|place| &self.rows[self.order[*place]])
                .map(|row| (&*row.data, row.name.as_deref()))
                .collect(),
        };
        let any = if vanilla.rows().is_empty() { param } else { vanilla };
        let size = param.row_size().unwrap_or(0) as usize;
        let blank;
        let first = if let Some((data, _)) = old.first() {
            *data
        } else if any.rows().is_empty() {
            blank = vec![0; size];
            &blank
        } else {
            any.row_data(0)?
        };
        let row = |(at, row): (usize, &GroupRow)| {
            let delta = row.delta();
            let (data, name) = old.get(at).copied().unwrap_or((first, None));
            let mut data = data.to_vec();
            data.resize(size, 0);
            self.fields.write(&mut data, &delta.fields)?;
            let name = delta.name.as_deref().filter(|_| delta.has_name()).or(name).unwrap_or_default().to_owned();
            Ok(WorkRow { uid: None, id: group.id, name: Some(name.into()), data: data.into() })
        };
        group.rows.iter().enumerate().map(row).collect()
    }

    /// Puts rows where the first one with their ID was, or else by the order (`ReplaceGroup`). A new row at the place of an
    /// old one is still that row for the program, unless others were between it and the first.
    fn replace_group(&mut self, id: i32, places: &[usize], mut rows: Vec<WorkRow<'a>>) {
        let start = places.first().copied().unwrap_or_else(|| self.sorted_place(id));
        let together = (start..).zip(places).take_while(|(at, place)| at == *place).count();
        for (row, old) in rows.iter_mut().zip(&self.order[start..start + together]) {
            row.uid = self.rows[*old].uid;
        }
        for place in places[together..].iter().rev() {
            self.order.remove(*place);
        }
        let new = self.rows.len()..self.rows.len() + rows.len();
        self.rows.extend(rows);
        self.order.splice(start..start + together, new);
    }

    fn import_rows(&mut self, deltas: &[RowDelta], merge: bool) -> Result<()> {
        if deltas.is_empty() {
            return Ok(());
        }
        let options = self.options;
        let places = positions(self.order.iter().map(|row| self.rows[*row].id));
        let find = |delta: &RowDelta| places.get(&(delta.id, delta.index)).map(|place| self.order[*place]);
        let targets: Vec<_> = deltas.iter().map(find).collect();
        let mut template = self.order.first().copied();
        let mut original = None;
        let mut deleted = HashSet::new();
        for (delta, target) in deltas.iter().zip(targets) {
            let state = match (options.mode, delta.state) {
                (_, DeltaState::Deleted) => DeltaState::Deleted,
                (ImportMode::Overwrite, _) => DeltaState::Added,
                (ImportMode::Conditional, state) => state,
            };
            match (state, target) {
                (DeltaState::Added, _) if options.add_rows => {
                    self.add_row(delta, target, &mut template)?;
                    // The new row at its place isn't the one that the patch deleted before
                    if let Some(row) = target.filter(|_| options.allow_overwrite) {
                        deleted.remove(&row);
                    }
                }
                (DeltaState::Modified, Some(row)) if options.modify_rows => {
                    let row = &mut self.rows[row];
                    let is_modified = row.uid.is_some_and(|uid| self.target.modified.contains(&uid));
                    if !(options.restrict_modify && is_modified) {
                        self.fields.write(row.data.to_mut(), &delta.fields)?;
                    }
                }
                (DeltaState::Modified, None) if merge => {
                    let param = self.target.doc.param();
                    let Some(base) = self
                        .target
                        .vanilla
                        .filter(|base| base.row_size() == param.row_size() && base.big_endian == param.big_endian)
                    else {
                        return Err(AppError::invalid(format!("No compatible base for {}", self.target.doc.name)));
                    };
                    let positions = original.get_or_insert_with(|| position_map(base));
                    let at = positions.get(&(delta.id, delta.index)).ok_or_else(|| {
                        AppError::invalid(format!(
                            "Missing vanilla row {}[{}] in {}",
                            delta.id, delta.index, self.target.doc.name
                        ))
                    })?;
                    let mut row = base.copy_row(*at)?;
                    self.fields.write(&mut row.data, &delta.fields)?;
                    self.insert_row(
                        delta,
                        WorkRow { uid: None, id: row.id, name: row.name.map(Cow::Owned), data: row.data.into() },
                    );
                }
                (DeltaState::Deleted, Some(row)) if options.delete_rows => {
                    deleted.insert(row);
                }
                _ => {}
            }
        }
        self.order.retain(|row| !deleted.contains(row));
        Ok(())
    }

    /// `template` is the first row of the param as it was, for the fields that the patch doesn't have.
    fn add_row(&mut self, delta: &RowDelta, target: Option<usize>, template: &mut Option<usize>) -> Result<()> {
        let mut data = match target.or(*template) {
            Some(row) => self.rows[row].data.to_vec(),
            None => vec![0; self.target.doc.param().row_size().unwrap_or(0) as usize],
        };
        self.fields.write(&mut data, &delta.fields)?;
        let new = WorkRow { uid: None, id: delta.id, name: delta.name.clone().map(Cow::Owned), data: data.into() };
        if let Some(target) = target.filter(|_| self.options.allow_overwrite) {
            let uid = self.rows[target].uid;
            let old = std::mem::replace(&mut self.rows[target], WorkRow { uid, ..new });
            if *template == Some(target) {
                *template = Some(self.rows.len());
                self.rows.push(old);
            }
            return Ok(());
        }
        self.insert_row(delta, new);
        Ok(())
    }

    fn insert_row(&mut self, delta: &RowDelta, new: WorkRow<'a>) {
        let last = self.places(delta.id).next_back();
        if last.is_none() || !self.options.restrict_add {
            self.order.insert(self.place_for(delta, last), self.rows.len());
            self.rows.push(new);
        }
    }

    /// Before the row that has this index now, or behind the last one with the ID, or by the order of a new ID
    /// (`InsertRowAtPosition`).
    fn place_for(&self, delta: &RowDelta, last: Option<usize>) -> usize {
        let Some(last) = last else { return self.sorted_place(delta.id) };
        let first = i64::from(delta.id == 0 && self.rows[self.order[0]].id == 0);
        let index = usize::try_from(i64::from(delta.index) - first).ok();
        index.and_then(|index| self.places(delta.id).nth(index)).unwrap_or(last + 1)
    }

    fn finish(self) -> ParamChange {
        let doc = self.target.doc;
        let mut change = ParamChange { doc: doc.id, changed: Vec::new(), removed: Vec::new(), added: Vec::new() };
        let mut kept = HashSet::with_capacity(self.order.len());
        let mut rows: Vec<_> = self.rows.into_iter().map(Some).collect();
        for (index, row) in self.order.into_iter().enumerate() {
            let Some(row) = rows[row].take() else { continue };
            let name = row.name.map(Cow::into_owned);
            match (row.uid, row.data) {
                (None, data) => {
                    let data = data.into_owned();
                    change.added.push((index, DetachedRow { id: row.id, name, data }));
                }
                (Some(uid), data) => {
                    kept.insert(uid);
                    if let Cow::Owned(data) = data {
                        if !is_same(doc, uid, &data, name.as_deref()) {
                            change.changed.push((uid, data, name));
                        }
                    }
                }
            }
        }
        change.removed.extend(doc.rows().iter().filter(|uid| !kept.contains(uid)));
        change
    }
}

/// A name that isn't there is written as an empty one, and patches have only those.
fn is_same(doc: &ParamDoc, uid: u32, data: &[u8], name: Option<&str>) -> bool {
    let Some(index) = doc.index(uid) else { return false };
    let param = doc.param();
    let old_name = param.rows()[index].name.as_deref();
    old_name.unwrap_or_default() == name.unwrap_or_default() && param.row_data(index).is_ok_and(|old| old == data)
}

/// Writes the texts of a patch into rows of a param (`ApplyFields`).
struct FieldWriter<'a> {
    /// By internal name. Of fields with the same one the first counts, also when the game's version doesn't have it.
    columns: HashMap<&'a str, Option<&'a Column>>,
    big_endian: bool,
}

impl<'a> FieldWriter<'a> {
    fn new(param: &'a Param) -> Self {
        let by_field: HashMap<_, _> = param.columns().iter().map(|column| (column.field_index(), column)).collect();
        let mut columns = HashMap::new();
        let fields = param.applied_paramdef().map_or(&[][..], |def| &def.fields);
        for (index, field) in fields.iter().enumerate() {
            if let Entry::Vacant(place) = columns.entry(field.internal_name.as_str()) {
                place.insert(by_field.get(&index).copied());
            }
        }
        Self { columns, big_endian: param.big_endian }
    }

    /// Leaves out what isn't a value of the field's type, and fields that the param doesn't have.
    fn write(&self, data: &mut [u8], fields: &[FieldDelta]) -> Result<()> {
        for field in fields {
            let Some(Some(column)) = self.columns.get(&*field.field) else { continue };
            if let Ok(value) = column.parse_value(&field.value) {
                column.write(data, self.big_endian, &value)?;
            }
        }
        Ok(())
    }
}
