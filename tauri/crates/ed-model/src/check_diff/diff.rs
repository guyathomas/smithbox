//! How a model differs from another state of it (`FlverDiff.cs`).

use std::collections::HashMap;
use std::ops::Deref;
use std::sync::{Arc, Weak};

use parking_lot::Mutex;
use sb_assets::flver::flver2::{BoundingBoxes, FaceSet, Flver2, Mesh, SkeletonBone, VertexBuffer};
use sb_assets::flver::{BufferLayout, Vertex};
use sb_fields::{Difference, FieldPath, Object, Step, Value};
use sb_io::{Vector3, Vector4};

use crate::model_core::ObjectKind;
use crate::model_edits::mesh_transform::MeshGeometry;
use crate::model_edits::remapper::{uses_bone_indices, uses_mesh_bone_table, uses_normal_w};

/// No more fields than this are listed for one object.
const MAX_FIELDS: usize = 500;

/// The kinds of objects that are paired.
pub const KINDS: [ObjectKind; 4] = [ObjectKind::Material, ObjectKind::Node, ObjectKind::Dummy, ObjectKind::Mesh];

/// What an index into the bones or materials means. Two models are compared by this, so that adding, removing or moving
/// objects doesn't make those that refer to them look changed.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Reference {
    /// -1.
    None,
    Name(String),
    /// Past the end of the list, as rigid meshes store them.
    Number(i32),
}

impl Reference {
    fn new<'a>(index: i32, name: impl Fn(usize) -> Option<&'a str>) -> Self {
        match usize::try_from(index).ok().and_then(name) {
            Some(name) => Self::Name(name.to_owned()),
            None if index == -1 => Self::None,
            None => Self::Number(index),
        }
    }

    pub fn node(flver: &Flver2, index: i32) -> Self {
        Self::new(index, |index| Some(flver.nodes.get(index)?.name.as_str()))
    }

    /// -1 is an index as any other here.
    pub fn material(flver: &Flver2, index: i32) -> Self {
        match Self::new(index, |index| Some(flver.materials.get(index)?.name.as_str())) {
            Self::None => Self::Number(index),
            other => other,
        }
    }
}

/// A field that differs: what it is now, and in vanilla.
#[derive(Debug, Clone, PartialEq)]
pub struct ChangedField {
    /// From the object that is compared.
    pub path: FieldPath,
    pub change: Change,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Change {
    Value(Value, Value),
    Node(Reference, Reference),
    Material(Reference, Reference),
    /// The bone table of a mesh.
    Bones(Vec<Reference>, Vec<Reference>),
    /// The vertices, faces, vertex buffers and bounds of a mesh, in words.
    Geometry(String, String),
    /// How many there are. These can't be set back alone.
    Count(usize, usize),
}

/// Which object of a model is which of vanilla's.
#[derive(Debug)]
pub struct Pairs {
    /// The model as it was then. A strong one would make every edit copy the model.
    current: Weak<Flver2>,
    vanilla: Arc<Flver2>,
    /// By kind and index.
    pairs: HashMap<ObjectKind, Vec<Option<usize>>>,
    /// Those of vanilla that nothing pairs with.
    removed: Vec<(ObjectKind, usize)>,
    /// Those that were asked for: a mesh compares all its vertices.
    differs: Mutex<HashMap<(ObjectKind, usize), bool>>,
}

/// [`Pairs`] with the model that they are of.
pub struct ModelDiff {
    current: Arc<Flver2>,
    pairs: Arc<Pairs>,
}

impl Deref for ModelDiff {
    type Target = Pairs;

    fn deref(&self) -> &Pairs {
        &self.pairs
    }
}

/// The names of the bones in both models.
#[derive(Clone, Copy)]
struct Both<'a> {
    current: &'a Flver2,
    vanilla: &'a Flver2,
}

impl Pairs {
    /// Whether the model is still as it was.
    pub fn is_of(&self, current: &Arc<Flver2>) -> bool {
        std::ptr::eq(self.current.as_ptr(), Arc::as_ptr(current)) && self.current.strong_count() > 0
    }
}

