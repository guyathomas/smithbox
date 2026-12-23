use std::collections::HashSet;

use sb_contract::{Action, ChangedIds, Changes, Description, DocId, HistoryId, Project, Result, Reveal};
use sb_edit::Edit;
use sb_fields::{FieldPath, Value};
use sb_maps::meta::MapData;

use super::lists::ChangedLists;
use super::references::Meanings;
use crate::session::{history, EntityData, MapSession, MapViews, OpenMap, Placed, EDITOR};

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
    /// Until it was done once.
    references: Option<KeptReferences>,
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
    /// The community name that a map has for an object of this name. Empty for none.
    CommunityName {
        map: String,
        object: String,
        name: String,
    },
    /// The name of an object in the groups that the user made.
    NameInGroups {
        map: String,
        old: String,
        new: String,
    },
}

/// The references of the maps have to mean the same objects afterwards as before.
struct KeptReferences {
    /// But not those to these objects.
    except: HashSet<u32>,
}

/// What a change touched.
#[derive(Default)]
struct Touched {
    docs: Vec<DocId>,
    objects: Vec<u32>,
    seen: HashSet<u32>,
}

impl MapStep {
    /// `None` without changes: then there is nothing to undo.
    pub(super) fn new(view: u32, changes: Vec<Change>, name: String) -> Option<Self> {
        let description = Description::new(name);
        let step = Self { changes, view, description, select_done: None, select_undone: None, references: None };
        (!step.changes.is_empty()).then_some(step)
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
        self.references = Some(KeptReferences { except: except.into_iter().collect() });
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
        let kept = self.references.take_if(|_| !is_undo);
        let meanings = match &kept {
            Some(_) => Some(Meanings::of(project.parts.get::<MapSession>()?, &self.changes)?),
            None => None,
        };
        let mut touched = Touched::default();
        let changes: Box<dyn Iterator<Item = &Change>> =
            if is_undo { Box::new(self.changes.iter().rev()) } else { Box::new(self.changes.iter()) };
        let result = do_all(project, changes, Vec::new(), &mut touched).and_then(|opposites| {
            let (Some(kept), Some(meanings)) = (&kept, meanings) else { return Ok(opposites) };
            let lost = meanings.lost(project.parts.get::<MapSession>()?, &kept.except);
            do_all(project, lost.iter(), opposites, &mut touched)
        });
        let mut opposites = match result {
            Ok(opposites) => opposites,
            Err(error) => {
                self.references = kept;
                return Err(error);
            }
        };
        if is_undo {
            opposites.reverse();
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
        Ok(Changes { docs: touched.docs, ids: ChangedIds::These(touched.objects), reveal })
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

/// Does changes after others, whose opposites these are, and adds their opposites. When one fails, all are undone.
fn do_all<'a>(
    project: &mut Project,
    changes: impl Iterator<Item = &'a Change>,
    mut opposites: Vec<Change>,
    touched: &mut Touched,
) -> Result<Vec<Change>> {
    for change in changes {
        match change.clone().run(project, touched) {
            Ok(opposite) => opposites.push(opposite),
            Err(error) => {
                for opposite in opposites.into_iter().rev() {
                    if let Err(error) = opposite.run(project, touched) {
                        tracing::error!("A failed edit of a map couldn't be taken back: {error}");
                    }
                }
                return Err(error);
            }
        }
    }
    Ok(opposites)
}

impl Change {
    fn run(self, project: &mut Project, touched: &mut Touched) -> Result<Self> {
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
            // The lists of a project can still be loading. Its names are nothing that a step could fail for
            Self::CommunityName { map, object, name } => {
                let mut old = name.clone();
                if let Ok(data) = project.parts.get_mut::<MapData>() {
                    data.object_names.get(&map, &object).unwrap_or_default().clone_into(&mut old);
                    data.object_names.set(&map, &object, &name);
                    project.parts.get_or_default::<ChangedLists>().object_names.insert(map.clone(), object.clone());
                }
                Self::CommunityName { map, object, name: old }
            }
            Self::NameInGroups { map, old, new } => {
                if let Ok(data) = project.parts.get_mut::<MapData>() {
                    if data.groups.rename_object(&map, &old, &new) {
                        project.parts.get_or_default::<ChangedLists>().groups = true;
                    }
                }
                Self::NameInGroups { map, old: new, new: old }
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

    fn join(&mut self, other: Self) {
        self.docs.extend(other.docs.into_iter().filter(|doc| !self.docs.contains(doc)).collect::<Vec<_>>());
        self.objects.extend(other.objects.into_iter().filter(|object| self.seen.insert(*object)));
    }
}
