use std::collections::HashSet;

use sb_contract::{Action, ChangedIds, Changes, Description, DocId, HistoryId, Project, Result, Reveal};
use sb_edit::Edit;
use sb_fields::{FieldPath, Value};
use sb_io::{Matrix4x4, Vector3};

use super::light_atlas::AtlasParts;
use super::lists::ListChange;
use super::meanings::Meanings;
use super::rows::{self, Insertion, RowValue};
use super::transforms;
use crate::session::{history, EntityData, MapSession, MapViews, NewValue, OpenMap, Placed, EDITOR};

/// One undoable edit of the open maps. The functions of [`actions`](super) make it, and [`run`](Self::run) does it.
/// Make it right before: it keeps what the maps hold now.
pub struct MapStep {
    /// To do it, or once it is done, to undo it.
    changes: Vec<Change>,
    view: u32,
    description: Description,
    /// The objects that are selected after doing it. `None` leaves the selection.
    select_done: Option<Vec<u32>>,
    select_undone: Option<Vec<u32>>,
    /// Until it was done once. Then what follows is among the changes.
    follow: Option<Follow>,
}

/// What follows from the changes of a step, beside the entries in the light atlases. It is worked out once they are
/// done.
#[derive(Default)]
struct Follow {
    /// The references of the maps have to mean the same objects afterwards as before, but not those to these objects.
    references: Option<HashSet<u32>>,
    placements: Vec<Placement>,
}

/// Where objects go that came into another map, or that are new.
#[derive(Debug, Clone)]
pub(super) enum Placement {
    /// They stay where they were in the world. Each comes with the world matrix that its parents had.
    InWorld(Vec<(u32, Matrix4x4)>),
    /// The middle of their positions comes to a point in the world, and they stay as they are to each other.
    Around { objects: Vec<u32>, point: Vector3 },
    /// One goes to a point in the world.
    At { object: u32, point: Vector3 },
}

/// Something that changes and can be put back: doing it gives its opposite.
#[derive(Debug, Clone)]
pub(super) enum Change {
    Set {
        object: u32,
        path: FieldPath,
        value: Value,
    },
    AddItem {
        object: u32,
        path: FieldPath,
        index: usize,
        value: Option<Value>,
    },
    RemoveItem {
        object: u32,
        path: FieldPath,
        index: usize,
    },
    Replace {
        object: u32,
        data: EntityData,
    },
    Insert {
        map: DocId,
        objects: Vec<Placed>,
    },
    Remove {
        map: DocId,
        objects: Vec<u32>,
    },
    Order {
        map: DocId,
        order: Vec<u32>,
    },
    /// Of a row that an object shows.
    Row {
        object: u32,
        row: u32,
        value: RowValue,
    },
    /// Rows in a param, each after those before it.
    InsertRows {
        doc: DocId,
        rows: Vec<Insertion>,
    },
    RemoveRows {
        doc: DocId,
        rows: Vec<u32>,
    },
    /// In what the project keeps about a map.
    List {
        map: String,
        change: ListChange,
    },
}

impl From<NewValue> for Change {
    fn from(NewValue { object, path, value }: NewValue) -> Self {
        Self::Set { object, path, value }
    }
}

/// What a change touched.
#[derive(Default)]
struct Touched {
    docs: Vec<DocId>,
    objects: Vec<u32>,
    /// Of params.
    rows: Vec<u32>,
    seen: HashSet<u32>,
}

impl MapStep {
    /// `None` without changes: then there is nothing to undo.
    pub(super) fn new(view: u32, changes: Vec<Change>, name: String) -> Option<Self> {
        let description = Description::new(name);
        let follow = Some(Follow::default());
        let step = Self { changes, view, description, select_done: None, select_undone: None, follow };
        (!step.changes.is_empty()).then_some(step)
    }

    /// Does more changes after those it has.
    pub(super) fn with_more(mut self, changes: impl IntoIterator<Item = Change>) -> Self {
        self.changes.extend(changes);
        self
    }

    /// Selects these objects after doing it, and those after undoing it.
    pub(super) fn selecting(mut self, done: Vec<u32>, undone: Vec<u32>) -> Self {
        self.select_done = Some(done);
        self.selecting_undone(undone)
    }

    pub(super) fn selecting_undone(mut self, undone: Vec<u32>) -> Self {
        self.select_undone = Some(undone);
        self
    }

    /// Gives a reference another name or number if it would mean another object afterwards, or none. This is how
    /// references follow a new name. Those to the objects in `except` stay as they are.
    pub(super) fn keeping_references(mut self, except: impl IntoIterator<Item = u32>) -> Self {
        if let Some(follow) = &mut self.follow {
            follow.references = Some(except.into_iter().collect());
        }
        self
    }