impl ModelDiff {
    pub fn new(current: &Arc<Flver2>, vanilla: &Arc<Flver2>) -> Self {
        let both = Both { current, vanilla };
        let mut pairs = HashMap::new();
        let mut removed = Vec::new();
        for kind in KINDS {
            let mut found = Matches::new(both, kind);
            match kind {
                ObjectKind::Mesh => {
                    // Meshes have no names. The first survives moves, reorders and copies, the second another material
                    found.pair(|flver, index| {
                        let mesh = &flver.meshes[index];
                        let count = mesh.vertices.len();
                        (Reference::material(flver, mesh.material_index), count)
                    });
                    found.pair(|flver, index| flver.meshes[index].vertices.len());
                }
                ObjectKind::Dummy => found.pair(|flver, index| flver.dummies[index].reference_id),
                ObjectKind::Node => found.pair(|flver, index| flver.nodes[index].name.clone()),
                _ => found.pair(|flver, index| flver.materials[index].name.clone()),
            }
            removed.extend(found.left().map(|index| (kind, index)));
            pairs.insert(kind, found.pairs);
        }
        let pairs = Pairs {
            current: Arc::downgrade(current),
            vanilla: vanilla.clone(),
            pairs,
            removed,
            differs: <_>::default(),
        };
        Self { current: current.clone(), pairs: Arc::new(pairs) }
    }

    /// `None` when the model changed since.
    pub fn again(current: &Arc<Flver2>, pairs: &Arc<Pairs>) -> Option<Self> {
        pairs.is_of(current).then(|| Self { current: current.clone(), pairs: pairs.clone() })
    }

    pub fn pairs(&self) -> &Arc<Pairs> {
        &self.pairs
    }

    pub fn current(&self) -> &Flver2 {
        &self.current
    }

    pub fn vanilla(&self) -> &Flver2 {
        &self.pairs.vanilla
    }

