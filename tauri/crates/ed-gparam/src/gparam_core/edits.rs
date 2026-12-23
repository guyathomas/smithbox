//! What makes a [`GparamEdit`]. Each of these looks at the files as they are and gives `None` when there is nothing to do.
//!
//! IDs of objects that were removed in the meantime are passed over, as in C#. When what is to get something new is gone, that
//! is an error.

use std::collections::{HashMap, HashSet};

use indexmap::IndexMap;
use sb_contract::{AppError, Description, DocId, Project, Result};
use sb_scripts::gparam::{self, Gparam};
use sb_settings::localization::Argument;
use sb_settings::Localization;

use super::annotations::{FieldAnnotation, GroupAnnotation};
use super::changes::{FileEdit, GparamEdit, Merge, Place, Step};
use super::doc::{GparamDoc, Objects};
use super::files::GparamFiles;
use super::value::{float_key, Change, Value, ValueRow, ValueType};

/// Which ID the copies of rows get. It moves up to the next one that is free at the time of the copy.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CopyTo {
    /// The one of the row plus this, at the same time.
    Offset(i32),
    /// This one. `time_of_day` is for files that have it; without one a copy keeps that of its row.
    Id { id: i32, time_of_day: Option<f32> },
}

/// Where an imported row goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowPlace {
    /// Instead of this row.
    Over(u32),
    After(u32),
    Before(u32),
    End,
}

/// Which IDs a field has at which times of day. It has each of them once, except in some files of Dark Souls II, and until the
/// user gives a row the ID of another.
///
/// For a preview it can also be of a file that isn't open, with [`ValueType::from_file`].
#[derive(Debug, Clone, Default)]
pub struct Slots(HashSet<(i32, u32)>);

impl Slots {
    pub fn insert(&mut self, id: i32, time_of_day: f32) {
        self.0.insert((id, float_key(time_of_day)));
    }

    /// `GparamUtils.IsSlotTaken`
    pub fn is_taken(&self, id: i32, time_of_day: f32) -> bool {
        self.0.contains(&(id, float_key(time_of_day)))
    }

    /// The first ID from this one on, but at least 0, that is free at the time (`GparamUtils.NextFreeValueId`).
    pub fn next_free(&self, start: i32, time_of_day: f32) -> i32 {
        // After the last one it goes on with the lowest, as in C#
        let mut ids = (start.max(0)..=i32::MAX).chain(i32::MIN..0);
        ids.find(|id| !self.is_taken(*id, time_of_day)).unwrap_or(start)
    }
}

impl<'a> FromIterator<&'a ValueRow> for Slots {
    fn from_iter<T: IntoIterator<Item = &'a ValueRow>>(rows: T) -> Self {
        Self(rows.into_iter().map(|row| (row.id, float_key(row.time_of_day))).collect())
    }
}

impl GparamDoc {
    /// Those of all rows of a field but one.
    pub fn slots(&self, field: u32, except: Option<u32>) -> Slots {
        self.rows(field).filter(|(row, _)| Some(*row) != except).map(|(_, row)| row).collect()
    }

    fn time(&self, time_of_day: f32) -> f32 {
        if self.has_time_of_day() {
            time_of_day
        } else {
            0.0
        }
    }
}

fn text(project: &Project, key: &str, arguments: &[&dyn Argument]) -> String {
    project.shared.get::<Localization>().format(key, arguments)
}

pub(super) fn gone(project: &Project) -> AppError {
    AppError::not_found(text(project, "GPARAM_Edit_Target_Gone", &[]))
}

fn files(project: &Project) -> Result<&GparamFiles> {
    project.parts.get::<GparamFiles>()
}

/// The file that a group, field or row is in, unless it was removed.
fn doc_of(project: &Project, id: u32) -> Result<Option<&GparamDoc>> {
    let doc = files(project)?.doc_of(id);
    Ok(doc.filter(|doc| doc.group(id).is_some() || doc.field(id).is_some() || doc.row(id).is_some()))
}

fn finish(project: &Project, key: &str, files: Vec<(DocId, FileEdit)>) -> Option<GparamEdit> {
    GparamEdit::new(files, Description::new(text(project, key, &[])))
}

