use std::any::{Any, TypeId};
use std::borrow::Cow;
use std::collections::HashMap;
use std::fmt;
use std::sync::Arc;

use parking_lot::Mutex;
use sb_contract::{AppError, ChangedIds, Changes, DocId, Project, Result};
use sb_fields::{FieldPath, Object, Value};
use sb_maps::read::{MapEntry, MapFile, MapInfo};
use sb_project::vfs::VfsPath;

use super::entity::{Entity, EntityData, Node};
use super::nested;
use super::{EntityKind, FileKind, NewNode};
use crate::companion::Fingerprint;

#[derive(Debug, Default, Clone, Copy)]
pub(super) struct SavedMap {
    pub bytes: Fingerprint,
    /// Removing a project file is an edit even if an identical game copy becomes visible.
    pub in_project: bool,
}

/// A map that is open (`MapContainer`): its objects, and what its MSB has beside them.
///
/// Reading needs a shared lock of the project. An action changes it with [`MapSession::edit`](super::MapSession::edit).
#[derive(Debug, Clone)]
pub struct OpenMap {
    pub(super) id: DocId,
    pub(super) info: MapInfo,
    pub(super) view: u32,
    /// The MSB without its objects: routes, layers and what only the game reads.
    pub(super) rest: Arc<MapFile>,
    /// The packed MSB last loaded or successfully written. Undo snapshots share this value.
    pub(super) saved: Arc<Mutex<SavedMap>>,
    pub(super) entities: HashMap<u32, Entity>,
    /// In the order they are saved.
    pub(super) objects: Vec<u32>,
    pub(super) models: Vec<u32>,
    pub(super) root: u32,
    pub(super) offset: u32,
    pub(super) files: Vec<OpenFile>,
    pub(super) changes: u64,
    pub(super) derived: Derived,
}

/// What was worked out from a map, by type. A copy of the map starts anew.
#[derive(Default)]
pub(super) struct Derived(Mutex<HashMap<TypeId, Known>>);

#[derive(Clone)]
struct Known {
    /// The number of changes that the map had then.
    changes: u64,
    value: Arc<dyn Any + Send + Sync>,
}

impl Clone for Derived {
    fn clone(&self) -> Self {
        Self::default()
    }
}

impl fmt::Debug for Derived {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "Derived({})", self.0.lock().len())
    }
}

/// A file beside the MSB, which is a document of its own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenFile {
    pub doc: DocId,
    pub kind: FileKind,
    pub path: VfsPath,
    /// The object that its objects are under. `None` when the map has no objects for it.
    pub node: Option<u32>,
}

/// An object to add, with those under it.
#[derive(Debug, Clone)]
pub struct NewEntity {
    pub kind: EntityKind,
    pub data: EntityData,
    pub children: Vec<NewEntity>,
}

/// Where an object is in its map, as it is taken out and put in.
#[derive(Debug, Clone, PartialEq)]
pub struct Placed {
    pub id: u32,
    /// The index in [`OpenMap::objects`] when it and all others with it are there.
    pub index: usize,
    pub parent: u32,
    /// The index among the children of its parent when all others with it are there.
    pub child_index: usize,
    pub kind: EntityKind,
    pub data: EntityData,
}

fn gone() -> AppError {
    AppError::not_found("The object isn't in the map any more")
}

impl OpenMap {
    /// Takes the objects out of a map file. The parts, regions, events and part poses follow each other in this order.
    pub(super) fn new(project: &Project, id: DocId, info: MapInfo, view: u32, mut file: MapFile, offset: Node) -> Self {
        let entries = file.take_entries();
        let (root, offset_id) = (project.new_id(), project.new_id());
        let name = info.name.clone();
        let mut map = Self {
            id,
            info,
            view,
            rest: Arc::new(file),
            saved: Arc::default(),
            entities: HashMap::new(),
            objects: Vec::new(),
            models: Vec::new(),
            root,
            offset: offset_id,
            files: Vec::new(),
            changes: 0,
            derived: Derived::default(),
        };
        map.add_node(root, None, EntityKind::MapRoot, Node { name: name.clone(), ..Node::default() });
        map.add_node(offset_id, Some(root), EntityKind::Editor, Node { name, ..offset });
        for model in entries.models {
            let id = project.new_id();
            map.models.push(id);
            let data = EntityData::Entry(model);
            let model = Entity { kind: EntityKind::Models, data, parent: None, children: Vec::new(), file: None };
            map.entities.insert(id, model);
        }
        let lists = [
            (EntityKind::Part, entries.parts),
            (EntityKind::Region, entries.regions),
            (EntityKind::Event, entries.events),
            (EntityKind::PartPose, entries.part_poses),
        ];
        for (kind, entries) in lists {
            for entry in entries {
                let new = NewEntity { kind, data: EntityData::Entry(entry), children: Vec::new() };
                map.add(project, root, new);
            }
        }
        map
    }

