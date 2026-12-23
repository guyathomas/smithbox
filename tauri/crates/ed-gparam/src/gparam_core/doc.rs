use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::sync::atomic::AtomicU64;
use std::sync::{Arc, OnceLock};

use sb_containers::DcxType;
use sb_contract::{AppError, DocId, Project, Result, VanillaStatus};
use sb_project::project_model::FileEntry;
use sb_scripts::gparam::{self, Gparam, GparamVersion, UnkParamExtra};

use super::changes::{Place, Step};
use super::extras::{Listed, ListsBefore};
use super::files::Loaded;
use super::value::{ValueRow, ValueType};

/// A group of fields, `Param` in the file.
#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    pub key: String,
    /// As the file has it. The user sees the one of the annotations.
    pub name: String,
    pub comments: Vec<String>,
    /// The ids of its fields, in their order.
    pub fields: Vec<u32>,
    state: u32,
    listed: Listed,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Field {
    /// The id of its group.
    pub group: u32,
    pub key: String,
    pub name: String,
    pub unk: i16,
    pub value_type: ValueType,
    /// The ids of its rows, in their order.
    pub rows: Vec<u32>,
}

#[derive(Debug, Clone)]
struct Row {
    field: u32,
    content: ValueRow,
    /// Whether its ID is to be in the list of the group. It can be there for another row, too.
    is_used: bool,
}

/// All that is in a file. An import puts another one in its place, and the edits of other views stay with the one that they
/// were made for.
#[derive(Debug, Clone)]
struct State {
    /// Without its groups and their lists of IDs.
    header: Gparam,
    groups: Vec<u32>,
    /// All lists as they are in the file, until an edit makes them anew. A file can have several for a group.
    file_lists: Option<Vec<UnkParamExtra>>,
}

/// States, groups, fields and rows by their ids of the project. Also those that were removed: undoing an edit of a view needs
/// them, even after another view removed what is edited. In C# the steps hold the objects themselves.
#[derive(Debug, Clone, Default)]
pub(super) struct Objects {
    states: HashMap<u32, State>,
    groups: HashMap<u32, Group>,
    fields: HashMap<u32, Field>,
    rows: HashMap<u32, Row>,
    /// The blocks of ids that were made here.
    blocks: Vec<Range<u32>>,
    /// For a file without times of day. Then new rows have none.
    is_timeless: bool,
}

impl Objects {
    /// For this file, whose groups may still be missing.
    pub fn for_file(header: &Gparam) -> Self {
        Self { is_timeless: header.version < GparamVersion::V5, ..Self::default() }
    }

    fn ids(&mut self, project: &Project, count: usize) -> Result<Range<u32>> {
        let count = u32::try_from(count).map_err(|error| AppError::internal(error.to_string()))?;
        let ids = project.ids(count);
        self.blocks.push(ids.clone());
        Ok(ids)
    }

    /// Gives the id of the new state.
    pub fn add_state(&mut self, project: &Project, mut gparam: Gparam) -> Result<u32> {
        let id = self.ids(project, 1)?.start;
        let params = std::mem::take(&mut gparam.params);
        let lists = std::mem::take(&mut gparam.unk_param_extras);
        let mut groups = Vec::new();
        for (index, param) in (0..).zip(params) {
            let group = self.add_group(project, id, param)?;
            groups.push(group);
            let Some(group) = self.groups.get_mut(&group) else { continue };
            group.listed = Listed::from_file(&lists, index);
            let ids: HashSet<_> = group.listed.ids.iter().collect();
            for row in group.fields.iter().flat_map(|field| &self.fields[field].rows) {
                if let Some(row) = self.rows.get_mut(row) {
                    row.is_used = ids.contains(&row.content.id);
                }
            }
        }
        self.states.insert(id, State { header: gparam, groups, file_lists: Some(lists) });
        Ok(id)
    }

    pub fn add_group(&mut self, project: &Project, state: u32, group: gparam::Param) -> Result<u32> {
        let id = self.ids(project, 1)?.start;
        let gparam::Param { fields, key, name, comments } = group;
        let fields = fields.into_iter().map(|field| self.add_field(project, id, field)).collect::<Result<_>>()?;
        self.groups.insert(id, Group { key, name, comments, fields, state, listed: Listed::default() });
        Ok(id)
    }