    fn both(&self) -> Both<'_> {
        Both { current: &self.current, vanilla: &self.pairs.vanilla }
    }

    /// The object of vanilla that one is compared with.
    pub fn pair(&self, kind: ObjectKind, index: usize) -> Option<usize> {
        *self.pairs.pairs.get(&kind)?.get(index)?
    }

    /// The objects of vanilla that the model doesn't have, by kind and index.
    pub fn removed(&self) -> &[(ObjectKind, usize)] {
        &self.pairs.removed
    }

    /// False also for an added one.
    pub fn differs(&self, kind: ObjectKind, index: usize) -> bool {
        let Some(vanilla) = self.pair(kind, index) else { return false };
        if let Some(known) = self.differs.lock().get(&(kind, index)) {
            return *known;
        }
        let differs = !self.both().is_same(kind, index, vanilla);
        self.differs.lock().insert((kind, index), differs);
        differs
    }

    /// What differs in an object. Empty for an added one.
    pub fn fields(&self, kind: ObjectKind, index: usize) -> Vec<ChangedField> {
        let vanilla = self.pair(kind, index);
        vanilla.map(|vanilla| self.both().fields(kind, index, vanilla)).unwrap_or_default()
    }

    /// What differs in the model beside its objects: the header, and what can't be set back alone.
    pub fn model_fields(&self) -> Vec<ChangedField> {
        let both @ Both { current, vanilla } = self.both();
        let mut found = values(&current.header, &vanilla.header, &[]);
        let mut count = |name: &str, current: usize, vanilla: usize| {
            found.push(ChangedField { path: field(name), change: Change::Count(current, vanilla) });
        };
        if current.buffer_layouts != vanilla.buffer_layouts {
            count("BufferLayouts", current.buffer_layouts.len(), vanilla.buffer_layouts.len());
        }
        if !both.has_same_skeletons() {
            count("Skeletons", skeleton(current).count(), skeleton(vanilla).count());
        }
        found
    }

    /// The geometry of vanilla for a mesh, with the bones and layouts where this model has them. An error says what it lacks.
    pub fn vanilla_geometry(&self, mesh: usize) -> Result<MeshGeometry, String> {
        let Both { current, vanilla } = self.both();
        let mesh = self.pair(ObjectKind::Mesh, mesh).ok_or("no vanilla mesh")?;
        let mesh = &vanilla.meshes[mesh];
        let mut bones: HashMap<&str, i32> = HashMap::new();
        for (index, node) in (0..).zip(&current.nodes) {
            bones.entry(&node.name).or_insert(index);
        }
        // -1 and what is past the end stay
        let bone = |index: i32| match usize::try_from(index).ok().and_then(|index| vanilla.nodes.get(index)) {
            Some(node) => bones.get(node.name.as_str()).copied().ok_or_else(|| format!("node {}", node.name)),
            None => Ok(index),
        };
        let layout = |buffer: &VertexBuffer| {
            let wanted = layout(vanilla, buffer.layout_index);
            let found = current.buffer_layouts.iter().position(|layout| Some(layout) == wanted);
            let layout_index = found.ok_or("a buffer layout the model doesn't have")? as i32;
            Ok(VertexBuffer { layout_index, ..buffer.clone() })
        };
        let vertex_buffers = mesh.vertex_buffers.iter().map(layout).collect::<Result<_, String>>()?;
        let (has_bones, has_normal_w) = names_nodes(vanilla, mesh);
        let vertex = |vertex: &Vertex| {
            let mut vertex = vertex.clone();
            if has_bones {
                // Also those without weight, so that they are the same afterwards
                for index in &mut vertex.bone_indices {
                    *index = bone(*index)?;
                }
            }
            if has_normal_w {
                vertex.normal_w = bone(vertex.normal_w)?;
            }
            Ok(vertex)
        };
        Ok(MeshGeometry {
            bone_indices: mesh.bone_indices.iter().map(|index| bone(*index)).collect::<Result<_, String>>()?,
            vertices: mesh.vertices.iter().map(vertex).collect::<Result<_, String>>()?,
            face_sets: mesh.face_sets.clone(),
            vertex_buffers,
            bounding_box: mesh.bounding_box.clone(),
        })
    }
}

/// Pairs the objects of a kind.
struct Matches<'a> {
    both: Both<'a>,
    kind: ObjectKind,
    pairs: Vec<Option<usize>>,
    is_taken: Vec<bool>,
}

impl<'a> Matches<'a> {
    fn new(both: Both<'a>, kind: ObjectKind) -> Self {
        let count = |flver: &Flver2| match kind {
            ObjectKind::Material => flver.materials.len(),
            ObjectKind::Node => flver.nodes.len(),
            ObjectKind::Dummy => flver.dummies.len(),
            _ => flver.meshes.len(),
        };
        let (pairs, is_taken) = (vec![None; count(both.current)], vec![false; count(both.vanilla)]);
        Self { both, kind, pairs, is_taken }
    }

    /// Pairs what isn't paired yet by a key. Of several with the same one those that are equal pair first, so that moving one of
    /// them doesn't exchange them, and then the rest in order.
    fn pair<K: Eq + std::hash::Hash>(&mut self, key: impl Fn(&Flver2, usize) -> K) {
        let mut by_key: HashMap<K, Vec<usize>> = HashMap::new();
        for index in self.left() {
            by_key.entry(key(self.both.vanilla, index)).or_default().push(index);
        }
        for only_equal in [true, false] {
            for index in 0..self.pairs.len() {
                if self.pairs[index].is_some() {
                    continue;
                }
                let Some(candidates) = by_key.get(&key(self.both.current, index)) else { continue };
                // A single one is taken anyway
                if only_equal && candidates.len() < 2 {
                    continue;
                }
                let mut free = candidates.iter().copied().filter(|other| !self.is_taken[*other]);
                let found = free.find(|other| !only_equal || self.both.is_same(self.kind, index, *other));
                if let Some(other) = found {
                    self.pairs[index] = Some(other);
                    self.is_taken[other] = true;
                }
            }
        }
    }

