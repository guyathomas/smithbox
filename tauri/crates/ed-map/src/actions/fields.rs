use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};

use sb_contract::{AppError, Project, PropertyEdit, Result};
use sb_core::props::FieldChange;
use sb_fields::{Access, FieldDesc, FieldPath, Node, Object, Step, Value};
use sb_settings::Localization;

use super::loose::{no_fields, Loose};
use super::step::{Change, MapStep};
use super::texts;
use crate::session::{EntityData, MapSession, NewValue};

/// New values for the groups of an object, such as those of its `DrawGroups`.
#[derive(Debug, Clone, PartialEq)]
pub struct NewGroups {
    pub object: u32,
    /// The field with all of them.
    pub path: FieldPath,
    pub groups: Vec<u32>,
}

/// Sets fields of any objects (`PropChangeAction`). Values are converted to the type of their field. Those that are
/// there already are left out; `None` when none is left, so that there is no step to undo. A value that a field can't
/// have fails, and nothing is changed.
///
/// To show a value while it is dragged or typed, give the step to [`live`](sb_edit::Edit::live) instead of running it.
///
/// A new `Name` doesn't change the references to the object. [`rename`](super::rename) does.
pub fn set_fields(project: &Project, values: Vec<NewValue>) -> Result<Option<MapStep>> {
    let changed = Changed::find(project, values)?;
    let name = texts::set_fields(project, &changed.fields, &changed.objects)?;
    Ok(changed.into_step(name))
}

/// Sets the same field of several objects to the same value, but for those that don't have it (`PropMultChangeAction`).
pub fn set_field(project: &Project, objects: &[u32], path: &FieldPath, value: &Value) -> Result<Option<MapStep>> {
    let objects = with_field(project, objects, path)?;
    let new = |object: &u32| NewValue { object: *object, path: path.clone(), value: value.clone() };
    set_same(project, &objects, path, objects.iter().map(new).collect())
}

/// What the user did in a property grid with these objects, but for those that don't have the field. A value that can't
/// be read is an error in his language. Only the caller can take a field back to the value of the game's file, which he
/// has.
pub fn edit_property(project: &Project, objects: &[u32], edit: &PropertyEdit) -> Result<Option<MapStep>> {
    let path: FieldPath = edit.path().parse()?;
    let objects = with_field(project, objects, &path)?;
    let words = project.shared.get::<Localization>();
    let mut values = Vec::new();
    for object in &objects {
        // It checks every kind of edit
        if let Some(value) = edited(&*fields_of(project, *object)?, edit, &words)? {
            values.push(NewValue { object: *object, path: path.clone(), value });
        }
    }
    match edit {
        PropertyEdit::Insert { index, .. } => add_item(project, &objects, &path, *index as usize, None),
        PropertyEdit::Remove { index, .. } => remove_item(project, &objects, &path, *index as usize),
        _ => set_same(project, &objects, &path, values),
    }
}

/// The value that a field has after an edit. `None` when it has it already.
pub(super) fn edited(object: &dyn Object, edit: &PropertyEdit, words: &Localization) -> Result<Option<Value>> {
    let Some(mut change) = FieldChange::of(object, edit, None, words)? else { return Ok(None) };
    let mut copy = sb_fields::snapshot(object);
    change.swap(&mut copy)?;
    Ok(Some(change.path().get(&copy)?))
}

/// The history names all of the objects, also those that had the value.
fn set_same(project: &Project, objects: &[u32], path: &FieldPath, values: Vec<NewValue>) -> Result<Option<MapStep>> {
    let changed = Changed::find(project, values)?;
    Ok(changed.into_step(field_text(project, "MAP_History_Set_Field", objects, path)?))
}

/// `Set {0} on {1}`
fn field_text(project: &Project, key: &str, objects: &[u32], path: &FieldPath) -> Result<String> {
    let field = match objects.first() {
        Some(object) => field_name(&*fields_of(project, *object)?, path),
        None => path.to_string(),
    };
    let objects = texts::name_objects(project, objects)?;
    Ok(project.shared.get::<Localization>().format(key, &[&field, &objects]))
}

/// The objects that have a field. An error when none has it.
fn with_field(project: &Project, objects: &[u32], path: &FieldPath) -> Result<Vec<u32>> {
    let session: &MapSession = project.parts.get()?;
    let (mut found, mut seen) = (Vec::with_capacity(objects.len()), HashSet::new());
    for object in objects {
        session.map_of(*object)?;
        let fields = fields_of(project, *object);
        if fields.is_ok_and(|fields| path.get(&*fields).is_ok()) && seen.insert(*object) {
            found.push(*object);
        }
    }
    if found.is_empty() && !objects.is_empty() {
        return Err(AppError::not_found(format!("No object has the field {path}")));
    }
    Ok(found)
}