    pub fn add_field(&mut self, project: &Project, group: u32, field: gparam::Field) -> Result<u32> {
        let id = self.ids(project, 1)?.start;
        let gparam::Field { key, name, unk, values, .. } = field;
        let (value_type, rows) = ValueType::from_file(values);
        let rows = self.add_rows(project, id, rows)?.collect();
        self.fields.insert(id, Field { group, key, name, unk, value_type, rows });
        Ok(id)
    }

    pub fn add_rows(&mut self, project: &Project, field: u32, mut rows: Vec<ValueRow>) -> Result<Range<u32>> {
        if self.is_timeless {
            rows.iter_mut().for_each(|row| row.time_of_day = 0.0);
        }
        let ids = self.ids(project, rows.len())?;
        self.rows.extend(ids.clone().zip(rows).map(|(id, content)| (id, Row { field, content, is_used: false })));
        Ok(ids)
    }

    /// Whether an object is here or in `other`, and all that it belongs to as well.
    pub fn has(&self, other: &Self, id: u32) -> bool {
        if let Some(row) = self.rows.get(&id).or_else(|| other.rows.get(&id)) {
            self.has(other, row.field)
        } else if let Some(field) = self.fields.get(&id).or_else(|| other.fields.get(&id)) {
            self.has(other, field.group)
        } else if let Some(group) = self.groups.get(&id).or_else(|| other.groups.get(&id)) {
            self.has(other, group.state)
        } else {
            self.states.contains_key(&id) || other.states.contains_key(&id)
        }
    }

    pub fn blocks(&self) -> &[Range<u32>] {
        &self.blocks
    }

    /// Takes everything out of `other`, which still knows what it made.
    fn append(&mut self, other: &mut Self) {
        self.states.extend(other.states.drain());
        self.groups.extend(other.groups.drain());
        self.fields.extend(other.fields.drain());
        self.rows.extend(other.rows.drain());
    }

    /// Gives `other` back what it made.
    fn give_back(&mut self, other: &mut Self) {
        for id in other.blocks.iter().cloned().flatten() {
            if let Some(row) = self.rows.remove(&id) {
                other.rows.insert(id, row);
            } else if let Some(field) = self.fields.remove(&id) {
                other.fields.insert(id, field);
            } else if let Some(group) = self.groups.remove(&id) {
                other.groups.insert(id, group);
            } else if let Some(state) = self.states.remove(&id) {
                other.states.insert(id, state);
            }
        }
    }

    fn param(&self, group: &Group) -> gparam::Param {
        let fields = group.fields.iter().filter_map(|field| self.fields.get(field)).map(|field| self.field(field));
        gparam::Param {
            fields: fields.collect(),
            key: group.key.clone(),
            name: group.name.clone(),
            comments: group.comments.clone(),
        }
    }

    fn field(&self, field: &Field) -> gparam::Field {
        let values = field.value_type.to_file(self.rows_of(field));
        gparam::Field { unk: field.unk, ..gparam::Field::new(field.key.clone(), field.name.clone(), values) }
    }

    fn rows_of<'a>(&'a self, field: &'a Field) -> impl ExactSizeIterator<Item = &'a ValueRow> {
        field.rows.iter().map(|row| &self.rows[row].content)
    }
}

/// An open GPARAM file. Its groups, fields and rows have ids of the project (tauri/docs/architecture/backend.md §4.6).
///
/// Only edits change it (see [`GparamEdit`](super::GparamEdit)), and none of its methods finds what was removed.
#[derive(Debug, Clone)]
pub struct GparamDoc {
    pub id: DocId,
    pub file: FileEntry,
    /// The id of the one that is shown.
    state: u32,
    objects: Objects,
    pub(super) origin: Loaded,
    statuses: OnceLock<HashMap<u32, VanillaStatus>>,
    /// A number for what is in it: another one after each edit, and the old one again when it is exactly as it was.
    content: u64,
    last_content: u64,
    /// The lists of IDs that a state had when a merge into it began.
    merge: Option<(u32, ListsBefore)>,
    /// How often the file was about to be saved. [`GparamFiles`](super::GparamFiles) has it too.
    pub(super) saves: Arc<AtomicU64>,
}