/// Rows of any files, each once and in their order, without those that are gone.
fn rows_by_file(project: &Project, rows: &[u32]) -> Result<IndexMap<DocId, Vec<(u32, ValueRow)>>> {
    let mut found: IndexMap<DocId, Vec<(u32, ValueRow)>> = IndexMap::new();
    let mut seen = HashSet::new();
    for id in rows.iter().copied().filter(|row| seen.insert(*row)) {
        if let Some(doc) = files(project)?.doc_of(id) {
            if let Some(row) = doc.row(id) {
                found.entry(doc.id).or_default().push((id, row.clone()));
            }
        }
    }
    Ok(found)
}

/// Inserts before the object that has this index, one after the other.
fn insert_all(place: Place, index: usize, objects: impl IntoIterator<Item = u32>) -> Vec<Step> {
    (index..).zip(objects).map(|(index, object)| Step::Insert { place, index, object }).collect()
}

fn new_field(project: &Project, annotation: &FieldAnnotation) -> Result<gparam::Field> {
    let value_type = ValueType::from_class(&annotation.r#type).ok_or_else(|| {
        let arguments: [&dyn Argument; 2] = [&annotation.id, &annotation.r#type];
        AppError::invalid(text(project, "GPARAM_Edit_Unknown_Type", &arguments))
    })?;
    let row = ValueRow { id: 0, time_of_day: 0.0, value: value_type.default_value() };
    let values = value_type.to_file([&row].into_iter());
    Ok(gparam::Field::new(annotation.id.clone(), annotation.name.clone(), values))
}

/// An error when the value has another type than the field.
fn check_type(project: &Project, field_type: ValueType, value: &Value) -> Result<()> {
    if value.value_type() == field_type {
        return Ok(());
    }
    let arguments: [&dyn Argument; 2] = [&value.value_type().label(), &field_type.label()];
    Err(AppError::invalid(text(project, "GPARAM_Edit_Other_Type", &arguments)))
}

impl GparamEdit {
    /// Adds groups that the file doesn't have yet, each with all the fields that the annotations know
    /// (`AddGroupAction.cs`). A field starts with the ID 0.
    pub fn add_groups(project: &Project, doc: DocId, groups: &[&GroupAnnotation]) -> Result<Option<Self>> {
        let doc = files(project)?.doc(doc).ok_or_else(|| gone(project))?;
        let mut keys: HashSet<&str> = doc.groups().iter().filter_map(|id| Some(doc.group(*id)?.key.as_str())).collect();
        let mut objects = Objects::for_file(doc.header());
        let mut added = Vec::new();
        for group in groups.iter().filter(|group| keys.insert(&group.id)) {
            let fields = group.fields.iter().map(|field| new_field(project, field)).collect::<Result<_>>()?;
            let (key, name) = (group.id.clone(), group.name.clone());
            let group = gparam::Param { fields, key, name, comments: Vec::new() };
            added.push(objects.add_group(project, doc.shown_state(), group)?);
        }
        let steps = insert_all(Place::File(doc.shown_state()), doc.groups().len(), added);
        let edit = FileEdit::of_ids(steps, objects);
        Ok(finish(project, "GPARAM_Action_Name_Add_Groups", vec![(doc.id, edit)]))
    }

    /// Adds fields that the group doesn't have yet, each with the ID 0 (`AddFieldAction.cs`).
    pub fn add_fields(project: &Project, group: u32, fields: &[&FieldAnnotation]) -> Result<Option<Self>> {
        let doc = doc_of(project, group)?.ok_or_else(|| gone(project))?;
        let old = &doc.group(group).ok_or_else(|| gone(project))?.fields;
        let mut keys: HashSet<&str> = old.iter().filter_map(|id| Some(doc.field(*id)?.key.as_str())).collect();
        let mut objects = Objects::for_file(doc.header());
        let mut added = Vec::new();
        for field in fields.iter().filter(|field| keys.insert(&field.id)) {
            added.push(objects.add_field(project, group, new_field(project, field)?)?);
        }
        let steps = insert_all(Place::Group(group), old.len(), added);
        let edit = FileEdit::of_ids(steps, objects);
        Ok(finish(project, "GPARAM_Action_Name_Add_Fields", vec![(doc.id, edit)]))
    }