    fn add_node(&mut self, id: u32, parent: Option<u32>, kind: EntityKind, node: Node) {
        let data = EntityData::Object(Arc::new(node));
        self.link(id, parent, Entity { kind, data, parent, children: Vec::new(), file: None });
    }

    pub(super) fn link(&mut self, id: u32, parent: Option<u32>, entity: Entity) {
        if let Some(parent) = parent.and_then(|parent| self.entities.get_mut(&parent)) {
            parent.children.push(id);
        }
        self.entities.insert(id, entity);
    }

    /// Adds an object and those under it at the end of the lists. For loading only.
    pub(super) fn add(&mut self, project: &Project, parent: u32, new: NewEntity) -> u32 {
        let id = project.new_id();
        self.objects.push(id);
        let entity = Entity { kind: new.kind, data: new.data, parent: Some(parent), children: Vec::new(), file: None };
        self.link(id, Some(parent), entity);
        for child in new.children {
            self.add(project, id, child);
        }
        id
    }

    /// Adds the node of a file with the objects under it. Only a nav mesh file is an object itself.
    pub(super) fn add_file_node(&mut self, project: &Project, parent: u32, file: DocId, node: NewNode) -> u32 {
        let id = project.new_id();
        if node.kind != EntityKind::Editor {
            self.objects.push(id);
        }
        let entity =
            Entity { kind: node.kind, data: node.data, parent: Some(parent), children: Vec::new(), file: Some(file) };
        self.link(id, Some(parent), entity);
        for child in node.children {
            self.add(project, id, child);
        }
        self.changes += 1;
        id
    }

    /// An object and everything under it.
    pub fn below(&self, id: u32) -> Vec<u32> {
        let mut found = vec![id];
        let mut next = 0;
        while let Some(entity) = found.get(next).and_then(|id| self.entities.get(id)) {
            found.extend(&entity.children);
            next += 1;
        }
        found
    }

    /// The document of its MSB, which also stands for the map as a whole.
    pub fn id(&self) -> DocId {
        self.id
    }

    pub fn info(&self) -> &MapInfo {
        &self.info
    }

    /// `m10_00_00_00`
    pub fn name(&self) -> &str {
        &self.info.name
    }

    /// The view that has it open. A map is open in one view at a time.
    pub fn view(&self) -> u32 {
        self.view
    }

    /// The MSB without its models, parts, regions, events and (Dark Souls II and III) part poses.
    pub fn rest(&self) -> &Arc<MapFile> {
        &self.rest
    }

    /// Goes up with every change to an object.
    pub fn changes(&self) -> u64 {
        self.changes
    }

    /// Something that takes long to work out from the objects, such as who refers to whom. It is made again after a change
    /// to any object, when somebody asks for it. There is one of each type, so `T` has to be a type that nobody else uses
    /// for something else: not a plain `HashMap`.
    pub fn derived<T: Any + Send + Sync>(&self, make: impl FnOnce(&Self) -> T) -> Arc<T> {
        let known = self.derived.0.lock().get(&TypeId::of::<T>()).cloned();
        let known = known.filter(|known| known.changes == self.changes);
        if let Some(known) = known.and_then(|known| known.value.downcast().ok()) {
            return known;
        }
        // Without the lock, as it may ask for others
        let made = Arc::new(make(self));
        self.derived.0.lock().insert(TypeId::of::<T>(), Known { changes: self.changes, value: made.clone() });
        made
    }

    /// The files beside the MSB, in the order they were opened.
    pub fn files(&self) -> &[OpenFile] {
        &self.files
    }