    /// Puts objects in their places at the end.
    pub(super) fn placing(mut self, placement: Placement) -> Self {
        if let Some(follow) = &mut self.follow {
            follow.placements.push(placement);
        }
        self
    }

    /// Leaves the selection as it is, but for objects that are gone. For tools that work beside the user.
    #[must_use]
    pub fn without_selection(mut self) -> Self {
        self.select_done = None;
        self.select_undone = None;
        self
    }

    /// How the history calls it instead.
    #[must_use]
    pub fn described(mut self, description: Description) -> Self {
        self.description = description;
        self
    }

    /// The history it belongs in: that of the view with the objects it was made for.
    pub fn history(&self) -> HistoryId {
        history(self.view)
    }

    /// Does it as a step of its [`history`](Self::history), or as a part of the group that runs.
    pub fn run(self, project: &mut Project) -> Result<Changes> {
        project.execute(self.history(), Box::new(self))
    }

    /// Does all changes, last one first when they are undone, and keeps their opposites in the same places. After an
    /// error everything is as before.
    fn swap(&mut self, project: &mut Project, is_undo: bool) -> Result<Changes> {
        let follow = self.follow.as_ref().filter(|_| !is_undo);
        let mut doing =
            Doing { project, opposites: Vec::with_capacity(self.changes.len()), touched: Touched::default() };
        let result = match follow {
            Some(follow) => doing.do_first(&self.changes, follow),
            None if is_undo => doing.do_all(self.changes.iter().rev()),
            None => doing.do_all(&self.changes),
        };
        if let Err(error) = result {
            doing.take_back();
            return Err(error);
        }
        let Doing { project, mut opposites, touched } = doing;
        if is_undo {
            opposites.reverse();
        } else {
            self.follow = None;
        }
        self.changes = opposites;

        let session = project.parts.get::<MapSession>()?;
        let gone: Vec<_> = touched.objects.iter().copied().filter(|id| session.map_of(*id).is_err()).collect();
        if !gone.is_empty() {
            MapViews::deselect(project, &gone);
        }
        let selected = if is_undo { &self.select_undone } else { &self.select_done };
        let reveal =
            selected.as_ref().map(|objects| Reveal { editor: EDITOR, view: self.view, objects: objects.clone() });
        let ids = [touched.objects, touched.rows].concat();
        Ok(Changes { docs: touched.docs, ids: ChangedIds::These(ids), reveal })
    }
}

impl Action for MapStep {
    fn apply(&mut self, project: &mut Project, _redo: bool) -> Result<Changes> {
        self.swap(project, false)
    }

    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        self.swap(project, true)
    }

    fn describe(&self) -> Description {
        self.description.clone()
    }
}

/// Changes that are done one after the other, until one fails.
struct Doing<'a> {
    project: &'a mut Project,
    /// Of those that were done.
    opposites: Vec<Change>,
    touched: Touched,
}

impl Doing<'_> {
    fn do_all<'c>(&mut self, changes: impl IntoIterator<Item = &'c Change>) -> Result<()> {
        for change in changes {
            // What an object in params gets is among their rows
            match self.of_rows(change)? {
                Some(changes) => changes.into_iter().try_for_each(|change| self.do_one(change))?,
                None => self.do_one(change.clone())?,
            }
        }
        Ok(())
    }

    fn do_one(&mut self, change: Change) -> Result<()> {
        let opposite = change.run(self.project, &mut self.touched)?;
        self.opposites.push(opposite);
        Ok(())
    }

    fn of_rows(&self, change: &Change) -> Result<Option<Vec<Change>>> {
        let Change::Set { object, .. } = change else { return Ok(None) };
        let session = self.project.parts.get::<MapSession>()?;
        rows::expanded(self.project, session.entity(*object)?.data(), change)
    }

    /// With what follows from the changes.
    fn do_first(&mut self, changes: &[Change], follow: &Follow) -> Result<()> {
        let session = self.project.parts.get::<MapSession>()?;
        let meanings = follow.references.as_ref().map(|_| Meanings::of(session, changes)).transpose()?;
        let parts = AtlasParts::of(session, changes);
        self.do_all(changes)?;
        if let (Some(meanings), Some(except)) = (meanings, &follow.references) {
            let lost = meanings.lost(self.project.parts.get()?, except)?;
            self.do_all(&lost)?;
        }
        if let Some(parts) = parts {
            let entries = parts.changes(self.project)?;
            self.do_all(&entries)?;
        }
        for placement in &follow.placements {
            let values = transforms::placed(self.project, placement)?;
            self.do_all(&values.into_iter().map(Change::from).collect::<Vec<_>>())?;
        }
        Ok(())
    }

    fn take_back(self) {
        let mut touched = self.touched;
        for opposite in self.opposites.into_iter().rev() {
            if let Err(error) = opposite.run(self.project, &mut touched) {
                tracing::error!("A failed edit of a map couldn't be taken back: {error}");
            }
        }
    }
}