    /// What of vanilla has no pair.
    fn left(&self) -> impl Iterator<Item = usize> + '_ {
        self.is_taken.iter().enumerate().filter(|(_, is_taken)| !**is_taken).map(|(index, _)| index)
    }
}

/// The links between bones, which the editor keeps from their parents.
const NODE_LINKS: [&str; 4] = ["ParentIndex", "FirstChildIndex", "NextSiblingIndex", "PreviousSiblingIndex"];
const DUMMY_BONES: [&str; 2] = ["ParentBoneIndex", "AttachBoneIndex"];

impl<'a> Both<'a> {
    fn is_same(self, kind: ObjectKind, index: usize, other: usize) -> bool {
        match kind {
            // Without counting the vertices
            ObjectKind::Mesh => {
                let (mesh, vanilla) = (&self.current.meshes[index], &self.vanilla.meshes[other]);
                self.mesh_fields(mesh, vanilla).is_empty()
                    && self.has_same_shape(mesh, vanilla)
                    && mesh.vertices.len() == vanilla.vertices.len()
                    && self.changed_vertices(mesh, vanilla).next().is_none()
            }
            _ => self.fields(kind, index, other).is_empty(),
        }
    }

    fn fields(self, kind: ObjectKind, index: usize, other: usize) -> Vec<ChangedField> {
        let Self { current, vanilla } = self;
        match kind {
            ObjectKind::Node => {
                let (node, vanilla) = (&current.nodes[index], &vanilla.nodes[other]);
                let mut found = values(node, vanilla, &NODE_LINKS);
                self.node("ParentIndex", node.parent_index.into(), vanilla.parent_index.into(), &mut found);
                found
            }
            ObjectKind::Dummy => {
                let (dummy, vanilla) = (&current.dummies[index], &vanilla.dummies[other]);
                let mut found = values(dummy, vanilla, &DUMMY_BONES);
                let [parent, attach] = DUMMY_BONES;
                self.node(parent, dummy.parent_bone_index.into(), vanilla.parent_bone_index.into(), &mut found);
                self.node(attach, dummy.attach_bone_index.into(), vanilla.attach_bone_index.into(), &mut found);
                found
            }
            ObjectKind::Mesh => {
                let (mesh, vanilla) = (&current.meshes[index], &vanilla.meshes[other]);
                let mut found = self.mesh_fields(mesh, vanilla);
                let geometry = self.describe_geometry(mesh, vanilla);
                found.extend(geometry.map(|change| ChangedField { path: field("Geometry"), change }));
                found
            }
            _ => values(&current.materials[index], &vanilla.materials[other], &[]),
        }
    }

    fn node(self, name: &str, current: i32, vanilla: i32, found: &mut Vec<ChangedField>) {
        let now = Reference::node(self.current, current);
        let before = Reference::node(self.vanilla, vanilla);
        // A number that names no bone in vanilla can do so here, since bones were added
        let is_same = matches!(before, Reference::Number(_)) && current == vanilla || now == before;
        if !is_same {
            found.push(ChangedField { path: field(name), change: Change::Node(now, before) });
        }
    }

    /// Without the geometry.
    fn mesh_fields(self, mesh: &Mesh, vanilla: &Mesh) -> Vec<ChangedField> {
        let mut found = Vec::new();
        let mut add = |name: &str, change: Change| found.push(ChangedField { path: field(name), change });
        if mesh.use_bone_weights != vanilla.use_bone_weights {
            add("UseBoneWeights", Change::Value(mesh.use_bone_weights.into(), vanilla.use_bone_weights.into()));
        }
        let material = Reference::material(self.current, mesh.material_index);
        let before = Reference::material(self.vanilla, vanilla.material_index);
        if material != before {
            add("MaterialIndex", Change::Material(material, before));
        }
        self.node("NodeIndex", mesh.node_index, vanilla.node_index, &mut found);
        let bones = |flver: &Flver2, mesh: &Mesh| -> Vec<_> {
            mesh.bone_indices.iter().map(|index| Reference::node(flver, *index)).collect()
        };
        let (bones, before) = (bones(self.current, mesh), bones(self.vanilla, vanilla));
        if bones != before {
            found.push(ChangedField { path: field("BoneIndices"), change: Change::Bones(bones, before) });
        }
        found
    }