    /// The documents of its MSB and of the files beside it.
    pub fn docs(&self) -> impl Iterator<Item = DocId> + '_ {
        [self.id].into_iter().chain(self.files.iter().map(|file| file.doc))
    }

    /// The object that parts, regions, events and nodes are under.
    pub fn root(&self) -> u32 {
        self.root
    }

    /// The node with the map's offset, which the objects of other files are under (`MapOffsetNode`).
    pub fn offset(&self) -> u32 {
        self.offset
    }

    /// Everything but nodes and models, in the order it is saved (`Objects`).
    pub fn objects(&self) -> &[u32] {
        &self.objects
    }

    /// The models that the file had. They have no place in the map.
    pub fn models(&self) -> &[u32] {
        &self.models
    }

    pub fn entity(&self, id: u32) -> Result<&Entity> {
        self.entities.get(&id).ok_or_else(gone)
    }

    /// The objects of one kind in their order.
    pub fn of_kind(&self, kind: EntityKind) -> impl Iterator<Item = (u32, &Entity)> {
        self.objects
            .iter()
            .filter_map(move |id| Some((*id, self.entities.get(id)?)))
            .filter(move |(_, e)| e.kind == kind)
    }

    /// The parts, regions and events in their order, as the entries they are.
    pub fn entries(&self) -> impl Iterator<Item = (u32, EntityKind, &dyn MapEntry)> {
        self.objects.iter().filter_map(|id| {
            let entity = self.entities.get(id)?;
            Some((*id, entity.kind, entity.entry()?))
        })
    }

    /// What has the fields of an object: those of a nav mesh are inside those of its file. `None` for the node of a file,
    /// and for the rows of Dark Souls II.
    pub fn fields(&self, id: u32) -> Option<&dyn Object> {
        match &self.entities.get(&id)?.data {
            EntityData::Inside { of, path } => nested::find(self.entities.get(of)?.data.own()?, path),
            data => data.own(),
        }
    }

    /// The value of a field, such as `EntityGroupIDs[3]`.
    pub fn value(&self, id: u32, path: &str) -> Result<Value> {
        let fields = self.fields(self.entity(id).map(|_| id)?).ok_or_else(no_fields)?;
        Ok(path.parse::<FieldPath>()?.get(fields)?)
    }

    /// The name in the file. Empty when it has none. The rows of Dark Souls II have theirs in their param.
    pub fn name_of(&self, id: u32) -> Cow<'_, str> {
        let Some(entity) = self.entities.get(&id) else { return Cow::Borrowed("") };
        match &entity.data {
            EntityData::Entry(entry) => Cow::Borrowed(entry.name()),
            EntityData::File(name) => Cow::Borrowed(name),
            _ => match self.value(id, "Name") {
                Ok(Value::String(name)) => Cow::Owned(name),
                _ => Cow::Borrowed(""),
            },
        }
    }

    /// The document that an object is saved in. The rows of Dark Souls II are also in that of their param.
    pub fn doc_of(&self, id: u32) -> Result<DocId> {
        let entity = self.entity(id)?;
        if entity.kind.is_msb() {
            return Ok(self.id);
        }
        let mut next = Some(entity);
        while let Some(entity) = next {
            if let Some(file) = entity.file {
                return Ok(file);
            }
            next = entity.parent.and_then(|parent| self.entities.get(&parent));
        }
        Ok(self.id)
    }

    /// The changes of an action that touched these objects, for as long as they are in the map.
    pub fn changes_of(&self, ids: &[u32]) -> Result<Changes> {
        let mut docs = Vec::new();
        for id in ids {
            let doc = self.doc_of(*id)?;
            if !docs.contains(&doc) {
                docs.push(doc);
            }
        }
        Ok(Changes { docs, ids: ChangedIds::These(ids.to_vec()), reveal: None })
    }

    /// The index of an object in [`objects`](Self::objects).
    pub fn index_of(&self, id: u32) -> Result<usize> {
        self.objects.iter().position(|other| *other == id).ok_or_else(gone)
    }

    /// The index of an object among the children of its parent.
    pub fn child_index(&self, id: u32) -> Result<usize> {
        let parent = self.entity(id)?.parent.and_then(|parent| self.entities.get(&parent));
        parent.and_then(|parent| parent.children.iter().position(|child| *child == id)).ok_or_else(gone)
    }

    /// Everything about the objects, to compare two states in a test.
    pub fn state(&self) -> impl PartialEq + std::fmt::Debug {
        let mut entities: Vec<_> = self.entities.iter().map(|(id, entity)| (*id, entity.clone())).collect();
        entities.sort_unstable_by_key(|(id, _)| *id);
        (self.objects.clone(), self.models.clone(), entities)
    }
}

pub(super) fn no_fields() -> AppError {
    AppError::invalid("The object has no fields of its own")
}