impl GparamDoc {
    pub(super) fn new(project: &Project, id: DocId, file: FileEntry, gparam: Gparam, origin: Loaded) -> Result<Self> {
        let mut objects = Objects::for_file(&gparam);
        let state = objects.add_state(project, gparam)?;
        Ok(Self {
            id,
            file,
            state,
            objects,
            origin,
            statuses: OnceLock::new(),
            content: 0,
            last_content: 0,
            merge: None,
            saves: Arc::default(),
        })
    }

    /// The parts of the file that aren't groups. `params` and `unk_param_extras` are empty here;
    /// [`to_gparam`](Self::to_gparam) has them.
    pub fn header(&self) -> &Gparam {
        &self.state().header
    }

    fn state(&self) -> &State {
        &self.objects.states[&self.state]
    }

    /// Files from before Sekiro (Dark Souls II and III, and Bloodborne) have no time of day. There a field has an ID only
    /// once, but for some files of Dark Souls II, and until the user gives a row the ID of another.
    pub fn has_time_of_day(&self) -> bool {
        self.header().version >= GparamVersion::V5
    }

    /// The one that the GPARAM file had when it was read, for the save. In a binder that is the one of the entry, not of the
    /// binder itself.
    pub fn compression(&self) -> DcxType {
        self.origin.compression
    }

    /// The ids of the groups, in their order.
    pub fn groups(&self) -> &[u32] {
        &self.state().groups
    }

    pub fn group(&self, group: u32) -> Option<&Group> {
        self.objects.groups.get(&group).filter(|_| self.groups().contains(&group))
    }

    pub fn field(&self, field: u32) -> Option<&Field> {
        let found = self.objects.fields.get(&field)?;
        self.group(found.group)?.fields.contains(&field).then_some(found)
    }

    pub fn row(&self, row: u32) -> Option<&ValueRow> {
        self.field_of(row)?;
        Some(&self.objects.rows.get(&row)?.content)
    }

    /// The id of the field that has the row.
    pub fn field_of(&self, row: u32) -> Option<u32> {
        let field = self.objects.rows.get(&row)?.field;
        self.field(field)?.rows.contains(&row).then_some(field)
    }

    /// The rows of a field with their ids. Nothing when the field isn't there any more.
    pub fn rows(&self, field: u32) -> impl Iterator<Item = (u32, &ValueRow)> {
        let rows = self.field(field).map_or(&[][..], |field| &field.rows);
        rows.iter().map(|row| (*row, &self.objects.rows[row].content))
    }

    /// The first group with this key.
    pub fn group_by_key(&self, key: &str) -> Option<u32> {
        self.groups().iter().copied().find(|group| self.objects.groups[group].key == key)
    }

    /// The first field of a group with this key.
    pub fn field_by_key(&self, group: u32, key: &str) -> Option<u32> {
        self.group(group)?.fields.iter().copied().find(|field| self.objects.fields[field].key == key)
    }

    /// The whole file.
    pub fn to_gparam(&self) -> Gparam {
        let params = self.groups().iter().map(|group| self.objects.param(&self.objects.groups[group])).collect();
        Gparam { params, unk_param_extras: self.lists(), ..self.header().clone() }
    }

    fn lists(&self) -> Vec<UnkParamExtra> {
        self.state().file_lists.clone().unwrap_or_else(|| {
            let listed = self.groups().iter().map(|group| &self.objects.groups[group].listed);
            let lists = (0..).zip(listed).map(|(group_index, Listed { ids, unk0c })| UnkParamExtra {
                group_index,
                ids: ids.clone(),
                unk0c: *unk0c,
            });
            lists.collect()
        })
    }

    /// A copy of a group, as a file has it.
    pub fn to_param(&self, group: u32) -> Option<gparam::Param> {
        self.group(group).map(|group| self.objects.param(group))
    }

    /// A copy of a field, as a file has it.
    pub fn to_field(&self, field: u32) -> Option<gparam::Field> {
        self.field(field).map(|field| self.objects.field(field))
    }