    /// Adds rows at the end of a field. One whose ID is taken at its time gets the next free one (`AddValueAction.cs`). C#
    /// leaves out values of another type without a word.
    pub fn add_rows(project: &Project, field: u32, rows: Vec<ValueRow>) -> Result<Option<Self>> {
        let doc = doc_of(project, field)?.ok_or_else(|| gone(project))?;
        let value_type = doc.field(field).ok_or_else(|| gone(project))?.value_type;
        rows.iter().try_for_each(|row| check_type(project, value_type, &row.value))?;
        let index = doc.rows(field).count();
        Self::add_free_rows(project, doc, field, index, rows, "GPARAM_Action_Name_Add_Values")
    }

    /// Copies rows of one field to behind the last of them (`AddValueAction.cs`).
    pub fn duplicate_rows(project: &Project, field: u32, rows: &[u32], to: CopyTo) -> Result<Option<Self>> {
        let doc = doc_of(project, field)?.ok_or_else(|| gone(project))?;
        let sources: Vec<_> = doc.rows(field).enumerate().filter(|(_, (id, _))| rows.contains(id)).collect();
        let Some((last, _)) = sources.last() else { return Ok(None) };
        let copies = sources.iter().map(|(_, (_, row))| match to {
            CopyTo::Offset(offset) => ValueRow { id: row.id.wrapping_add(offset), ..(*row).clone() },
            CopyTo::Id { id, time_of_day } => {
                ValueRow { id, time_of_day: time_of_day.unwrap_or(row.time_of_day), value: row.value.clone() }
            }
        });
        Self::add_free_rows(project, doc, field, last + 1, copies.collect(), "GPARAM_Action_Name_Duplicate_Values")
    }

    /// Each with the next ID that is free.
    fn add_free_rows(
        project: &Project,
        doc: &GparamDoc,
        field: u32,
        index: usize,
        mut rows: Vec<ValueRow>,
        name: &str,
    ) -> Result<Option<Self>> {
        let mut taken = doc.slots(field, None);
        for row in &mut rows {
            row.time_of_day = doc.time(row.time_of_day);
            row.id = taken.next_free(row.id, row.time_of_day);
            taken.insert(row.id, row.time_of_day);
        }
        let mut objects = Objects::for_file(doc.header());
        let added = objects.add_rows(project, field, rows)?;
        let steps = insert_all(Place::Field(field), index, added);
        let edit = FileEdit::of_ids(steps, objects);
        Ok(finish(project, name, vec![(doc.id, edit)]))
    }

    /// Deletes groups of any files (`DeleteGroupAction.cs`).
    pub fn delete_groups(project: &Project, groups: &[u32]) -> Result<Option<Self>> {
        let find = |doc: &GparamDoc, id| {
            Some((Place::File(doc.shown_state()), doc.groups().iter().position(|group| *group == id)?))
        };
        Self::delete(project, groups, find, "GPARAM_Action_Name_Delete_Groups")
    }

    /// Deletes fields of any groups (`DeleteFieldAction.cs`).
    pub fn delete_fields(project: &Project, fields: &[u32]) -> Result<Option<Self>> {
        let find = |doc: &GparamDoc, id| {
            let group = doc.field(id)?.group;
            Some((Place::Group(group), doc.group(group)?.fields.iter().position(|field| *field == id)?))
        };
        Self::delete(project, fields, find, "GPARAM_Action_Name_Delete_Fields")
    }

    /// Deletes rows of any fields (`DeleteValueAction.cs`).
    pub fn delete_rows(project: &Project, rows: &[u32]) -> Result<Option<Self>> {
        let find = |doc: &GparamDoc, id| {
            let field = doc.field_of(id)?;
            Some((Place::Field(field), doc.field(field)?.rows.iter().position(|row| *row == id)?))
        };
        Self::delete(project, rows, find, "GPARAM_Action_Name_Delete_Values")
    }

