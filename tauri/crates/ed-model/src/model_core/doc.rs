//! One open model.

use std::collections::HashMap;
use std::ops::Range;
use std::sync::{Arc, Weak};

use parking_lot::Mutex;
use sb_assets::flver::flver2::{Flver2, Material, Mesh, SkeletonSet};
use sb_assets::flver::{Dummy, Node};
use sb_containers::DcxType;
use sb_contract::{AppError, DocId, Result};
use sb_fields::Object;
use sb_havok::HavokDocument;
use sb_io::{Matrix4x4, Quaternion};
use sb_mapfiles::acb::Acb;
use sb_mapfiles::clm2::Clm2;
use sb_mapfiles::edge::Edge;
use sb_mapfiles::grass::Grass;
use sb_mapfiles::hkxpwv::Hkxpwv;

use super::flver0::{Flver0Origin, ModelFile};
use super::reading::{FileRead, ModelFiles};
use super::ObjectKind;

/// A model with the files beside it. Every object has an id of the project that stays with it, wherever it moves in its
/// list and also when it is removed and comes back.
///
/// The model and each file are shared with whoever took a copy, such as a save. Changing one then copies it first.
#[derive(Debug)]
pub struct ModelDoc {
    pub id: DocId,
    /// Its file, by the id in the bank.
    pub container: u32,
    /// Its name in the file.
    pub name: String,
    flver: Arc<Flver2>,
    /// The exact model revision read or last written. A weak reference
    /// lets Arc::make_mut invalidate it without keeping an old FLVER alive.
    pub(super) stored_flver: StoredFlver,
    /// What only Demon's Souls keeps in a model.
    pub(super) origin: Option<Arc<Flver0Origin>>,
    pub(super) compression: DcxType,
    /// The name of the model in its binder.
    pub(super) file: Option<String>,
    ids: Ids,
    places: HashMap<u32, (ObjectKind, usize)>,
    pub(super) clm2: Option<Sidecar<Clm2>>,
    pub(super) hkxpwv: Option<Sidecar<Hkxpwv>>,
    pub(super) edge: Option<Sidecar<Edge>>,
    pub(super) grass: Option<Sidecar<Grass>>,
    pub(super) acb: Option<Sidecar<Acb>>,
    collision: Option<(u32, Collision)>,
    pub(crate) collision_files: Option<Arc<crate::collision::files::Files>>,
    /// `None` until a view shows the model.
    pub(super) edge_placements: Option<Vec<EdgePlacement>>,
    /// The one of [`edge_placements`](Self::edge_placements) that is shown.
    pub edge_placement: usize,
    /// Turns the model in the viewport. It is never saved. In C# it belongs to the view (`ModelDisplayRotationTool.cs`), which
    /// gives it to every model that it shows.
    pub display_rotation: Quaternion,
    mesh_sources: MeshSources,
}

/// The place each mesh has in the stored file, which the viewport draws it from. A copy has that of the mesh it was copied
/// from, a new mesh none. A save changes them as soon as the file is written, because the model can still stay unsaved when
/// another file of it failed. A model that is replaced gets new ones, which a save of the one before doesn't have.
pub(super) type MeshSources = Arc<Mutex<HashMap<u32, usize>>>;
pub(super) type StoredFlver = Arc<Mutex<Weak<Flver2>>>;

/// The ids of the objects, in the order of the lists of the model.
#[derive(Debug, Clone, Default)]
struct Ids {
    materials: Vec<u32>,
    nodes: Vec<u32>,
    dummies: Vec<u32>,
    meshes: Vec<u32>,
    skeletons: Option<u32>,
}

impl Ids {
    fn new(flver: &Flver2, ids: &mut Range<u32>) -> Self {
        let mut take = |count: usize| ids.by_ref().take(count).collect::<Vec<_>>();
        Self {
            materials: take(flver.materials.len()),
            nodes: take(flver.nodes.len()),
            dummies: take(flver.dummies.len()),
            meshes: take(flver.meshes.len()),
            skeletons: flver.skeletons.as_ref().and_then(|_| ids.next()),
        }
    }
}