/// Adds an item to a list of each object, a new one without a value (`AddListEntryAction`). After the last one there is
/// no place, so a greater index means the end.
pub fn add_item(
    project: &Project,
    objects: &[u32],
    path: &FieldPath,
    index: usize,
    value: Option<Value>,
) -> Result<Option<MapStep>> {
    let mut changes = Vec::with_capacity(objects.len());
    for object in objects {
        let Some(count) = path.get(&*fields_of(project, *object)?)?.len() else { return Err(no_items(path)) };
        let (path, value) = (path.clone(), value.clone());
        changes.push(Change::AddItem { object: *object, path, index: index.min(count), value });
    }
    items_step(project, "MAP_History_Add_Entry", objects, path, changes)
}

/// Removes an item from a list of each object (`RemoveListEntryAction`).
pub fn remove_item(project: &Project, objects: &[u32], path: &FieldPath, index: usize) -> Result<Option<MapStep>> {
    let remove = |object: &u32| Change::RemoveItem { object: *object, path: path.clone(), index };
    items_step(project, "MAP_History_Remove_Entry", objects, path, objects.iter().map(remove).collect())
}

fn items_step(
    project: &Project,
    key: &str,
    objects: &[u32],
    path: &FieldPath,
    changes: Vec<Change>,
) -> Result<Option<MapStep>> {
    let Some(first) = objects.first() else { return Ok(None) };
    let view = project.parts.get::<MapSession>()?.map_of(*first)?.view();
    Ok(MapStep::new(view, changes, field_text(project, key, objects, path)?))
}

/// Copies values into the array of each object, as many as both have (`PropArrayCopyAction`).
pub fn copy_array(project: &Project, objects: &[u32], path: &FieldPath, values: &[Value]) -> Result<Option<MapStep>> {
    let mut items = Vec::new();
    for object in objects {
        items.extend(new_items(project, *object, path, values)?);
    }
    let changed = Changed::find(project, items)?;
    Ok(changed.into_step(texts::about(project, "MAP_History_Copy_Array", objects)?))
}

/// Sets the groups of objects in one step (`DisplayGroupEditAction`), as many as the field has.
pub fn set_groups(project: &Project, groups: Vec<NewGroups>) -> Result<Option<MapStep>> {
    let (mut values, mut objects) = (Vec::new(), Vec::new());
    for NewGroups { object, path, mut groups } in groups {
        let mut path = path;
        if let Some(condition) = condition_of(&*fields_of(project, object)?, &path) {
            let value = Value::I32(split_condition(&mut groups, condition));
            values.push(NewValue { object, path: path.child(Step::Field(CONDITION.to_owned())), value });
            path = path.child(Step::Field(GROUPS_WITH_CONDITION.to_owned()));
        }
        // Sekiro has some as signed numbers
        let held = path.get(&*fields_of(project, object)?)?;
        let bits = |(index, group): (usize, u32)| match held.item(index) {
            Some(Value::I32(_)) => Value::I32(group as i32),
            _ => Value::U32(group),
        };
        let groups: Vec<_> = groups.into_iter().enumerate().map(bits).collect();
        values.extend(new_items(project, object, &path, &groups)?);
        if !objects.contains(&object) {
            objects.push(object);
        }
    }
    let name = texts::about(project, "MAP_History_Display_Groups", &objects)?;
    Ok(Changed::find(project, values)?.into_step(name))
}

const CONDITION: &str = "Condition";
const GROUPS_WITH_CONDITION: &str = "DispGroups";

/// The `Condition` of a struct with groups, which is the number of one more group (`DisplayGroupStruct`).
fn condition_of(object: &dyn Object, path: &FieldPath) -> Option<i32> {
    path.child(Step::Field(GROUPS_WITH_CONDITION.to_owned())).get(object).ok()?;
    let condition = path.child(Step::Field(CONDITION.to_owned())).get(object).ok()?;
    condition.as_integer()?.try_into().ok()
}

/// Takes the group that is the condition out of all groups (`StoreStructGroups`): the one it is as long as it is on, or
/// else the first, or -1 for none.
fn split_condition(groups: &mut [u32], condition: i32) -> i32 {
    let bit = |group: usize| 1u32 << (group % 32);
    let is_on = |group: &usize| groups.get(group / 32).is_some_and(|groups| groups & bit(*group) != 0);
    let now = usize::try_from(condition).ok().filter(is_on).or_else(|| (0..groups.len() * 32).find(is_on));
    let Some(group) = now else { return -1 };
    if let Some(groups) = groups.get_mut(group / 32) {
        *groups &= !bit(group);
    }
    group as i32
}

fn new_items(project: &Project, object: u32, path: &FieldPath, values: &[Value]) -> Result<Vec<NewValue>> {
    let Some(count) = path.get(&*fields_of(project, object)?)?.len() else {
        return Err(no_items(path));
    };
    let item = |(index, value): (usize, &Value)| NewValue {
        object,
        path: path.child(Step::Index(index)),
        value: value.clone(),
    };
    Ok(values.iter().take(count).enumerate().map(item).collect())
}

