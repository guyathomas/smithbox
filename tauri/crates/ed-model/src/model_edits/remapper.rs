//! A model refers to its materials and nodes by their place in its lists. Whatever adds, removes or moves one of them has
//! to rewrite these references, or they name another material or node once the model is saved (`ModelIndexRemapper.cs`).
//!
//! Every function that changes the model gives back [`IndexChanges`], which undo and redo it.

use std::collections::{BTreeSet, HashSet};
use std::mem::swap;

use indexmap::map::Entry;
use indexmap::{IndexMap, IndexSet};
use sb_assets::flver::flver2::{Flver2, Mesh};
use sb_assets::flver::{LayoutMember, LayoutSemantic, LayoutType, Node};

const MAX_REPORTED_REFERENCES: usize = 10;

/// A single number of the model that these functions rewrite.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Place {
    MeshMaterial(usize),
    MeshNode(usize),
    NodeParent(usize),
    NodeFirstChild(usize),
    NodeNextSibling(usize),
    NodePreviousSibling(usize),
    NodeFlags(usize),
    DummyParent(usize),
    DummyAttach(usize),
    BaseSkeleton(usize),
    AllSkeletons(usize),
}

impl Place {
    /// Nothing happens when the place doesn't exist (any more).
    fn swap(self, flver: &mut Flver2, value: &mut i32) {
        let short = |place: Option<&mut i16>, value: &mut i32| {
            if let Some(place) = place {
                (*value, *place) = (i32::from(*place), *value as i16);
            }
        };
        let long = |place: Option<&mut i32>, value: &mut i32| {
            if let Some(place) = place {
                swap(place, value);
            }
        };
        let skeletons = flver.skeletons.as_mut();
        match self {
            Self::MeshMaterial(i) => long(flver.meshes.get_mut(i).map(|m| &mut m.material_index), value),
            Self::MeshNode(i) => long(flver.meshes.get_mut(i).map(|m| &mut m.node_index), value),
            Self::NodeParent(i) => short(flver.nodes.get_mut(i).map(|n| &mut n.parent_index), value),
            Self::NodeFirstChild(i) => short(flver.nodes.get_mut(i).map(|n| &mut n.first_child_index), value),
            Self::NodeNextSibling(i) => short(flver.nodes.get_mut(i).map(|n| &mut n.next_sibling_index), value),
            Self::NodePreviousSibling(i) => short(flver.nodes.get_mut(i).map(|n| &mut n.previous_sibling_index), value),
            Self::NodeFlags(i) => long(flver.nodes.get_mut(i).map(|n| &mut n.flags), value),
            Self::DummyParent(i) => short(flver.dummies.get_mut(i).map(|d| &mut d.parent_bone_index), value),
            Self::DummyAttach(i) => short(flver.dummies.get_mut(i).map(|d| &mut d.attach_bone_index), value),
            Self::BaseSkeleton(i) => {
                long(skeletons.and_then(|s| s.base_skeleton.get_mut(i)).map(|b| &mut b.node_index), value)
            }
            Self::AllSkeletons(i) => {
                long(skeletons.and_then(|s| s.all_skeletons.get_mut(i)).map(|b| &mut b.node_index), value)
            }
        }
    }
}

/// By mesh, and in it by vertex.
type VertexValues<T> = Vec<(usize, Vec<(u32, T)>)>;

/// The values one call replaced. Of vertices only those that changed.
#[derive(Debug, Clone, Default)]
pub struct IndexChanges {
    values: IndexMap<Place, i32>,
    /// By mesh.
    bone_tables: Vec<(usize, Vec<i32>)>,
    bone_indices: VertexValues<[i32; 4]>,
    normal_w: VertexValues<i32>,
}