    /// `None` when it is the same.
    fn describe_geometry(self, mesh: &'a Mesh, vanilla: &'a Mesh) -> Option<Change> {
        let mut parts = Vec::new();
        if mesh.vertices.len() != vanilla.vertices.len() {
            parts.push("vertex count".to_owned());
        } else {
            let changed = self.changed_vertices(mesh, vanilla).count();
            if changed > 0 {
                parts.push(format!("{changed} vertices"));
            }
        }
        let shape = [
            (mesh.face_sets != vanilla.face_sets, "faces"),
            (!self.has_same_buffers(mesh, vanilla), "vertex buffers"),
            (!has_same_bounds(mesh, vanilla), "bounds"),
        ];
        parts.extend(shape.into_iter().filter(|(differs, _)| *differs).map(|(_, name)| name.to_owned()));
        if parts.is_empty() {
            return None;
        }
        let size = |mesh: &Mesh| {
            let faces = mesh.face_sets.iter().map(|faces: &FaceSet| faces.indices.len()).sum::<usize>() / 3;
            format!("{} vertices, {faces} faces", mesh.vertices.len())
        };
        Some(Change::Geometry(format!("{} ({} differ)", size(mesh), parts.join(", ")), size(vanilla)))
    }

    fn has_same_shape(self, mesh: &Mesh, vanilla: &Mesh) -> bool {
        mesh.face_sets == vanilla.face_sets && self.has_same_buffers(mesh, vanilla) && has_same_bounds(mesh, vanilla)
    }

    /// By the layouts they use, wherever these are in the model.
    fn has_same_buffers(self, mesh: &Mesh, vanilla: &Mesh) -> bool {
        let is_same = |(buffer, before): (&VertexBuffer, &VertexBuffer)| {
            buffer.edge_compressed == before.edge_compressed
                && layout(self.current, buffer.layout_index) == layout(self.vanilla, before.layout_index)
        };
        mesh.vertex_buffers.len() == vanilla.vertex_buffers.len()
            && mesh.vertex_buffers.iter().zip(&vanilla.vertex_buffers).all(is_same)
    }

    fn changed_vertices(self, mesh: &'a Mesh, vanilla: &'a Mesh) -> impl Iterator<Item = usize> + 'a {
        let (bones, normal_w) = names_nodes(self.current, mesh);
        let (vanilla_bones, vanilla_normal_w) = names_nodes(self.vanilla, vanilla);
        let (bones, normal_w) = (bones && vanilla_bones, normal_w && vanilla_normal_w);
        let name = |flver: &'a Flver2, index: i32| Some(&flver.nodes.get(usize::try_from(index).ok()?)?.name);
        let is_same_node = move |index: i32, before: i32, is_node: bool| {
            let names = is_node.then(|| (name(self.current, index), name(self.vanilla, before)));
            match names {
                None | Some((None, None)) => index == before,
                Some((name, before)) => name == before,
            }
        };
        let is_changed = move |(_, (vertex, before)): &(usize, (&Vertex, &Vertex))| {
            let is_same = has_same_values(vertex, before)
                && vertex.bone_indices.iter().zip(&before.bone_indices).all(|(a, b)| is_same_node(*a, *b, bones))
                && is_same_node(vertex.normal_w, before.normal_w, normal_w);
            !is_same
        };
        let both = mesh.vertices.iter().zip(&vanilla.vertices);
        both.enumerate().filter(is_changed).map(|(index, _)| index)
    }

    fn has_same_skeletons(self) -> bool {
        let is_same = |(bone, before): (&SkeletonBone, &SkeletonBone)| {
            bone.parent_index == before.parent_index
                && bone.first_child_index == before.first_child_index
                && bone.next_sibling_index == before.next_sibling_index
                && bone.previous_sibling_index == before.previous_sibling_index
                && Reference::node(self.current, bone.node_index) == Reference::node(self.vanilla, before.node_index)
        };
        self.current.skeletons.is_some() == self.vanilla.skeletons.is_some()
            && skeleton(self.current).count() == skeleton(self.vanilla).count()
            && skeleton(self.current).zip(skeleton(self.vanilla)).all(is_same)
    }
}

