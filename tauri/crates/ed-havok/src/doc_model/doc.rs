use std::any::{Any, TypeId};
use std::collections::{BTreeMap, HashMap};
use std::ops::Range;
use std::sync::Arc;

use parking_lot::Mutex;

use sb_contract::{AppError, DocId, Part, Project, Result};
use sb_edit::{DocKey, Edit, IdBlocks, IdMap, UnsavedRule};
use sb_havok::{HavokDocument, ObjectGraph, ObjectId, Record};

use super::action::States;
use super::draft::Draft;
use super::place::Place;
use super::steps::{Parts, Target};

/// An open Havok file, with an id of the project for each object.
#[derive(Debug, Clone)]
pub struct HavokDoc {
    pub id: DocId,
    document: Arc<HavokDocument>,
    ids: IdMap,
    changes: u64,
    structure: u64,
    state: u64,
    pub(super) parts: Parts,
    made: Made,
}

/// What was made out of a document, with the number of the changes or of the structure that it was made for.
#[derive(Debug, Default)]
struct Made(Mutex<HashMap<TypeId, (u64, AnyArc)>>);

type AnyArc = Arc<dyn Any + Send + Sync>;

impl Clone for Made {
    fn clone(&self) -> Self {
        Self::default()
    }
}

impl Made {
    fn known<T: Any + Send + Sync>(&self, number: u64) -> Option<Arc<T>> {
        let made = self.0.lock().get(&TypeId::of::<T>()).filter(|(made_for, _)| *made_for == number)?.1.clone();
        made.downcast().ok()
    }

    fn get<T: Any + Send + Sync>(&self, number: u64, make: impl FnOnce() -> T) -> Arc<T> {
        if let Some(made) = self.known(number) {
            return made;
        }
        // Not locked, because making it can ask for something else that is made
        let made = Arc::new(make());
        self.0.lock().insert(TypeId::of::<T>(), (number, made.clone()));
        made
    }
}

impl HavokDoc {
    pub fn document(&self) -> &HavokDocument {
        &self.document
    }

    /// Starts an edit of the document as it is now.
    pub fn draft(&self) -> Draft<'_> {
        Draft::of_state(&self.document, self.state)
    }

    /// The document as it is now, for a save or a search that runs outside of the project's lock. Cheap.
    pub fn shared(&self) -> Arc<HavokDocument> {
        self.document.clone()
    }

    /// The object with an id of the project. `None` for one of another document.
    pub fn object(&self, uid: u32) -> Option<ObjectId> {
        self.ids.index(uid).map(ObjectId)
    }

    /// The id that an object has in the project.
    ///
    /// # Panics
    /// When there is no such object.
    pub fn uid(&self, object: ObjectId) -> u32 {
        self.ids.id(object.0).expect("every object of a document has an id")
    }

    /// Goes up with every change.
    pub fn changes(&self) -> u64 {
        self.changes
    }

    /// Goes up with every change that can add objects to those that the root leads to, or take some away. While it is the
    /// same, lists of the objects are right, but not the values in them.
    pub fn structure(&self) -> u64 {
        self.structure
    }

    /// A moment in the life of the document, for [`follow`](Self::follow).
    pub fn moment(&self) -> usize {
        self.parts.moment()
    }

    /// Where something is now that was at a place in a moment before, as if it had been a reference. While it is taken out of
    /// the document it is at a place that doesn't [exist](Place::exists).
    pub fn follow(&self, place: &Place, moment: usize) -> Place {
        self.parts.follow(place, moment)
    }

    /// Something that is made out of the document and kept until objects are added or removed. There is one of each type.
    pub fn by_structure<T: Any + Send + Sync>(&self, make: impl FnOnce(&HavokDocument) -> T) -> Arc<T> {
        self.made.get(self.structure, || make(&self.document))
    }

    /// What [`by_structure`](Self::by_structure) has kept, for a task that otherwise makes it outside of the project's lock.
    pub(crate) fn known_by_structure<T: Any + Send + Sync>(&self) -> Option<Arc<T>> {
        self.made.known(self.structure)
    }

    /// Something that is made out of the document and kept until anything in it changes. There is one of each type.
    pub fn by_changes<T: Any + Send + Sync>(&self, make: impl FnOnce(&HavokDocument) -> T) -> Arc<T> {
        self.made.get(self.changes, || make(&self.document))
    }

    pub(super) fn graph(&self) -> &ObjectGraph {
        &self.document.objects
    }

    fn graph_mut(&mut self) -> &mut ObjectGraph {
        &mut Arc::make_mut(&mut self.document).objects
    }

    pub(super) fn target<'a>(&'a mut self, new: &'a mut [Record]) -> Target<'a> {
        Target { graph: &mut Arc::make_mut(&mut self.document).objects, new, parts: &mut self.parts }
    }

    /// A number for what is in the document. After an undo it is the one from before the step again, unless another step came
    /// between them.
    pub(super) fn state(&self) -> u64 {
        self.state
    }

    /// For each step that was done or undone.
    pub(super) fn changed(&mut self, is_value: bool, states: &mut States) {
        self.changes += 1;
        self.structure += u64::from(!is_value);
        // `changes` was never as high, so it is no state that was there
        let state = if self.state == states.after { states.before } else { self.changes };
        *states = States { before: self.state, after: state };
        self.state = state;
    }
}