impl Change {
    fn run(self, project: &mut Project, touched: &mut Touched) -> Result<Self> {
        if let Self::Set { object, path, value: Value::String(name) } = &self {
            if matches!(path.steps(), [sb_fields::Step::Field(field)] if field == "Name") {
                super::ChangedLists::check_rename(project, *object, name)?;
            }
        }
        let session = project.parts.get_mut::<MapSession>()?;
        Ok(match self {
            Self::Set { object, path, value } => {
                let mut edit = session.edit_map_of(object)?;
                let old = edit.set(object, &path, value)?;
                touched.add(edit.map(), &[object])?;
                Self::Set { object, path, value: old }
            }
            Self::AddItem { object, path, index, value } => {
                let mut edit = session.edit_map_of(object)?;
                edit.insert_item(object, &path, index, value)?;
                touched.add(edit.map(), &[object])?;
                Self::RemoveItem { object, path, index }
            }
            Self::RemoveItem { object, path, index } => {
                let mut edit = session.edit_map_of(object)?;
                let old = edit.remove_item(object, &path, index)?;
                touched.add(edit.map(), &[object])?;
                Self::AddItem { object, path, index, value: Some(old) }
            }
            Self::Replace { object, data } => {
                let mut edit = session.edit_map_of(object)?;
                let old = edit.replace(object, data)?;
                touched.add(edit.map(), &[object])?;
                Self::Replace { object, data: old }
            }
            Self::Insert { map, objects } => {
                let ids: Vec<_> = objects.iter().map(|object| object.id).collect();
                let mut edit = session.edit(map)?;
                edit.insert(objects)?;
                touched.add(edit.map(), &ids)?;
                Self::Remove { map, objects: ids }
            }
            Self::Remove { map, objects } => {
                let mut edit = session.edit(map)?;
                let all: Vec<_> = objects.iter().flat_map(|object| edit.map().below(*object)).collect();
                let mut removed = Touched::default();
                removed.add(edit.map(), &all)?;
                let objects = edit.remove(&objects)?;
                touched.join(removed);
                Self::Insert { map, objects }
            }
            Self::Order { map, order } => {
                let old = session.edit(map)?.reorder(order.clone())?;
                let moved = old.iter().zip(&order).filter(|(old, new)| old != new).map(|(old, _)| *old);
                touched.add(session.map(map)?, &moved.collect::<Vec<_>>())?;
                Self::Order { map, order: old }
            }
            Self::Row { object, row, value } => {
                session.map_of(object)?;
                let (doc, old) = rows::set(project, row, value)?;
                touched.add(project.parts.get::<MapSession>()?.map_of(object)?, &[object])?;
                touched.add_rows(doc, [row]);
                Self::Row { object, row, value: old }
            }
            Self::InsertRows { doc, rows } => {
                rows::insert(project, doc, &rows)?;
                let rows: Vec<_> = rows.into_iter().map(|(_, row, _)| row).collect();
                touched.add_rows(doc, rows.iter().copied());
                Self::RemoveRows { doc, rows }
            }
            Self::RemoveRows { doc, rows } => {
                let removed = rows::remove(project, doc, &rows)?;
                touched.add_rows(doc, rows);
                Self::InsertRows { doc, rows: removed }
            }
            Self::List { map, change } => {
                if let ListChange::CommunityName { owner: Some(id), .. } = &change {
                    touched.add(session.map_of(*id)?, &[*id])?;
                }
                // A group can be edited without changing any object. Charge the pending JSON to
                // its owning map so save, close and undo include the change.
                if matches!(change, ListChange::SetGroups(_)) {
                    let owner = session.find(&map).ok_or_else(|| sb_contract::AppError::invalid("Map is closed"))?;
                    if !touched.docs.contains(&owner.id()) {
                        touched.docs.push(owner.id())
                    }
                }
                let change = change.run(project, &map)?;
                Self::List { map, change }
            }
        })
    }
}

impl Touched {
    fn add(&mut self, map: &OpenMap, objects: &[u32]) -> Result<()> {
        for object in objects {
            let doc = map.doc_of(*object)?;
            if !self.docs.contains(&doc) {
                self.docs.push(doc);
            }
            if self.seen.insert(*object) {
                self.objects.push(*object);
            }
        }
        Ok(())
    }

    fn add_rows(&mut self, doc: DocId, rows: impl IntoIterator<Item = u32>) {
        if !self.docs.contains(&doc) {
            self.docs.push(doc);
        }
        self.rows.extend(rows.into_iter().filter(|row| self.seen.insert(*row)));
    }

    fn join(&mut self, other: Self) {
        self.docs.extend(other.docs.into_iter().filter(|doc| !self.docs.contains(doc)).collect::<Vec<_>>());
        self.objects.extend(other.objects.into_iter().filter(|object| self.seen.insert(*object)));
    }
}