    /// How a group or a field compares with the one that has the same key in the game's file (`GparamVanillaCompare.cs`).
    /// `None` for one that isn't there any more.
    pub fn status(&self, id: u32) -> VanillaStatus {
        let statuses = self.statuses.get_or_init(|| self.compare());
        statuses.get(&id).copied().unwrap_or(VanillaStatus::None)
    }

    /// The file as the game has it. `None` when it has none, or it can't be read.
    pub fn vanilla(&self) -> Option<&Arc<Gparam>> {
        self.origin.vanilla.as_ref()
    }

    fn compare(&self) -> HashMap<u32, VanillaStatus> {
        let mut statuses = HashMap::new();
        for id in self.groups() {
            let group = &self.objects.groups[id];
            let params = self.vanilla().map(|vanilla| &vanilla.params);
            let vanilla = params.and_then(|params| params.iter().find(|param| param.key == group.key));
            let mut is_changed = false;
            for id in &group.fields {
                let field = &self.objects.fields[id];
                let other = vanilla.and_then(|vanilla| vanilla.fields.iter().find(|other| other.key == field.key));
                let status = match other {
                    None => VanillaStatus::Added,
                    Some(other) if self.is_same(field, other) => VanillaStatus::Unchanged,
                    Some(_) => VanillaStatus::Modified,
                };
                is_changed |= status != VanillaStatus::Unchanged;
                statuses.insert(*id, status);
            }
            let status = match vanilla {
                None => VanillaStatus::Added,
                Some(vanilla) => {
                    let keys: HashSet<_> = group.fields.iter().map(|id| &self.objects.fields[id].key).collect();
                    match is_changed || vanilla.fields.iter().any(|field| !keys.contains(&field.key)) {
                        true => VanillaStatus::Modified,
                        false => VanillaStatus::Unchanged,
                    }
                }
            };
            statuses.insert(*id, status);
        }
        statuses
    }

    fn is_same(&self, field: &Field, vanilla: &gparam::Field) -> bool {
        let (_, vanilla) = ValueType::from_file(vanilla.values.clone());
        let rows = self.objects.rows_of(field);
        rows.len() == vanilla.len()
            && rows.zip(&vanilla).all(|(ours, theirs)| {
                ours.id == theirs.id && ours.time_of_day == theirs.time_of_day && ours.value.is_same(&theirs.value)
            })
    }

    pub(super) fn blocks(&self) -> &[Range<u32>] {
        self.objects.blocks()
    }

    /// Also what isn't in the file yet.
    pub(super) fn add_objects(&mut self, objects: &mut Objects) {
        self.objects.append(objects);
    }

    /// Takes them out again. No list may have them any more.
    pub(super) fn remove_objects(&mut self, objects: &mut Objects) {
        self.objects.give_back(objects);
    }

    pub(super) fn content(&self) -> u64 {
        self.content
    }

    pub(super) fn set_content(&mut self, content: u64) {
        self.content = content;
    }

    /// After a change.
    pub(super) fn next_content(&mut self) -> u64 {
        self.last_content += 1;
        self.content = self.last_content;
        self.content
    }

    /// Whether an object is there with all that it belongs to, here or in `objects`. Also one that was removed, but not one
    /// that an undone edit has taken back out of the document.
    pub(super) fn has_object(&self, objects: &Objects, id: u32) -> bool {
        self.objects.has(objects, id)
    }

    pub(super) fn begin_merge(&mut self, state: u32) {
        self.merge = Some((state, self.lists_of(self.groups_of(state).iter().copied())));
    }

    /// The lists from the beginning of the merge.
    pub(super) fn end_merge(&mut self, state: u32) -> Option<ListsBefore> {
        self.merge.take().filter(|(begun, _)| *begun == state).map(|(_, lists)| lists)
    }

    pub(super) fn shown_state(&self) -> u32 {
        self.state
    }

    fn list(&self, place: Place) -> Option<&Vec<u32>> {
        match place {
            Place::File(state) => self.objects.states.get(&state).map(|state| &state.groups),
            Place::Group(group) => self.objects.groups.get(&group).map(|group| &group.fields),
            Place::Field(field) => self.objects.fields.get(&field).map(|field| &field.rows),
        }
    }