/// The open Havok files of a project, those of the Havok Editor and those of the Behavior Editor.
#[derive(Debug, Default)]
pub struct HavokDocs {
    docs: BTreeMap<DocId, HavokDoc>,
    blocks: IdBlocks<DocId>,
}

impl Part for HavokDocs {}

impl HavokDocs {
    /// Opens a document. `Conflict` when one with this key is open already.
    pub fn open(project: &mut Project, key: DocKey, rule: UnsavedRule, document: HavokDocument) -> Result<DocId> {
        let count = u32::try_from(document.objects.len())
            .map_err(|_| AppError::unsupported("The file has too many objects"))?;
        let id = project.open_doc(key, rule)?;
        let uids = project.ids(count);
        let mut ids = IdMap::default();
        ids.add(uids.clone());
        let docs = project.parts.get_or_default::<Self>();
        docs.blocks.insert(uids, id);
        docs.docs.insert(
            id,
            HavokDoc {
                id,
                document: Arc::new(document),
                ids,
                changes: 0,
                structure: 0,
                state: 0,
                parts: Parts::default(),
                made: Made::default(),
            },
        );
        Ok(id)
    }

    /// Closes a document and drops the steps that need it. Gives it back, or `None` when it isn't open.
    pub fn close(project: &mut Project, id: DocId) -> Result<Option<HavokDoc>> {
        if !project.parts.get::<Self>().is_ok_and(|docs| docs.docs.contains_key(&id)) {
            return Ok(None);
        }
        project.close_doc(id)?;
        let docs = project.parts.get_mut::<Self>()?;
        docs.blocks.retain(|doc| *doc != id);
        Ok(docs.docs.remove(&id))
    }

    pub fn get(&self, id: DocId) -> Result<&HavokDoc> {
        self.docs.get(&id).ok_or_else(closed)
    }

    pub(super) fn get_mut(&mut self, id: DocId) -> Result<&mut HavokDoc> {
        self.docs.get_mut(&id).ok_or_else(closed)
    }

    pub fn iter(&self) -> impl ExactSizeIterator<Item = &HavokDoc> {
        self.docs.values()
    }

    /// The document of an object, by its id in the project.
    pub fn find(&self, uid: u32) -> Option<(&HavokDoc, ObjectId)> {
        let doc = self.docs.get(self.blocks.get(uid)?)?;
        Some((doc, doc.object(uid)?))
    }

    /// Adds objects behind those of a document. Nothing leads to them yet.
    pub(super) fn add_objects(&mut self, id: DocId, uids: Range<u32>, objects: Vec<Record>) -> Result<()> {
        let doc = self.docs.get_mut(&id).ok_or_else(closed)?;
        let graph = doc.graph_mut();
        for object in objects {
            graph.add(object);
        }
        doc.ids.add(uids.clone());
        self.blocks.insert(uids, id);
        Ok(())
    }
}

fn closed() -> AppError {
    AppError::not_loaded("The Havok file isn't open any more")
}