    fn delete(
        project: &Project,
        ids: &[u32],
        find: impl Fn(&GparamDoc, u32) -> Option<(Place, usize)>,
        name: &str,
    ) -> Result<Option<Self>> {
        let mut found: IndexMap<DocId, Vec<(usize, Step)>> = IndexMap::new();
        let mut seen = HashSet::new();
        for id in ids.iter().copied().filter(|id| seen.insert(*id)) {
            let Some(doc) = files(project)?.doc_of(id) else { continue };
            if let Some((place, index)) = find(doc, id) {
                found.entry(doc.id).or_default().push((index, Step::Remove { place, object: id }));
            }
        }
        let edits = found.into_iter().map(|(doc, mut steps)| {
            // The last one first, so that an undo puts each back where it was
            steps.sort_by_key(|(index, _)| std::cmp::Reverse(*index));
            let steps = steps.into_iter().map(|(_, step)| step).collect();
            (doc, FileEdit::of_ids(steps, Objects::default()))
        });
        Ok(finish(project, name, edits.collect()))
    }

    /// Changes the values of rows (`EditValueAction.cs`). A number for a field of another type is converted. A redo sets the
    /// same values again; C# calculates with those that it finds, which differ when another view changed them.
    pub fn set_values(project: &Project, rows: &[u32], value: &Value, change: Change) -> Result<Option<Self>> {
        let mut converted: HashMap<ValueType, Value> = HashMap::new();
        let mut edits = Vec::new();
        for (doc, rows) in rows_by_file(project, rows)? {
            let mut edit = FileEdit::default();
            for (id, row) in rows {
                let value_type = row.value.value_type();
                let incoming = match converted.get(&value_type) {
                    Some(value) => value,
                    None => {
                        let new = value.convert(value_type).ok_or_else(|| {
                            let arguments: [&dyn Argument; 1] = [&value_type.label()];
                            AppError::invalid(text(project, "GPARAM_Edit_Value_Does_Not_Fit", &arguments))
                        })?;
                        converted.entry(value_type).or_insert(new)
                    }
                };
                let new = row.value.changed(change, incoming);
                if !new.is_identical(&row.value) {
                    edit.steps.push(Step::Value { row: id, value: new });
                }
            }
            edits.push((doc, edit));
        }
        Ok(finish(project, "GPARAM_Action_Name_Edit_Value", edits))
    }

    /// Gives rows this ID, also when another row of the field has it already (`EditValueIdAction.cs`).
    pub fn set_ids(project: &Project, rows: &[u32], id: i32) -> Result<Option<Self>> {
        let edits = rows_by_file(project, rows)?.into_iter().map(|(doc, rows)| {
            let rows = rows.into_iter().filter(|(_, row)| row.id != id);
            let steps = rows.map(|(row, _)| Step::Id { row, id }).collect();
            (doc, FileEdit::of_ids(steps, Objects::default()))
        });
        Ok(finish(project, "GPARAM_Action_Name_Edit_ID", edits.collect()))
    }

    /// Sets the time of day of rows (`EditValueTimeOfDayAction.cs`). Nothing changes in a file that has none.
    pub fn set_times(project: &Project, rows: &[u32], time_of_day: f32) -> Result<Option<Self>> {
        let files = files(project)?;
        let edits = rows_by_file(project, rows)?.into_iter().map(|(id, rows)| {
            let is_timed = files.doc(id).is_some_and(GparamDoc::has_time_of_day);
            let rows =
                rows.into_iter().filter(|(_, row)| is_timed && row.time_of_day.to_bits() != time_of_day.to_bits());
            let steps = rows.map(|(row, _)| Step::TimeOfDay { row, time: time_of_day }).collect();
            (id, FileEdit::new(steps, Objects::default()))
        });
        Ok(finish(project, "GPARAM_Action_Name_Edit_Time_of_Day", edits.collect()))
    }

    /// Gives each row a value, an ID and a time of day of its own, in any files (`MassSetValuesAction.cs`). When a row is there
    /// twice, the last one counts.
    pub fn set_rows(project: &Project, rows: Vec<(u32, ValueRow)>) -> Result<Option<Self>> {
        let rows: IndexMap<u32, ValueRow> = rows.into_iter().collect();
        let ids: Vec<_> = rows.keys().copied().collect();
        let mut edits = Vec::new();
        for (id, old_rows) in rows_by_file(project, &ids)? {
            let is_timed = files(project)?.doc(id).is_some_and(GparamDoc::has_time_of_day);
            let mut edit = FileEdit::default();
            for (row, old) in old_rows {
                let Some(new) = rows.get(&row) else { continue };
                check_type(project, old.value.value_type(), &new.value)?;
                if !new.value.is_identical(&old.value) {
                    edit.steps.push(Step::Value { row, value: new.value.clone() });
                }
                if new.id != old.id {
                    edit.steps.push(Step::Id { row, id: new.id });
                    edit.are_ids_changed = true;
                }
                if is_timed && new.time_of_day.to_bits() != old.time_of_day.to_bits() {
                    edit.steps.push(Step::TimeOfDay { row, time: new.time_of_day });
                }
            }
            edits.push((id, edit));
        }
        Ok(finish(project, "GPARAM_Action_Name_Mass_Edit", edits))
    }