fn field(name: &str) -> FieldPath {
    FieldPath::from(vec![Step::Field(name.to_owned())])
}

fn values(current: &dyn Object, vanilla: &dyn Object, left_out: &[&str]) -> Vec<ChangedField> {
    let mut found = sb_fields::diff(current, vanilla, usize::MAX);
    let is_left_out = |path: &FieldPath| matches!(path.steps(), [Step::Field(name)] if left_out.contains(&&name[..]));
    found.retain(|difference| !is_left_out(&difference.path));
    found.truncate(MAX_FIELDS);
    let change = |Difference { path, left, right }| ChangedField { path, change: Change::Value(left, right) };
    found.into_iter().map(change).collect()
}

fn layout(flver: &Flver2, index: i32) -> Option<&BufferLayout> {
    flver.buffer_layouts.get(usize::try_from(index).ok()?)
}

/// Whether the bone indices of the vertices name bones, and whether the W of their normals does. In older versions they are
/// entries of the bone table of their mesh.
fn names_nodes(flver: &Flver2, mesh: &Mesh) -> (bool, bool) {
    match uses_mesh_bone_table(flver) {
        true => (false, false),
        false => (uses_bone_indices(flver, mesh), uses_normal_w(flver, mesh)),
    }
}

fn has_same_bounds(mesh: &Mesh, vanilla: &Mesh) -> bool {
    match (&mesh.bounding_box, &vanilla.bounding_box) {
        (None, None) => true,
        (Some(BoundingBoxes { min, max, unk }), Some(before)) => {
            is_same3(min, &before.min) && is_same3(max, &before.max) && is_same3(unk, &before.unk)
        }
        _ => false,
    }
}

/// Everything of a vertex but the bones it names.
fn has_same_values(a: &Vertex, b: &Vertex) -> bool {
    let four =
        |a: &Vector4, b: &Vector4| is_same(a.x, b.x) && is_same(a.y, b.y) && is_same(a.z, b.z) && is_same(a.w, b.w);
    is_same3(&a.position, &b.position)
        && is_same3(&a.normal, &b.normal)
        && four(&a.bitangent, &b.bitangent)
        && a.bone_weights.iter().zip(&b.bone_weights).all(|(a, b)| is_same(*a, *b))
        && all(&a.uvs, &b.uvs, is_same3)
        && all(&a.tangents, &b.tangents, four)
        && all(&a.colors, &b.colors, |a, b| {
            is_same(a.a, b.a) && is_same(a.r, b.r) && is_same(a.g, b.g) && is_same(a.b, b.b)
        })
}

fn all<T>(a: &[T], b: &[T], is_same: impl Fn(&T, &T) -> bool) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| is_same(a, b))
}

/// A model with NaN in it is the same as itself.
fn is_same(a: f32, b: f32) -> bool {
    a == b || a.is_nan() && b.is_nan()
}

fn is_same3(a: &Vector3, b: &Vector3) -> bool {
    is_same(a.x, b.x) && is_same(a.y, b.y) && is_same(a.z, b.z)
}

fn skeleton(flver: &Flver2) -> impl Iterator<Item = &SkeletonBone> {
    flver.skeletons.iter().flat_map(|skeletons| skeletons.base_skeleton.iter().chain(&skeletons.all_skeletons))
}