/// How many ids a model needs, with those of the files beside it.
pub(super) fn object_count(flver: &Flver2) -> usize {
    const SKELETONS_AND_FILES: usize = 7;
    flver.materials.len() + flver.nodes.len() + flver.dummies.len() + flver.meshes.len() + SKELETONS_AND_FILES
}

/// A file that goes with a model.
#[derive(Debug, Clone)]
pub struct Sidecar<T> {
    pub object: u32,
    pub data: Arc<T>,
    /// The same data as long as it is that of the file. `None` for one that isn't in it. A save sets it, for the document
    /// too, as soon as the file is written, because the model can still stay unsaved when another file of it failed.
    pub(super) stored: Arc<Mutex<Option<Arc<T>>>>,
    pub(super) compression: DcxType,
    /// Its name in the binder, in lower case. `None` for one of a map, which isn't saved with the model, and for one that was
    /// made here.
    file: Option<String>,
    /// For one that was made here.
    added: Option<NewName>,
}

/// The name of a file that was made here, once a save has put it in the binder. It is known even when the model stays
/// unsaved because another file failed: the next save must not add it again.
type NewName = Arc<Mutex<Option<String>>>;

/// The collision of an object or asset.
#[derive(Debug, Clone)]
pub struct Collision {
    pub name: String,
    /// The binder beside the model's own that has it, without folder and extension.
    pub binder: Option<String>,
    /// `None` when it can't be read.
    pub document: Option<Arc<HavokDocument>>,
    pub(crate) digest: [u8; 32],
}

/// How a map places a map piece and the collision that has its EDGE file.
#[derive(Debug, Clone, PartialEq)]
pub struct EdgePlacement {
    pub map_piece: String,
    pub collision: String,
    /// From the space of the EDGE file to that of the model.
    pub to_model: Matrix4x4,
}

/// An object taken out of its model, or one to put in.
#[derive(Debug, Clone)]
pub enum ModelObject {
    Clm2(Sidecar<Clm2>),
    Hkxpwv(Sidecar<Hkxpwv>),
    Edge(Sidecar<Edge>),
    Grass(Sidecar<Grass>),
    Acb(Sidecar<Acb>),
    Collision(Collision),
    Material(Material),
    Node(Node),
    Dummy(Dummy),
    Mesh(Box<Mesh>),
    Skeletons(SkeletonSet),
}

impl ModelObject {
    pub fn kind(&self) -> ObjectKind {
        match self {
            Self::Clm2(_) => ObjectKind::Clm2,
            Self::Hkxpwv(_) => ObjectKind::Hkxpwv,
            Self::Edge(_) => ObjectKind::Edge,
            Self::Grass(_) => ObjectKind::Grass,
            Self::Acb(_) => ObjectKind::Acb,
            Self::Collision(_) => ObjectKind::Collision,
            Self::Material(_) => ObjectKind::Material,
            Self::Node(_) => ObjectKind::Node,
            Self::Dummy(_) => ObjectKind::Dummy,
            Self::Mesh(_) => ObjectKind::Mesh,
            Self::Skeletons(_) => ObjectKind::Skeletons,
        }
    }
}

impl<T> Sidecar<T> {
    fn new(ids: &mut Range<u32>, file: Option<FileRead<T>>) -> Option<Self> {
        let FileRead { data, compression, file } = file?;
        let data = Arc::new(data);
        let stored = Arc::new(Mutex::new(Some(data.clone())));
        Some(Self { object: ids.next()?, stored, data, compression, file, added: None })
    }

    /// One that is made here. A save puts it in the binder (`SetCreatedEdgeFile`, `SetCreatedGrassFile`), if the file can have
    /// one: see `can_have_edge` and `can_have_grass`. [`ModelDoc::insert`] gives it its id.
    ///
    /// Undoing that must leave it in the model once it isn't [`is_new`](Self::is_new) anymore, as `ModelGrassEditAction.cs` and
    /// `ModelEdgeEditAction.cs` do: a save doesn't take a file out of a binder.
    pub fn created(data: T) -> Self {
        Self {
            object: 0,
            data: Arc::new(data),
            stored: Arc::default(),
            compression: DcxType::None,
            file: None,
            added: Some(NewName::default()),
        }
    }