    /// Puts a row into a field, or over one that is there. When its ID is taken at its time, it gets the next free one
    /// (`InsertFieldValueAction.cs`).
    pub fn import_row(project: &Project, field: u32, row: ValueRow, place: RowPlace) -> Result<Option<Self>> {
        let doc = doc_of(project, field)?.ok_or_else(|| gone(project))?;
        let value_type = doc.field(field).ok_or_else(|| gone(project))?.value_type;
        check_type(project, value_type, &row.value)?;
        let index_of = |target| doc.rows(field).position(|(row, _)| row == target);
        let (index, over) = match place {
            RowPlace::Over(target) if index_of(target).is_none() => return Ok(None),
            RowPlace::Over(target) => (None, Some(target)),
            RowPlace::After(target) => (index_of(target).map(|index| index + 1), None),
            RowPlace::Before(target) => (index_of(target), None),
            RowPlace::End => (None, None),
        };
        let mut row = ValueRow { time_of_day: doc.time(row.time_of_day), ..row };
        // C# leaves a negative ID as it is, unless it is taken
        let taken = doc.slots(field, over);
        if taken.is_taken(row.id, row.time_of_day) {
            row.id = taken.next_free(row.id, row.time_of_day);
        }
        let mut objects = Objects::for_file(doc.header());
        let new = objects.add_rows(project, field, vec![row])?.start;
        let place = Place::Field(field);
        let step = match over {
            Some(old) => Step::Replace { place, old, new },
            None => Step::Insert { place, index: index.unwrap_or_else(|| doc.rows(field).count()), object: new },
        };
        let edit = FileEdit::of_ids(vec![step], objects);
        Ok(finish(project, "GPARAM_Action_Name_Import_Value", vec![(doc.id, edit)]))
    }

    /// Puts a field in place of `replaced`, or else of the one with its key, or else at the end (`ImportFieldAction.cs`).
    pub fn import_field(
        project: &Project,
        group: u32,
        field: gparam::Field,
        replaced: Option<u32>,
    ) -> Result<Option<Self>> {
        let doc = doc_of(project, group)?.ok_or_else(|| gone(project))?;
        let fields = &doc.group(group).ok_or_else(|| gone(project))?.fields;
        if replaced.is_some_and(|field| !fields.contains(&field)) {
            return Ok(None);
        }
        let old = replaced.or_else(|| doc.field_by_key(group, &field.key));
        let mut objects = Objects::for_file(doc.header());
        let new = objects.add_field(project, group, field)?;
        let steps = vec![Step::put(Place::Group(group), old, new, fields.len())];
        let edit = FileEdit::of_ids(steps, objects);
        Ok(finish(project, "GPARAM_Action_Name_Import_Field", vec![(doc.id, edit)]))
    }

    /// Puts a group in place of `replaced`, or else of the one with its key, or else at the end (`ImportParamAction.cs`).
    pub fn import_group(
        project: &Project,
        doc: DocId,
        group: gparam::Param,
        replaced: Option<u32>,
    ) -> Result<Option<Self>> {
        let doc = files(project)?.doc(doc).ok_or_else(|| gone(project))?;
        if replaced.is_some_and(|group| !doc.groups().contains(&group)) {
            return Ok(None);
        }
        let old = replaced.or_else(|| doc.group_by_key(&group.key));
        let mut objects = Objects::for_file(doc.header());
        let new = objects.add_group(project, doc.shown_state(), group)?;
        let steps = vec![Step::put(Place::File(doc.shown_state()), old, new, doc.groups().len())];
        let edit = FileEdit::of_ids(steps, objects);
        Ok(finish(project, "GPARAM_Action_Name_Import_Group", vec![(doc.id, edit)]))
    }