impl IndexChanges {
    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
            && self.bone_tables.is_empty()
            && self.bone_indices.is_empty()
            && self.normal_w.is_empty()
    }

    /// Exchanges the values held here with those in the model: undoes the call, the next time redoes it, and so on. The
    /// lists of the model must have the order they had right after the call.
    pub fn swap(&mut self, flver: &mut Flver2) {
        for (place, value) in &mut self.values {
            place.swap(flver, value);
        }
        for (mesh, table) in &mut self.bone_tables {
            if let Some(mesh) = flver.meshes.get_mut(*mesh) {
                swap(&mut mesh.bone_indices, table);
            }
        }
        for (mesh, vertices) in &mut self.bone_indices {
            let Some(mesh) = flver.meshes.get_mut(*mesh) else { continue };
            for (vertex, indices) in vertices {
                if let Some(vertex) = mesh.vertices.get_mut(*vertex as usize) {
                    swap(&mut vertex.bone_indices, indices);
                }
            }
        }
        for (mesh, vertices) in &mut self.normal_w {
            let Some(mesh) = flver.meshes.get_mut(*mesh) else { continue };
            for (vertex, normal_w) in vertices {
                if let Some(vertex) = mesh.vertices.get_mut(*vertex as usize) {
                    swap(&mut vertex.normal_w, normal_w);
                }
            }
        }
    }

    /// Writes a value, and keeps the first one it replaced.
    fn set(&mut self, flver: &mut Flver2, place: Place, value: i32) {
        let mut old = value;
        place.swap(flver, &mut old);
        if let Entry::Vacant(entry) = self.values.entry(place) {
            if old != value {
                entry.insert(old);
            }
        }
    }
}

/// Entries of a model's lists, by index.
#[derive(Debug, Clone, Default)]
pub struct ModelEntries {
    pub materials: BTreeSet<usize>,
    pub nodes: BTreeSet<usize>,
    pub dummies: BTreeSet<usize>,
    pub meshes: BTreeSet<usize>,
}

/// Where the entries of a list went. The default is a list that is as it was.
#[derive(Debug, Clone, Default)]
pub struct ListOrder {
    /// By old index. Empty when nothing moved.
    new_indices: Vec<Option<usize>>,
}

impl ListOrder {
    /// From the new list, which has for each entry the index it had among the `old_len` entries before, or `None` if it
    /// is new.
    pub fn new(old_len: usize, entries: impl IntoIterator<Item = Option<usize>>) -> Self {
        let mut new_indices = vec![None; old_len];
        for (new, old) in entries.into_iter().enumerate() {
            if let Some(place @ None) = old.and_then(|old| new_indices.get_mut(old)) {
                *place = Some(new);
            }
        }
        let is_same = new_indices.iter().enumerate().all(|(old, new)| *new == Some(old));
        Self { new_indices: if is_same { Vec::new() } else { new_indices } }
    }

    fn is_same(&self) -> bool {
        self.new_indices.is_empty()
    }

    /// An index that names nothing, or a removed entry, stays.
    fn map(&self, index: i32) -> i32 {
        let new = usize::try_from(index).ok().and_then(|old| *self.new_indices.get(old)?);
        new.map_or(index, |new| new as i32)
    }
}

/// Whether the bone indices of vertices name entries of their mesh's bone table. In later versions they name nodes.
pub fn uses_mesh_bone_table(flver: &Flver2) -> bool {
    flver.header.version <= 0x2000D
}

/// The members of all of a mesh's vertex buffers whose layout exists.
pub(super) fn layout_members<'a>(flver: &'a Flver2, mesh: &'a Mesh) -> impl Iterator<Item = &'a LayoutMember> {
    let layouts =
        mesh.vertex_buffers.iter().filter_map(|b| flver.buffer_layouts.get(usize::try_from(b.layout_index).ok()?));
    layouts.flat_map(|layout| &layout.0)
}

pub fn uses_bone_indices(flver: &Flver2, mesh: &Mesh) -> bool {
    layout_members(flver, mesh).any(|m| m.semantic == LayoutSemantic::BoneIndices)
}