    fn list_mut(&mut self, place: Place) -> Option<&mut Vec<u32>> {
        match place {
            Place::File(state) => self.objects.states.get_mut(&state).map(|state| &mut state.groups),
            Place::Group(group) => self.objects.groups.get_mut(&group).map(|group| &mut group.fields),
            Place::Field(field) => self.objects.fields.get_mut(&field).map(|field| &mut field.rows),
        }
    }

    /// Whether what a step puts in is there already. Another view can have put it back that had removed it.
    pub(super) fn is_there(&self, step: &Step) -> bool {
        let has = |place, object| self.list(place).is_some_and(|list| list.contains(object));
        match step {
            Step::Insert { place, object, .. } => has(*place, object),
            Step::Replace { place, old, new } => has(*place, new) && !has(*place, old),
            Step::Show { new, .. } => self.state == *new,
            _ => false,
        }
    }

    /// Makes one change and gives the one that takes it back. `None` when what was to be removed or replaced is gone.
    pub(super) fn apply(&mut self, step: &Step) -> Option<Step> {
        self.statuses.take();
        Some(match step {
            Step::Insert { place, index, object } => {
                let list = self.list_mut(*place)?;
                // C# would have it twice
                if !list.contains(object) {
                    list.insert((*index).min(list.len()), *object);
                }
                Step::Remove { place: *place, object: *object }
            }
            Step::Remove { place, object } => {
                let list = self.list_mut(*place)?;
                // Deleting begins with the last one
                let index = list.iter().rposition(|id| id == object)?;
                list.remove(index);
                Step::Insert { place: *place, index, object: *object }
            }
            Step::Replace { place, old, new } => {
                let list = self.list_mut(*place)?;
                let index = list.iter().position(|id| id == old);
                if list.contains(new) {
                    // Here, too, C# would have it twice
                    if let Some(index) = index {
                        list.remove(index);
                        return Some(Step::Insert { place: *place, index, object: *old });
                    }
                } else {
                    list[index?] = *new;
                }
                Step::Replace { place: *place, old: *new, new: *old }
            }
            Step::Id { row, id } => {
                let content = &mut self.objects.rows.get_mut(row)?.content;
                Step::Id { row: *row, id: std::mem::replace(&mut content.id, *id) }
            }
            Step::TimeOfDay { row, time } => {
                let content = &mut self.objects.rows.get_mut(row)?.content;
                Step::TimeOfDay { row: *row, time: std::mem::replace(&mut content.time_of_day, *time) }
            }
            Step::Value { row, value } => {
                let content = &mut self.objects.rows.get_mut(row)?.content;
                Step::Value { row: *row, value: std::mem::replace(&mut content.value, value.clone()) }
            }
            Step::GroupTexts { group, name, comments } => {
                let content = self.objects.groups.get_mut(group)?;
                Step::GroupTexts {
                    group: *group,
                    name: std::mem::replace(&mut content.name, name.clone()),
                    comments: std::mem::replace(&mut content.comments, comments.clone()),
                }
            }
            Step::FieldTexts { field, name, unk } => {
                let content = self.objects.fields.get_mut(field)?;
                Step::FieldTexts {
                    field: *field,
                    name: std::mem::replace(&mut content.name, name.clone()),
                    unk: std::mem::replace(&mut content.unk, *unk),
                }
            }
            Step::Header { state, unk0d, unk40, unk50 } => {
                let header = &mut self.objects.states.get_mut(state)?.header;
                Step::Header {
                    state: *state,
                    unk0d: std::mem::replace(&mut header.unk0d, *unk0d),
                    unk40: std::mem::replace(&mut header.unk40, *unk40),
                    unk50: std::mem::replace(&mut header.unk50, *unk50),
                }
            }
            Step::Lists { state } => Step::Lists { state: *state },
            // As in C#, the way back leads to what is there now, which another view may have imported
            Step::Show { old, new } => {
                let found = if self.state == *new { *old } else { self.state };
                if ![new, &found].iter().all(|state| self.objects.states.contains_key(state)) {
                    return None;
                }
                self.state = *new;
                Step::Show { old: *new, new: found }
            }
        })
    }