    /// Replaces everything in a file (`ImportGparamAction.cs`). All its groups, fields and rows get new ids.
    pub fn import_file(project: &Project, doc: DocId, gparam: Gparam) -> Result<Option<Self>> {
        let doc = files(project)?.doc(doc).ok_or_else(|| gone(project))?;
        let mut objects = Objects::for_file(&gparam);
        // `CopyGparamState` leaves the bytes behind the content as they are
        let padding = doc.header().padding.clone();
        let new = objects.add_state(project, Gparam { padding, ..gparam })?;
        let edit = FileEdit::new(vec![Step::Show { old: doc.shown_state(), new }], objects);
        Ok(finish(project, "GPARAM_Action_Name_Import_File", vec![(doc.id, edit)]))
    }

    /// The rows of each ID take the place of those that the field has with it. An ID that is new goes before the first
    /// higher one (`ReplaceValuesByIdAction.cs`).
    pub fn replace_rows_by_id(project: &Project, field: u32, rows: Vec<ValueRow>) -> Result<Option<Self>> {
        let doc = doc_of(project, field)?.ok_or_else(|| gone(project))?;
        let value_type = doc.field(field).ok_or_else(|| gone(project))?.value_type;
        rows.iter().try_for_each(|row| check_type(project, value_type, &row.value))?;

        let mut objects = Objects::for_file(doc.header());
        let mut now: Vec<(u32, i32)> = doc.rows(field).map(|(row, content)| (row, content.id)).collect();
        let place = Place::Field(field);
        let mut steps = Vec::new();
        let mut rows = rows;
        // Stable, so that the rows of an ID stay in their order
        rows.sort_by_key(|row| row.id);
        for rows in rows.chunk_by(|a, b| a.id == b.id) {
            let id = rows[0].id;
            let first = now.iter().position(|(_, old)| *old == id);
            let index = first.or_else(|| now.iter().position(|(_, old)| *old > id)).unwrap_or(now.len());
            let old = now.iter().filter(|(_, old)| *old == id);
            steps.extend(old.map(|(row, _)| Step::Remove { place, object: *row }));
            now.retain(|(_, old)| *old != id);

            let added = objects.add_rows(project, field, rows.to_vec())?;
            now.splice(index..index, added.clone().map(|row| (row, id)));
            steps.extend(insert_all(place, index, added));
        }
        let edit = FileEdit::of_ids(steps, objects);
        Ok(finish(project, "GPARAM_Action_Name_Replace_Values", vec![(doc.id, edit)]))
    }
}

/// For a merge, which takes over parts of another file: as they are, and without looking whether their keys or IDs are there
/// already. An index is the place of the first one; what is behind the end goes to the end.
///
/// A merge is an `Edit::group` that starts with [`begin_merge`](Self::begin_merge), has any of these, and ends with
/// [`end_merge`](Self::end_merge).
///
/// The two make the lists of the IDs that the game uses from those that the file had at the beginning, as if all changes since
/// then were one (`GparamUtils.RebuildParamExtras`). Each edit already does so for itself, but C# does it once for all of a
/// merge, also when nothing but the header changed: a value that it adds for an ID that the game ignores makes the game use the
/// ID, and one that goes and comes back keeps its place.
impl GparamEdit {
    pub fn begin_merge(project: &Project, doc: DocId) -> Result<Option<Self>> {
        Self::merge(project, doc, Merge::Begin)
    }

    pub fn end_merge(project: &Project, doc: DocId) -> Result<Option<Self>> {
        Self::merge(project, doc, Merge::End)
    }

    fn merge(project: &Project, doc: DocId, merge: Merge) -> Result<Option<Self>> {
        let doc = files(project)?.doc(doc).ok_or_else(|| gone(project))?;
        let mut edit = FileEdit::of_ids(vec![Step::Lists { state: doc.shown_state() }], Objects::default());
        edit.merge = Some(merge);
        Ok(finish(project, "GPARAM_Action_Name_Import_File", vec![(doc.id, edit)]))
    }