    /// Whether it has edits that aren't in its file.
    pub(super) fn is_changed(&self) -> bool {
        !self.stored.lock().as_ref().is_some_and(|stored| Arc::ptr_eq(stored, &self.data))
    }

    /// Once a save has written this data. For all copies of it, such as the one in the document.
    pub(super) fn note_stored(&self) {
        *self.stored.lock() = Some(self.data.clone());
    }

    /// The same for one that was made here, with its name in the binder.
    pub(super) fn note_added(&self, name: String) {
        self.note_stored();
        if let Some(added) = &self.added {
            *added.lock() = Some(name);
        }
    }

    /// Not in the binder yet.
    pub fn is_new(&self) -> bool {
        self.added.is_some() && self.file().is_none()
    }

    pub(crate) fn file(&self) -> Option<String> {
        self.file.clone().or_else(|| self.added.as_ref()?.lock().clone())
    }
}

impl<T: Clone> Sidecar<T> {
    pub fn data_mut(&mut self) -> &mut T {
        Arc::make_mut(&mut self.data)
    }
}

impl ModelDoc {
    /// `ids` has one for every object, as many as [`object_count`].
    pub(super) fn new(id: DocId, container: u32, files: ModelFiles, mut ids: Range<u32>) -> Self {
        let ModelFiles { name, model, file, clm2, hkxpwv, edge, grass, acb, collision, edge_placements } = files;
        let flver = Arc::new(model.flver);
        let lists = Ids::new(&flver, &mut ids);
        let mut doc = Self {
            id,
            container,
            name,
            mesh_sources: Arc::new(Mutex::new(lists.meshes.iter().copied().zip(0..).collect())),
            stored_flver: Arc::new(Mutex::new(Arc::downgrade(&flver))),
            flver,
            origin: model.origin,
            compression: model.compression,
            file,
            ids: lists,
            places: HashMap::new(),
            clm2: Sidecar::new(&mut ids, clm2),
            hkxpwv: Sidecar::new(&mut ids, hkxpwv),
            edge: Sidecar::new(&mut ids, edge),
            grass: Sidecar::new(&mut ids, grass),
            acb: Sidecar::new(&mut ids, acb),
            collision: collision.and_then(|collision| Some((ids.next()?, collision))),
            collision_files: None,
            edge_placements,
            edge_placement: 0,
            display_rotation: Quaternion::IDENTITY,
        };
        doc.find_places();
        doc
    }

    pub fn flver(&self) -> &Arc<Flver2> {
        &self.flver
    }

    /// What [`flver0::write`](super::flver0::write) needs beside the model.
    pub fn origin(&self) -> Option<&Arc<Flver0Origin>> {
        self.origin.as_ref()
    }

    /// To change what the lists and objects hold. Adding, removing or moving materials, nodes, dummies, meshes or the
    /// skeletons is for [`insert`](Self::insert), [`remove`](Self::remove) and [`reorder`](Self::reorder), which move the ids
    /// with them.
    pub fn flver_mut(&mut self) -> &mut Flver2 {
        Arc::make_mut(&mut self.flver)
    }

    pub fn clm2(&self) -> Option<&Sidecar<Clm2>> {
        self.clm2.as_ref()
    }

    pub fn hkxpwv(&self) -> Option<&Sidecar<Hkxpwv>> {
        self.hkxpwv.as_ref()
    }

    pub fn edge(&self) -> Option<&Sidecar<Edge>> {
        self.edge.as_ref()
    }

    pub fn grass(&self) -> Option<&Sidecar<Grass>> {
        self.grass.as_ref()
    }

    pub fn acb(&self) -> Option<&Sidecar<Acb>> {
        self.acb.as_ref()
    }

    pub fn collision(&self) -> Option<&Collision> {
        self.collision.as_ref().map(|(_, collision)| collision)
    }

    /// The normal model mesh keeps showing the LOD chosen on load even
    /// when the tool is editing the other layer.
    pub(crate) fn set_collision_files(&mut self, files: Arc<crate::collision::files::Files>) {
        if let Some((_, collision)) = self.collision.as_mut() {
            if let Some(slot) = files.slots.iter().find(|s| s.matches(collision)) {
                collision.document = slot.document();
            }
        }
        self.collision_files = Some(files);
    }