/// What an object holds, or for rows of params what their columns hold.
pub(crate) enum Fields<'a> {
    Own(&'a dyn Object),
    Rows(sb_fields::ObjectValue),
}

pub(crate) fn fields_of(project: &Project, object: u32) -> Result<Fields<'_>> {
    let map = project.parts.get::<MapSession>()?.map_of(object)?;
    match map.entity(object)?.data() {
        rows @ EntityData::Rows { .. } => Ok(Fields::Rows(super::rows::LooseRows::copy_of(project, rows)?.fields)),
        _ => map.fields(object).map(Fields::Own).ok_or_else(no_fields),
    }
}

/// The values that are new, with what they are called in the history.
struct Changed {
    changes: Vec<Change>,
    /// Each once, in the order they were given.
    fields: Vec<String>,
    objects: Vec<u32>,
    renamed: HashSet<u32>,
    view: u32,
}

impl Changed {
    /// Tries them on copies of the objects, so that a value that doesn't fit fails before anything is changed.
    fn find(project: &Project, values: Vec<NewValue>) -> Result<Self> {
        let session = project.parts.get::<MapSession>()?;
        let mut found =
            Self { changes: Vec::new(), fields: Vec::new(), objects: Vec::new(), renamed: HashSet::new(), view: 0 };
        let mut owners: HashMap<u32, Loose> = HashMap::new();
        let mut seen = HashSet::new();
        for NewValue { object, path, value } in values {
            let map = session.map_of(object)?;
            let (owner, full_path) = match &map.entity(object)?.data() {
                EntityData::Inside { of, path: inside } => (*of, join(inside, &path)),
                _ => (object, path.clone()),
            };
            let owner = match owners.entry(owner) {
                Entry::Occupied(owner) => owner.into_mut(),
                Entry::Vacant(place) => place.insert(Loose::copy_of(project, map.entity(owner)?.data())?),
            };
            let field = property(owner.get(), &full_path);
            if field.as_ref().is_some_and(|field| is_locked(field, &full_path)) {
                return Err(AppError::refused(format!("{path} can't be set")));
            }
            let old = full_path.set(owner.get_mut()?, value)?;
            let value = full_path.get(owner.get())?;
            if value == old {
                continue;
            }
            if found.changes.is_empty() {
                found.view = map.view();
            }
            if matches!(path.steps(), [Step::Field(name)] if name == "Name") {
                found.renamed.insert(object);
            }
            let field = field.map_or_else(|| path.to_string(), |field| field.name.to_string());
            if !found.fields.contains(&field) {
                found.fields.push(field);
            }
            if seen.insert(object) {
                found.objects.push(object);
            }
            found.changes.push(Change::Set { object, path, value });
        }
        Ok(found)
    }

    fn into_step(self, name: String) -> Option<MapStep> {
        let step = MapStep::new(self.view, self.changes, name)?;
        // References to other objects with the old name can have another number then
        Some(if self.renamed.is_empty() { step } else { step.keeping_references(self.renamed) })
    }
}

fn join(outer: &FieldPath, inner: &FieldPath) -> FieldPath {
    outer.steps().iter().chain(inner.steps()).cloned().collect::<Vec<_>>().into()
}

/// The property that a path leads to, as the C# names it: `Position` for `Position.X`, `Groups` for `Groups[2]`.
fn property(object: &dyn Object, path: &FieldPath) -> Option<FieldDesc> {
    let mut node = Node::Object(object);
    let mut found = None;
    for step in path.steps() {
        node = match (node, step) {
            (Node::Object(object), Step::Field(name)) => {
                let ty = object.object_type();
                let index = ty.position(name)?;
                found = ty.fields.get(index).cloned();
                object.node_at(index)
            }
            (Node::Items(items), Step::Index(index)) => items.node_item(*index),
            _ => break,
        };
    }
    found
}

/// Whether a field can have another value.
pub fn can_set(object: &dyn Object, path: &FieldPath) -> bool {
    property(object, path).is_some_and(|field| !is_locked(&field, path))
}

/// Only the whole field is locked, not what is in it.
fn is_locked(field: &FieldDesc, path: &FieldPath) -> bool {
    field.access != Access::ReadWrite && matches!(path.steps().last(), Some(Step::Field(_)))
}

/// The name of the property for the history. The whole path when there is no such property.
fn field_name(object: &dyn Object, path: &FieldPath) -> String {
    property(object, path).map_or_else(|| path.to_string(), |field| field.name.to_string())
}

fn no_items(path: &FieldPath) -> AppError {
    AppError::invalid(format!("{path} has no items"))
}

impl<'a> std::ops::Deref for Fields<'a> {
    type Target = dyn Object + 'a;
    fn deref(&self) -> &Self::Target {
        match self {
            Self::Own(object) => *object,
            Self::Rows(rows) => rows,
        }
    }
}