/// Whether the vertices name a single node by the W of their normal: those without bone indices do, if it has one.
pub fn uses_normal_w(flver: &Flver2, mesh: &Mesh) -> bool {
    let has_w = |m: &LayoutMember| {
        m.semantic == LayoutSemantic::Normal
            && matches!(m.r#type, LayoutType::UByte4 | LayoutType::Byte4E | LayoutType::Color)
    };
    !uses_bone_indices(flver, mesh) && layout_members(flver, mesh).any(has_w)
}

/// What still refers to the materials and nodes about to be deleted, in English, one line each. They can't be deleted
/// while there is anything.
pub fn blocking_references(flver: &Flver2, deleted: &ModelEntries) -> Vec<String> {
    let is_material = |index: i32| find(index, flver.materials.len()).filter(|i| deleted.materials.contains(i));
    let is_node = |index: i32| find(index, flver.nodes.len()).filter(|i| deleted.nodes.contains(i));
    let node_name = |index: usize| format!("node {index} ({})", flver.nodes[index].name);
    let mut references = IndexSet::new();

    for (m, mesh) in flver.meshes.iter().enumerate().filter(|(m, _)| !deleted.meshes.contains(m)) {
        if let Some(index) = is_material(mesh.material_index) {
            references.insert(format!("Mesh {m} uses material {index} ({})", flver.materials[index].name));
        }
        if let Some(node) = is_node(mesh.node_index) {
            references.insert(format!("Mesh {m} is attached to {}", node_name(node)));
        }
        for node in mesh.bone_indices.iter().filter_map(|&i| is_node(i)) {
            references.insert(format!("Mesh {m} has {} in its bone table", node_name(node)));
        }
        for node in weighted_nodes(flver, mesh, is_node) {
            references.insert(format!("Mesh {m} has vertices weighted to {}", node_name(node)));
        }
    }

    for (d, dummy) in flver.dummies.iter().enumerate().filter(|(d, _)| !deleted.dummies.contains(d)) {
        let id = dummy.reference_id;
        if let Some(node) = is_node(dummy.parent_bone_index.into()) {
            references.insert(format!("Dummy {d} [{id}] has {} as its parent bone", node_name(node)));
        }
        if let Some(node) = is_node(dummy.attach_bone_index.into()) {
            references.insert(format!("Dummy {d} [{id}] is attached to {}", node_name(node)));
        }
    }

    for (n, node) in flver.nodes.iter().enumerate().filter(|(n, _)| !deleted.nodes.contains(n)) {
        if let Some(parent) = is_node(node.parent_index.into()) {
            references.insert(format!("{} is a child of {}", node_name(n), node_name(parent)));
        }
    }

    for bone in flver.skeletons.iter().flat_map(|s| s.base_skeleton.iter().chain(&s.all_skeletons)) {
        if let Some(node) = is_node(bone.node_index) {
            references.insert(format!("The skeleton set has a bone for {}", node_name(node)));
        }
    }
    references.into_iter().collect()
}

/// The deleted nodes that vertices name directly.
fn weighted_nodes(flver: &Flver2, mesh: &Mesh, is_node: impl Fn(i32) -> Option<usize>) -> IndexSet<usize> {
    if uses_mesh_bone_table(flver) {
        return IndexSet::new();
    }
    if uses_bone_indices(flver, mesh) {
        let weights = mesh.vertices.iter().flat_map(|v| v.bone_weights.iter().zip(&v.bone_indices));
        return weights.filter(|(weight, _)| **weight != 0.0).filter_map(|(_, &index)| is_node(index)).collect();
    }
    if uses_normal_w(flver, mesh) {
        return mesh.vertices.iter().filter_map(|v| is_node(v.normal_w)).collect();
    }
    IndexSet::new()
}

/// The first of the references, for a message.
pub fn describe_references(references: &[String]) -> String {
    let mut text = references[..references.len().min(MAX_REPORTED_REFERENCES)].join("\n");
    if references.len() > MAX_REPORTED_REFERENCES {
        text += &format!("\n...and {} more", references.len() - MAX_REPORTED_REFERENCES);
    }
    text
}

/// Takes nodes out of the sibling chains of their parents, so that no other node links to them. For nodes about to be
/// deleted, which are still in the list.
pub fn unlink_nodes(flver: &mut Flver2, nodes: &[usize]) -> IndexChanges {
    let mut changes = IndexChanges::default();
    for &index in nodes {
        if let Some(node) = flver.nodes.get(index) {
            let parent = node.parent_index;
            unlink(flver, index, parent, &mut changes);
        }
    }
    changes
}

fn unlink(flver: &mut Flver2, index: usize, parent: i16, changes: &mut IndexChanges) {
    let count = flver.nodes.len();
    let Node { previous_sibling_index: previous, next_sibling_index: next, .. } = flver.nodes[index];
    if let Some(node) = find(previous, count).filter(|&i| is_index(flver.nodes[i].next_sibling_index, index)) {
        changes.set(flver, Place::NodeNextSibling(node), next.into());
    }
    if let Some(node) = find(next, count).filter(|&i| is_index(flver.nodes[i].previous_sibling_index, index)) {
        changes.set(flver, Place::NodePreviousSibling(node), previous.into());
    }
    if let Some(node) = find(parent, count).filter(|&i| is_index(flver.nodes[i].first_child_index, index)) {
        changes.set(flver, Place::NodeFirstChild(node), next.into());
    }
}

/// Adds copies of nodes, given as (original, copy), to the end of the sibling chain of their original. A copy has none of
/// the children of the original.
pub fn link_cloned_nodes(flver: &mut Flver2, clones: &[(usize, usize)]) -> IndexChanges {
    let mut changes = IndexChanges::default();
    let count = flver.nodes.len();
    for &(original, clone) in clones {
        if original < count && clone < count && original != clone && i16::try_from(clone).is_ok() {
            changes.set(flver, Place::NodeFirstChild(clone), -1);
            changes.set(flver, Place::NodeNextSibling(clone), -1);
            append(flver, original, clone, &mut changes);
        }
    }
    changes
}

/// Adds new nodes, which have a parent already but no links, to the end of the sibling chain under that parent, or of the
/// nodes without one.
pub fn link_new_nodes(flver: &mut Flver2, nodes: &[usize]) -> IndexChanges {
    let mut changes = IndexChanges::default();
    for &index in nodes {
        if index >= flver.nodes.len() || i16::try_from(index).is_err() {
            continue;
        }
        for place in [Place::NodeFirstChild, Place::NodeNextSibling, Place::NodePreviousSibling] {
            changes.set(flver, place(index), -1);
        }
        let parent = find(flver.nodes[index].parent_index, flver.nodes.len());
        link_under(flver, index, parent, &mut changes);
    }
    changes
}

/// Moves a node whose parent changed from the sibling chain of the old one to the end of that of the new one. The nodes
/// without a parent (-1) are a chain too. The parent index itself is left to the caller.
///
/// `None`, with nothing changed, if there is no such parent, or if it is the node itself or a descendant.
pub fn relink_node(flver: &mut Flver2, index: usize, old_parent: i16, new_parent: i16) -> Option<IndexChanges> {
    let is_moved = old_parent != new_parent && can_be_under(&flver.nodes, index, new_parent);
    is_moved.then(|| move_to_chain(flver, index, old_parent, new_parent))
}

/// Whether a node can have this parent: there is one, or it is -1, and it is neither the node itself nor a descendant.
pub(super) fn can_be_under(nodes: &[Node], index: usize, parent: i16) -> bool {
    if index >= nodes.len() || i16::try_from(index).is_err() {
        return false;
    }
    parent == -1 || find(parent, nodes.len()).is_some_and(|parent| !is_self_or_descendant(nodes, index, parent))
}

/// [`relink_node`] for a parent that is known to be fine.
pub(super) fn move_to_chain(flver: &mut Flver2, index: usize, old_parent: i16, new_parent: i16) -> IndexChanges {
    let mut changes = IndexChanges::default();
    unlink(flver, index, old_parent, &mut changes);
    changes.set(flver, Place::NodeNextSibling(index), -1);
    changes.set(flver, Place::NodePreviousSibling(index), -1);
    let parent = find(new_parent, flver.nodes.len());
    link_under(flver, index, parent, &mut changes);
    changes
}

/// Puts a node without links to the end of the chain under a parent, or of the nodes without one.
fn link_under(flver: &mut Flver2, index: usize, parent: Option<usize>, changes: &mut IndexChanges) {
    let first = if let Some(parent) = parent {
        let first = find(flver.nodes[parent].first_child_index, flver.nodes.len()).filter(|&first| first != index);
        if first.is_none() {
            changes.set(flver, Place::NodeFirstChild(parent), index as i32);
        }
        first
    } else {
        let is_first = |n: &Node| n.parent_index == -1 && n.previous_sibling_index == -1;
        (0..flver.nodes.len()).find(|&i| i != index && is_first(&flver.nodes[i]))
    };
    if let Some(first) = first {
        append(flver, first, index, changes);
    }
}

/// Links a node behind the last one of the chain that `first` is in.
fn append(flver: &mut Flver2, first: usize, index: usize, changes: &mut IndexChanges) {
    let mut last = first;
    // A broken chain can loop back on itself
    let mut visited = HashSet::new();
    while let Some(next) = find(flver.nodes[last].next_sibling_index, flver.nodes.len()) {
        if next == index || !visited.insert(last) {
            break;
        }
        last = next;
    }
    changes.set(flver, Place::NodeNextSibling(last), index as i32);
    changes.set(flver, Place::NodePreviousSibling(index), last as i32);
}

fn is_self_or_descendant(nodes: &[Node], index: usize, candidate: usize) -> bool {
    let mut visited = HashSet::new();
    let mut current = Some(candidate);
    while let Some(node) = current.filter(|&node| visited.insert(node)) {
        if node == index {
            return true;
        }
        current = find(nodes[node].parent_index, nodes.len());
    }
    false
}

/// Marks nodes as ones that dummies refer to. In the games every node a dummy names as its parent or attach bone has this
/// flag, and no other node. The mark of an unused node goes, as it is never combined with others.
pub fn mark_dummy_owners(flver: &mut Flver2, nodes: &[usize]) -> IndexChanges {
    let mut changes = IndexChanges::default();
    for &index in nodes {
        if let Some(node) = flver.nodes.get(index) {
            let flags = (node.flags & !Node::DISABLED) | Node::DUMMY_OWNER;
            changes.set(flver, Place::NodeFlags(index), flags);
        }
    }
    changes
}

/// Rewrites every reference to a material or node after the lists changed, so that it names the same one as before.
/// References to removed entries stay as they are, which is why [`blocking_references`] come before a removal.
pub fn remap(flver: &mut Flver2, materials: &ListOrder, nodes: &ListOrder) -> IndexChanges {
    let mut changes = IndexChanges::default();
    if !materials.is_same() {
        for m in 0..flver.meshes.len() {
            let index = materials.map(flver.meshes[m].material_index);
            changes.set(flver, Place::MeshMaterial(m), index);
        }
    }
    if nodes.is_same() {
        return changes;
    }

    for m in 0..flver.meshes.len() {
        let index = nodes.map(flver.meshes[m].node_index);
        changes.set(flver, Place::MeshNode(m), index);

        let mesh = &mut flver.meshes[m];
        let table: Vec<_> = mesh.bone_indices.iter().map(|&bone| nodes.map(bone)).collect();
        if table != mesh.bone_indices {
            changes.bone_tables.push((m, std::mem::replace(&mut mesh.bone_indices, table)));
        }
        if !uses_mesh_bone_table(flver) {
            remap_vertices(flver, m, nodes, &mut changes);
        }
    }

    for d in 0..flver.dummies.len() {
        let dummy = &flver.dummies[d];
        let (parent, attach) = (dummy.parent_bone_index, dummy.attach_bone_index);
        changes.set(flver, Place::DummyParent(d), nodes.map(parent.into()));
        changes.set(flver, Place::DummyAttach(d), nodes.map(attach.into()));
    }

    for n in 0..flver.nodes.len() {
        let node = &flver.nodes[n];
        let links = [
            (Place::NodeParent(n), node.parent_index),
            (Place::NodeFirstChild(n), node.first_child_index),
            (Place::NodeNextSibling(n), node.next_sibling_index),
            (Place::NodePreviousSibling(n), node.previous_sibling_index),
        ];
        for (place, index) in links {
            changes.set(flver, place, nodes.map(index.into()));
        }
    }

    if let Some(skeletons) = &flver.skeletons {
        let base = skeletons.base_skeleton.iter().enumerate().map(|(i, b)| (Place::BaseSkeleton(i), b.node_index));
        let all = skeletons.all_skeletons.iter().enumerate().map(|(i, b)| (Place::AllSkeletons(i), b.node_index));
        for (place, index) in base.chain(all).collect::<Vec<_>>() {
            changes.set(flver, place, nodes.map(index));
        }
    }
    changes
}

fn remap_vertices(flver: &mut Flver2, mesh: usize, nodes: &ListOrder, changes: &mut IndexChanges) {
    let (by_bones, by_normal) =
        (uses_bone_indices(flver, &flver.meshes[mesh]), uses_normal_w(flver, &flver.meshes[mesh]));
    let vertices = (0u32..).zip(&mut flver.meshes[mesh].vertices);
    if by_bones {
        let mut old = Vec::new();
        for (v, vertex) in vertices {
            let indices = vertex.bone_indices.map(|index| nodes.map(index));
            if indices != vertex.bone_indices {
                old.push((v, std::mem::replace(&mut vertex.bone_indices, indices)));
            }
        }
        if !old.is_empty() {
            changes.bone_indices.push((mesh, old));
        }
    } else if by_normal {
        let mut old = Vec::new();
        for (v, vertex) in vertices {
            let index = nodes.map(vertex.normal_w);
            if index != vertex.normal_w {
                old.push((v, std::mem::replace(&mut vertex.normal_w, index)));
            }
        }
        if !old.is_empty() {
            changes.normal_w.push((mesh, old));
        }
    }
}

fn find(index: impl Into<i32>, count: usize) -> Option<usize> {
    usize::try_from(index.into()).ok().filter(|&index| index < count)
}

fn is_index(value: i16, index: usize) -> bool {
    usize::try_from(value) == Ok(index)
}