    /// Sekiro: the EDGE file is that of the collision with the number of this map piece. It is only shown here.
    pub fn is_edge_of_map(&self) -> bool {
        self.edge.as_ref().is_some_and(|edge| edge.file.is_none() && edge.added.is_none())
    }

    /// Sekiro: where the collision that the points of a map's EDGE file belong to is, relative to this map piece. Empty for
    /// other EDGE files, and when the map doesn't say.
    pub fn edge_placements(&self) -> &[EdgePlacement] {
        self.edge_placements.as_deref().unwrap_or_default()
    }

    /// From the space of the EDGE file to that of the model.
    pub fn edge_space(&self) -> Matrix4x4 {
        let placement = self.edge_placements().get(self.edge_placement).filter(|_| self.is_edge_of_map());
        placement.map_or(Matrix4x4::IDENTITY, |placement| placement.to_model)
    }

    /// The objects of a kind, in their order.
    pub fn objects(&self, kind: ObjectKind) -> &[u32] {
        match kind {
            ObjectKind::Clm2 => object(&self.clm2),
            ObjectKind::Hkxpwv => object(&self.hkxpwv),
            ObjectKind::Edge => object(&self.edge),
            ObjectKind::Grass => object(&self.grass),
            ObjectKind::Acb => object(&self.acb),
            // One that can't be read isn't an object, as in C#. `collision` still has it
            ObjectKind::Collision => {
                let readable = self.collision.as_ref().filter(|(_, collision)| collision.document.is_some());
                readable.map_or(&[], |(object, _)| std::slice::from_ref(object))
            }
            ObjectKind::Material => &self.ids.materials,
            ObjectKind::Node => &self.ids.nodes,
            ObjectKind::Dummy => &self.ids.dummies,
            ObjectKind::Mesh => &self.ids.meshes,
            ObjectKind::Skeletons => self.ids.skeletons.as_slice(),
        }
    }