    /// The group whose rows a step changes, also one that isn't in the file any more.
    pub(super) fn group_of_step(&self, step: &Step) -> Option<u32> {
        let field = match (step, step.place()) {
            (_, Some(Place::Group(group))) => return Some(group),
            (_, Some(Place::Field(field))) => field,
            (Step::Id { row, .. } | Step::TimeOfDay { row, .. } | Step::Value { row, .. }, _) => {
                self.objects.rows.get(row)?.field
            }
            _ => return None,
        };
        Some(self.objects.fields.get(&field)?.group)
    }

    /// The state that a step changes something in. It doesn't have to be the one that is shown.
    pub(super) fn state_of_step(&self, step: &Step) -> Option<u32> {
        match (step, step.place()) {
            (Step::Header { state, .. } | Step::Lists { state }, _) => Some(*state),
            (_, Some(Place::File(state))) => Some(state),
            _ => Some(self.objects.groups.get(&self.group_of_step(step)?)?.state),
        }
    }

    pub(super) fn groups_of(&self, state: u32) -> &[u32] {
        self.objects.states.get(&state).map_or(&[], |state| &state.groups)
    }

    /// The rows whose content is new by a change, given the steps that take it back, and whether the change put them in.
    pub(super) fn touched_rows(&self, undo: &[Step]) -> HashMap<u32, bool> {
        let mut touched = HashMap::new();
        for step in undo {
            match step {
                Step::Id { row, .. } | Step::TimeOfDay { row, .. } | Step::Value { row, .. } => {
                    touched.entry(*row).or_insert(false);
                }
                Step::Remove { place, object } | Step::Replace { place, old: object, .. } => {
                    let fields = match place {
                        Place::File(_) => self.objects.groups.get(object).map_or(&[][..], |group| &group.fields),
                        Place::Group(_) => std::slice::from_ref(object),
                        Place::Field(_) => {
                            touched.insert(*object, true);
                            continue;
                        }
                    };
                    let rows =
                        fields.iter().filter_map(|field| self.objects.fields.get(field)).flat_map(|field| &field.rows);
                    touched.extend(rows.map(|row| (*row, true)));
                }
                _ => {}
            }
        }
        touched
    }

    /// The rows of a group with the keys of their fields, also of a group that isn't in the file any more.
    pub(super) fn rows_in(&self, group: u32) -> impl Iterator<Item = (&str, u32, &ValueRow)> {
        let fields = self.objects.groups.get(&group).map_or(&[][..], |group| &group.fields);
        fields
            .iter()
            .map(|field| &self.objects.fields[field])
            .flat_map(|field| field.rows.iter().map(|row| (field.key.as_str(), *row, &self.objects.rows[row].content)))
    }

    pub(super) fn listed(&self, group: u32) -> Option<&Listed> {
        Some(&self.objects.groups.get(&group)?.listed)
    }

    /// Gives the old one.
    pub(super) fn set_listed(&mut self, group: u32, listed: Listed) -> Option<Listed> {
        Some(std::mem::replace(&mut self.objects.groups.get_mut(&group)?.listed, listed))
    }

    /// Whether the game uses a row, going by the list of the group.
    pub(super) fn is_used(&self, row: u32) -> bool {
        self.objects.rows.get(&row).is_some_and(|row| row.is_used)
    }

    pub(super) fn id_of(&self, row: u32) -> Option<i32> {
        Some(self.objects.rows.get(&row)?.content.id)
    }

    pub(super) fn set_used(&mut self, row: u32, is_used: bool) {
        if let Some(row) = self.objects.rows.get_mut(&row) {
            row.is_used = is_used;
        }
    }

    /// Gives the old ones. Without any, the file gets one list for each group.
    pub(super) fn set_file_lists(
        &mut self,
        state: u32,
        lists: Option<Vec<UnkParamExtra>>,
    ) -> Option<Vec<UnkParamExtra>> {
        std::mem::replace(&mut self.objects.states.get_mut(&state)?.file_lists, lists)
    }
}