    pub fn insert_group(project: &Project, doc: DocId, group: gparam::Param, index: usize) -> Result<Option<Self>> {
        let doc = files(project)?.doc(doc).ok_or_else(|| gone(project))?;
        let mut objects = Objects::for_file(doc.header());
        let object = objects.add_group(project, doc.shown_state(), group)?;
        let place = Place::File(doc.shown_state());
        let edit = FileEdit::of_ids(vec![Step::Insert { place, index, object }], objects);
        Ok(finish(project, "GPARAM_Action_Name_Import_Group", vec![(doc.id, edit)]))
    }

    pub fn insert_field(project: &Project, group: u32, field: gparam::Field, index: usize) -> Result<Option<Self>> {
        let doc = doc_of(project, group)?.filter(|doc| doc.group(group).is_some()).ok_or_else(|| gone(project))?;
        let mut objects = Objects::for_file(doc.header());
        let object = objects.add_field(project, group, field)?;
        let edit = FileEdit::of_ids(vec![Step::Insert { place: Place::Group(group), index, object }], objects);
        Ok(finish(project, "GPARAM_Action_Name_Import_Field", vec![(doc.id, edit)]))
    }

    pub fn insert_rows(project: &Project, field: u32, rows: Vec<ValueRow>, index: usize) -> Result<Option<Self>> {
        let doc = doc_of(project, field)?.ok_or_else(|| gone(project))?;
        let value_type = doc.field(field).ok_or_else(|| gone(project))?.value_type;
        rows.iter().try_for_each(|row| check_type(project, value_type, &row.value))?;
        let mut objects = Objects::for_file(doc.header());
        let added = objects.add_rows(project, field, rows)?;
        let edit = FileEdit::of_ids(insert_all(Place::Field(field), index, added), objects);
        Ok(finish(project, "GPARAM_Action_Name_Import_Value", vec![(doc.id, edit)]))
    }

    /// The name and the comments of a group.
    pub fn set_group_texts(project: &Project, group: u32, name: String, comments: Vec<String>) -> Result<Option<Self>> {
        let doc = doc_of(project, group)?.ok_or_else(|| gone(project))?;
        let old = doc.group(group).ok_or_else(|| gone(project))?;
        let is_same = old.name == name && old.comments == comments;
        let step = (!is_same).then_some(Step::GroupTexts { group, name, comments });
        let edit = FileEdit::new(step.into_iter().collect(), Objects::default());
        Ok(finish(project, "GPARAM_Action_Name_Import_Group", vec![(doc.id, edit)]))
    }

    /// The name and the unknown number of a field.
    pub fn set_field_texts(project: &Project, field: u32, name: String, unk: i16) -> Result<Option<Self>> {
        let doc = doc_of(project, field)?.ok_or_else(|| gone(project))?;
        let old = doc.field(field).ok_or_else(|| gone(project))?;
        let is_same = old.name == name && old.unk == unk;
        let step = (!is_same).then_some(Step::FieldTexts { field, name, unk });
        let edit = FileEdit::new(step.into_iter().collect(), Objects::default());
        Ok(finish(project, "GPARAM_Action_Name_Import_Field", vec![(doc.id, edit)]))
    }

    /// `unk0d`, `unk40` and `unk50` of the file.
    pub fn set_header(project: &Project, doc: DocId, unk0d: bool, unk40: f32, unk50: f32) -> Result<Option<Self>> {
        let doc = files(project)?.doc(doc).ok_or_else(|| gone(project))?;
        let old = doc.header();
        let bits = |unk40: f32, unk50: f32| (unk40.to_bits(), unk50.to_bits());
        let is_same = old.unk0d == unk0d && bits(old.unk40, old.unk50) == bits(unk40, unk50);
        let step = (!is_same).then_some(Step::Header { state: doc.shown_state(), unk0d, unk40, unk50 });
        let edit = FileEdit::new(step.into_iter().collect(), Objects::default());
        Ok(finish(project, "GPARAM_Action_Name_Import_File", vec![(doc.id, edit)]))
    }
}

impl Step {
    /// In place of `old`, or at the end of `count` objects.
    fn put(place: Place, old: Option<u32>, new: u32, count: usize) -> Self {
        match old {
            Some(old) => Self::Replace { place, old, new },
            None => Self::Insert { place, index: count, object: new },
        }
    }
}