    /// Every object, in the order of [`ObjectKind::ALL`].
    pub fn all_objects(&self) -> impl Iterator<Item = u32> + '_ {
        ObjectKind::ALL.into_iter().flat_map(|kind| self.objects(kind).iter().copied())
    }

    /// What an object is, and its index among those of its kind. `None` when it was removed or is of another model.
    pub fn place(&self, object: u32) -> Option<(ObjectKind, usize)> {
        self.places.get(&object).copied()
    }

    /// The index of an object of this kind.
    pub fn index(&self, kind: ObjectKind, object: u32) -> Option<usize> {
        self.place(object).filter(|place| place.0 == kind).map(|place| place.1)
    }

    /// The values of an object, or of the header by the id of the document. `None` also for the collision, which has other means.
    pub fn object(&self, object: u32) -> Option<&dyn Object> {
        if object == self.id.0 {
            return Some(&self.flver.header);
        }
        let (kind, index) = self.place(object)?;
        let flver = &*self.flver;
        Some(match kind {
            ObjectKind::Clm2 => &*self.clm2.as_ref()?.data,
            ObjectKind::Hkxpwv => &*self.hkxpwv.as_ref()?.data,
            ObjectKind::Edge => &*self.edge.as_ref()?.data,
            ObjectKind::Grass => &*self.grass.as_ref()?.data,
            ObjectKind::Acb => &*self.acb.as_ref()?.data,
            ObjectKind::Collision => return None,
            ObjectKind::Material => flver.materials.get(index)?,
            ObjectKind::Node => flver.nodes.get(index)?,
            ObjectKind::Dummy => flver.dummies.get(index)?,
            ObjectKind::Mesh => flver.meshes.get(index)?,
            ObjectKind::Skeletons => flver.skeletons.as_ref()?,
        })
    }

    pub fn object_mut(&mut self, object: u32) -> Option<&mut dyn Object> {
        if object == self.id.0 {
            return Some(&mut self.flver_mut().header);
        }
        let (kind, index) = self.place(object)?;
        Some(match kind {
            ObjectKind::Clm2 => self.clm2.as_mut()?.data_mut(),
            ObjectKind::Hkxpwv => self.hkxpwv.as_mut()?.data_mut(),
            ObjectKind::Edge => self.edge.as_mut()?.data_mut(),
            ObjectKind::Grass => self.grass.as_mut()?.data_mut(),
            ObjectKind::Acb => self.acb.as_mut()?.data_mut(),
            ObjectKind::Collision => return None,
            ObjectKind::Material => self.flver_mut().materials.get_mut(index)?,
            ObjectKind::Node => self.flver_mut().nodes.get_mut(index)?,
            ObjectKind::Dummy => self.flver_mut().dummies.get_mut(index)?,
            ObjectKind::Mesh => self.flver_mut().meshes.get_mut(index)?,
            ObjectKind::Skeletons => self.flver_mut().skeletons.as_mut()?,
        })
    }

    /// The submesh of the stored file that a mesh is drawn from.
    pub fn mesh_source(&self, mesh: u32) -> Option<usize> {
        self.mesh_sources.lock().get(&mesh).copied()
    }

    /// For [`meshes_were_written`].
    pub(super) fn mesh_sources(&self) -> &MeshSources {
        &self.mesh_sources
    }

    /// A copy of a mesh is drawn from the same submesh.
    pub fn copy_mesh_source(&mut self, mesh: u32, original: u32) {
        let mut sources = self.mesh_sources.lock();
        match sources.get(&original).copied() {
            Some(source) => sources.insert(mesh, source),
            None => sources.remove(&mesh),
        };
    }

    /// Puts an object in. The index is among those of its kind; there is only one of the files and the skeletons. Nothing that
    /// refers to objects by index is changed.
    pub fn insert(&mut self, index: usize, id: u32, object: ModelObject) -> Result<()> {
        let kind = object.kind();
        if self.places.contains_key(&id) {
            return Err(AppError::internal(format!("The model has an object {id} already")));
        }
        let len = self.objects(kind).len();
        if index > len || !kind.is_listed() && len > 0 {
            return Err(AppError::internal(format!("{kind:?} {index} can't be added to {len}")));
        }
        match object {
            ModelObject::Clm2(file) => self.clm2 = Some(Sidecar { object: id, ..file }),
            ModelObject::Hkxpwv(file) => self.hkxpwv = Some(Sidecar { object: id, ..file }),
            ModelObject::Edge(file) => self.edge = Some(Sidecar { object: id, ..file }),
            ModelObject::Grass(file) => self.grass = Some(Sidecar { object: id, ..file }),
            ModelObject::Acb(file) => self.acb = Some(Sidecar { object: id, ..file }),
            ModelObject::Collision(collision) => self.collision = Some((id, collision)),
            ModelObject::Material(material) => {
                self.flver_mut().materials.insert(index, material);
                self.ids.materials.insert(index, id);
            }
            ModelObject::Node(node) => {
                self.flver_mut().nodes.insert(index, node);
                self.ids.nodes.insert(index, id);
            }
            ModelObject::Dummy(dummy) => {
                self.flver_mut().dummies.insert(index, dummy);
                self.ids.dummies.insert(index, id);
            }
            ModelObject::Mesh(mesh) => {
                self.flver_mut().meshes.insert(index, *mesh);
                self.ids.meshes.insert(index, id);
            }
            ModelObject::Skeletons(skeletons) => {
                self.flver_mut().skeletons = Some(skeletons);
                self.ids.skeletons = Some(id);
            }
        }
        self.find_places();
        Ok(())
    }

    /// Takes an object out, and gives its index with it.
    pub fn remove(&mut self, id: u32) -> Result<(usize, ModelObject)> {
        let gone = || AppError::not_found("The object isn't in the model anymore");
        let (kind, index) = self.place(id).ok_or_else(gone)?;
        let object = match kind {
            ObjectKind::Clm2 => self.clm2.take().map(ModelObject::Clm2),
            ObjectKind::Hkxpwv => self.hkxpwv.take().map(ModelObject::Hkxpwv),
            ObjectKind::Edge => self.edge.take().map(ModelObject::Edge),
            ObjectKind::Grass => self.grass.take().map(ModelObject::Grass),
            ObjectKind::Acb => self.acb.take().map(ModelObject::Acb),
            ObjectKind::Collision => self.collision.take().map(|(_, collision)| ModelObject::Collision(collision)),
            ObjectKind::Material => {
                self.ids.materials.remove(index);
                Some(ModelObject::Material(self.flver_mut().materials.remove(index)))
            }
            ObjectKind::Node => {
                self.ids.nodes.remove(index);
                Some(ModelObject::Node(self.flver_mut().nodes.remove(index)))
            }
            ObjectKind::Dummy => {
                self.ids.dummies.remove(index);
                Some(ModelObject::Dummy(self.flver_mut().dummies.remove(index)))
            }
            ObjectKind::Mesh => {
                self.ids.meshes.remove(index);
                Some(ModelObject::Mesh(Box::new(self.flver_mut().meshes.remove(index))))
            }
            ObjectKind::Skeletons => {
                self.ids.skeletons = None;
                self.flver_mut().skeletons.take().map(ModelObject::Skeletons)
            }
        };
        self.find_places();
        Ok((index, object.ok_or_else(gone)?))
    }

    /// Moves an object of a list to another index, as it is after it was taken out.
    pub fn reorder(&mut self, object: u32, to: usize) -> Result<()> {
        fn shift<T>(list: &mut [T], from: usize, to: usize) {
            if from < to {
                list[from..=to].rotate_left(1);
            } else {
                list[to..=from].rotate_right(1);
            }
        }
        let place = self.place(object).filter(|(kind, _)| kind.is_listed() && to < self.objects(*kind).len());
        let (kind, from) =
            place.ok_or_else(|| AppError::internal(format!("Object {object} can't be moved to {to}")))?;
        let flver = Arc::make_mut(&mut self.flver);
        match kind {
            ObjectKind::Material => {
                shift(&mut flver.materials, from, to);
                shift(&mut self.ids.materials, from, to);
            }
            ObjectKind::Node => {
                shift(&mut flver.nodes, from, to);
                shift(&mut self.ids.nodes, from, to);
            }
            ObjectKind::Dummy => {
                shift(&mut flver.dummies, from, to);
                shift(&mut self.ids.dummies, from, to);
            }
            _ => {
                shift(&mut flver.meshes, from, to);
                shift(&mut self.ids.meshes, from, to);
            }
        }
        self.find_places();
        Ok(())
    }

    fn find_places(&mut self) {
        let mut places = std::mem::take(&mut self.places);
        places.clear();
        for kind in ObjectKind::ALL {
            places.extend(self.objects(kind).iter().copied().zip((0..).map(|index| (kind, index))));
        }
        self.places = places;
    }

    /// Replaces the model itself, as `Revert to Vanilla` does. Its objects are new ones, and none is in the stored file.
    pub(super) fn replace_model(&mut self, model: ModelFile, mut ids: Range<u32>) {
        self.ids = Ids::new(&model.flver, &mut ids);
        self.flver = Arc::new(model.flver);
        self.origin = model.origin;
        self.compression = model.compression;
        self.mesh_sources = MeshSources::default();
        self.find_places();
    }
}

/// Once a file is written: each mesh in it is drawn from its new place, and a copy that was made since from that of the mesh
/// it was copied from (`ModelWrapper.SetMeshSourceIndices`).
pub(super) fn meshes_were_written(sources: &MeshSources, written: &[u32]) {
    let mut sources = sources.lock();
    let mut moved = HashMap::new();
    for (index, mesh) in written.iter().enumerate() {
        if let Some(old) = sources.get(mesh) {
            moved.entry(*old).or_insert(index);
        }
    }
    let mut new: HashMap<u32, usize> = written.iter().copied().zip(0..).collect();
    for (mesh, old) in &*sources {
        if let (false, Some(index)) = (new.contains_key(mesh), moved.get(old)) {
            new.insert(*mesh, *index);
        }
    }
    *sources = new;
}

fn object<T>(file: &Option<Sidecar<T>>) -> &[u32] {
    file.as_ref().map_or(&[], |file| std::slice::from_ref(&file.object))
}
