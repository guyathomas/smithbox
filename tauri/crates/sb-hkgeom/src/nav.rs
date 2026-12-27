//! Navigation meshes as plain structs, for hk2014 (DS3, BB), hk2016 (SDT), hk2018 (ER, NR, DB) and hk2019 (AC6).
//!
//! Each struct has a `read` that copies an object's fields out of the graph and a `write` that puts them back, so an
//! edit is read, change, write. The fields have their Havok names.
//!
//! C# edits the objects themselves through views (`Havok.Shared/NavMeshEdit.cs`). The members of those views that
//! follow a pointer to another object are functions here, which give the object's id: [`clearance_caches`],
//! [`cached_face_tree`], [`loose_face_trees`], [`mediator_nav_mesh`] and [`mediator_face_tree`].

use std::sync::Arc;

use sb_havok::{Element, HavokSdk, ObjectGraph, ObjectId, Record};
use sb_io::{Error, Matrix4x4, Result, Vector3, Vector4};

use crate::shapes::matrix;
use crate::{object, object_mut};

/// `hkaiNavMesh::EdgeFlagBits`, the same values in every SDK.
pub mod edge_flags {
    pub const SILHOUETTE: u8 = 1;
    pub const RETRIANGULATED: u8 = 2;
    pub const ORIGINAL: u8 = 4;
    pub const ORPHANED_USER_EDGE: u8 = 8;
    pub const USER: u8 = 16;
    pub const BLOCKED: u8 = 32;
    pub const EXTERNAL_OPPOSITE: u8 = 64;
    pub const GARBAGE: u8 = 128;
}

/// A type a field can be copied out as, and back.
trait Field: Sized {
    fn read(record: &Record, name: &str) -> Result<Self>;
    fn write(&self, record: &mut Record, name: &str) -> Result<()>;
}

macro_rules! fields {
    ($($type:ty: $read:ident),*) => {
        $(impl Field for $type {
            fn read(record: &Record, name: &str) -> Result<Self> {
                record.$read(name)
            }

            fn write(&self, record: &mut Record, name: &str) -> Result<()> {
                record.set(name, *self)
            }
        })*
    };
}

fields!(u8: int, i16: int, u16: int, i32: int, u32: int, u64: int, f32: f32, bool: bool, Vector4: vector4);

impl<T: Element + Clone> Field for Vec<T> {
    fn read(record: &Record, name: &str) -> Result<Self> {
        Ok(record.list::<T>(name)?.to_vec())
    }

    fn write(&self, record: &mut Record, name: &str) -> Result<()> {
        record.list_mut::<T>(name)?.clone_from(self);
        Ok(())
    }
}

/// A struct of some of a record's fields.
macro_rules! record_struct {
    ($(#[$doc:meta])* $name:ident { $($(#[$field_doc:meta])* $field:ident: $type:ty = $havok:literal,)* }) => {
        $(#[$doc])*
        #[derive(Debug, Clone, Default, PartialEq)]
        pub struct $name {
            $($(#[$field_doc])* pub $field: $type,)*
        }

        impl $name {
            fn read_fields(record: &Record) -> Result<Self> {
                Ok(Self { $($field: Field::read(record, $havok)?,)* })
            }

            fn write_fields(&self, record: &mut Record) -> Result<()> {
                $(self.$field.write(record, $havok)?;)*
                Ok(())
            }
        }
    };
}

/// Copies records out of a list.
fn read_list<T>(owner: &Record, field: &str, read: impl Fn(&Record) -> Result<T>) -> Result<Vec<T>> {
    owner.list::<Record>(field)?.iter().map(read).collect()
}

/// Makes a list hold these records. The template is what new ones start as.
fn write_list<T>(
    owner: &mut Record,
    field: &str,
    values: &[T],
    template: &Record,
    write: impl Fn(&T, &mut Record) -> Result<()>,
) -> Result<()> {
    let records = owner.list_mut::<Record>(field)?;
    records.resize(values.len(), template.clone());
    values.iter().zip(records).try_for_each(|(value, record)| write(value, record))
}

record_struct! {
    /// `hkaiNavMesh::Face`
    NavFace {
        start_edge_index: i32 = "startEdgeIndex",
        start_user_edge_index: i32 = "startUserEdgeIndex",
        num_edges: i16 = "numEdges",
        num_user_edges: i16 = "numUserEdges",
        cluster_index: i16 = "clusterIndex",
        padding: u16 = "padding",
    }
}

record_struct! {
    /// `hkaiNavMesh::Edge`
    NavEdge {
        /// The vertex it starts at.
        a: i32 = "a",
        b: i32 = "b",
        opposite_edge: u32 = "oppositeEdge",
        opposite_face: u32 = "oppositeFace",
        /// See [`edge_flags`].
        flags: u8 = "flags",
        /// Files keep only the upper half of the float.
        user_edge_cost: f32 = "userEdgeCost",
        padding_byte: PaddingByte = "paddingByte",
    }
}

/// An edge's unused byte. Only AC6's files are meant to have it, but the others hold whatever was in memory and are
/// written back with it, so it stays with its edge.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PaddingByte(pub u8);

impl Field for PaddingByte {
    fn read(record: &Record, name: &str) -> Result<Self> {
        match record.unserialized(name) {
            Some(bytes) => Ok(Self(bytes.first().copied().unwrap_or(0))),
            None => record.int(name).map(Self),
        }
    }

    fn write(&self, record: &mut Record, name: &str) -> Result<()> {
        if record.unserialized(name).is_some() {
            record.set_unserialized(name, if self.0 == 0 { &[] } else { std::slice::from_ref(&self.0) })
        } else {
            record.set(name, self.0)
        }
    }
}

record_struct! {
    /// hkAabb
    Aabb {
        min: Vector4 = "min",
        max: Vector4 = "max",
    }
}

impl Aabb {
    pub(crate) fn read(record: &Record) -> Result<Self> {
        Self::read_fields(record)
    }
}

/// hkaiNavMesh, without its streaming sets, clearance caches and face iterator, which stay in the object.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct NavMesh {
    pub faces: Vec<NavFace>,
    pub edges: Vec<NavEdge>,
    pub vertices: Vec<Vector4>,
    pub face_data: Vec<i32>,
    pub edge_data: Vec<i32>,
    pub face_data_striding: i32,
    pub edge_data_striding: i32,
    pub flags: u8,
    pub aabb: Aabb,
    pub erosion_radius: f32,
    pub user_data: u64,
}

impl NavMesh {
    pub fn read(graph: &ObjectGraph, mesh: ObjectId) -> Result<Self> {
        let record = object(graph, mesh)?;
        Ok(Self {
            faces: read_list(record, "faces", NavFace::read_fields)?,
            edges: read_list(record, "edges", NavEdge::read_fields)?,
            vertices: Field::read(record, "vertices")?,
            face_data: Field::read(record, "faceData")?,
            edge_data: Field::read(record, "edgeData")?,
            face_data_striding: Field::read(record, "faceDataStriding")?,
            edge_data_striding: Field::read(record, "edgeDataStriding")?,
            flags: Field::read(record, "flags")?,
            aabb: Aabb::read_fields(record.record("aabb")?)?,
            erosion_radius: Field::read(record, "erosionRadius")?,
            user_data: Field::read(record, "userData")?,
        })
    }

    pub fn write(&self, graph: &mut ObjectGraph, mesh: ObjectId) -> Result<()> {
        let (face, edge) = (graph.new_record("hkaiNavMesh::Face")?, graph.new_record("hkaiNavMesh::Edge")?);
        let record = object_mut(graph, mesh)?;
        write_list(record, "faces", &self.faces, &face, NavFace::write_fields)?;
        write_list(record, "edges", &self.edges, &edge, NavEdge::write_fields)?;
        self.vertices.write(record, "vertices")?;
        self.face_data.write(record, "faceData")?;
        self.edge_data.write(record, "edgeData")?;
        self.face_data_striding.write(record, "faceDataStriding")?;
        self.edge_data_striding.write(record, "edgeDataStriding")?;
        self.flags.write(record, "flags")?;
        self.aabb.write_fields(record.record_mut("aabb")?)?;
        self.erosion_radius.write(record, "erosionRadius")?;
        self.user_data.write(record, "userData")
    }
}

/// Clears a navmesh's streaming sets, whose element class differs between SDKs.
pub fn clear_streaming_sets(graph: &mut ObjectGraph, mesh: ObjectId) -> Result<()> {
    object_mut(graph, mesh)?.list_mut::<Record>("streamingSets")?.clear();
    Ok(())
}

record_struct! {
    /// `hkaiNavMeshClearanceCache::McpDataInteger`
    NavMcp {
        interpolant: u8 = "interpolant",
        clearance: u8 = "clearance",
    }
}

/// hkaiNavMeshClearanceCache (2016 and later).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ClearanceCache {
    pub clearance_ceiling: f32,
    pub clearance_int_to_real_multiplier: f32,
    pub clearance_real_to_int_multiplier: f32,
    pub face_offsets: Vec<u32>,
    pub edge_pair_clearances: Vec<u8>,
    pub unused_edge_pair_elements: i32,
    pub mcp_data: Vec<NavMcp>,
    pub vertex_clearances: Vec<u8>,
    pub uncalculated_faces_lower_bound: i32,
}

impl ClearanceCache {
    pub fn read(graph: &ObjectGraph, cache: ObjectId) -> Result<Self> {
        let record = object(graph, cache)?;
        Ok(Self {
            clearance_ceiling: Field::read(record, "clearanceCeiling")?,
            clearance_int_to_real_multiplier: Field::read(record, "clearanceIntToRealMultiplier")?,
            clearance_real_to_int_multiplier: Field::read(record, "clearanceRealToIntMultiplier")?,
            face_offsets: Field::read(record, "faceOffsets")?,
            edge_pair_clearances: Field::read(record, "edgePairClearances")?,
            unused_edge_pair_elements: Field::read(record, "unusedEdgePairElements")?,
            mcp_data: read_list(record, "mcpData", NavMcp::read_fields)?,
            vertex_clearances: Field::read(record, "vertexClearances")?,
            uncalculated_faces_lower_bound: Field::read(record, "uncalculatedFacesLowerBound")?,
        })
    }

    pub fn write(&self, graph: &mut ObjectGraph, cache: ObjectId) -> Result<()> {
        let mcp = graph.new_record("hkaiNavMeshClearanceCache::McpDataInteger")?;
        let record = object_mut(graph, cache)?;
        self.clearance_ceiling.write(record, "clearanceCeiling")?;
        self.clearance_int_to_real_multiplier.write(record, "clearanceIntToRealMultiplier")?;
        self.clearance_real_to_int_multiplier.write(record, "clearanceRealToIntMultiplier")?;
        self.face_offsets.write(record, "faceOffsets")?;
        self.edge_pair_clearances.write(record, "edgePairClearances")?;
        self.unused_edge_pair_elements.write(record, "unusedEdgePairElements")?;
        write_list(record, "mcpData", &self.mcp_data, &mcp, NavMcp::write_fields)?;
        self.vertex_clearances.write(record, "vertexClearances")?;
        self.uncalculated_faces_lower_bound.write(record, "uncalculatedFacesLowerBound")
    }
}

/// A pointer field that not every SDK's class has.
fn optional_pointer(record: &Record, field: &str) -> Result<Option<ObjectId>> {
    if record.get(field).is_none() {
        return Ok(None);
    }
    record.pointer(field)
}

/// Whether a navmesh has a clearance cache seeding. None has in 2014.
pub fn has_clearance_seeding(graph: &ObjectGraph, mesh: ObjectId) -> Result<bool> {
    Ok(optional_pointer(object(graph, mesh)?, "clearanceCacheSeedingDataSet")?.is_some())
}

/// The clearance caches of a navmesh: the initial caches of its clearance cache seeding, each once (two in most game
/// files, mostly identical).
pub fn clearance_caches(graph: &ObjectGraph, mesh: ObjectId) -> Result<Vec<ObjectId>> {
    let mut caches = Vec::new();
    if let Some(seeding) = optional_pointer(object(graph, mesh)?, "clearanceCacheSeedingDataSet")? {
        for data in object(graph, seeding)?.list::<Record>("cacheDatas")? {
            caches.extend(data.pointer("initialCache")?.filter(|cache| !caches.contains(cache)));
        }
    }
    Ok(caches)
}

/// Takes a navmesh's clearance cache seeding away.
pub fn drop_clearance_seeding(graph: &mut ObjectGraph, mesh: ObjectId) -> Result<()> {
    let record = object_mut(graph, mesh)?;
    if record.get("clearanceCacheSeedingDataSet").is_none() {
        return Ok(());
    }
    record.set("clearanceCacheSeedingDataSet", None::<ObjectId>)
}

/// A node of a face tree (`hkcdCompressedAabbCodecs::Aabb6BytesCodec`): its box as three bytes against its parent's,
/// and 23 bits of data with an inner-node bit.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct NavTreeNode {
    pub xyz: [u8; 3],
    pub hi_data: u8,
    pub lo_data: u16,
}

/// The nodes of an hkcdStaticAabbTree: the face tree a navmesh is queried through. See [`mediator_face_tree`],
/// [`cached_face_tree`] and [`loose_face_trees`] for where files hold them.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FaceTree {
    /// The root's box.
    pub domain: Aabb,
    pub nodes: Vec<NavTreeNode>,
}

impl FaceTree {
    /// `None` if the tree has no implementation (`treePtr`) to hold nodes.
    pub fn read(graph: &ObjectGraph, tree: ObjectId) -> Result<Option<Self>> {
        let Some(storage) = object(graph, tree)?.pointer("treePtr")? else { return Ok(None) };
        let storage = object(graph, storage)?;
        // 2014's storage is the tree itself
        let tree = if storage.get("tree").is_some() { storage.record("tree")? } else { storage };
        let nodes = read_list(tree, "nodes", |node| {
            let xyz = node.list::<u8>("xyz")?.try_into();
            let xyz = xyz.map_err(|_| Error::invalid_data("A face tree node doesn't have three box bytes."))?;
            Ok(NavTreeNode { xyz, hi_data: node.int("hiData")?, lo_data: node.int("loData")? })
        })?;
        Ok(Some(Self { domain: Aabb::read_fields(tree.record("domain")?)?, nodes }))
    }

    /// Fails if the tree has no implementation to hold nodes.
    pub fn write(&self, graph: &mut ObjectGraph, tree: ObjectId) -> Result<()> {
        let storage = object(graph, tree)?.pointer("treePtr")?;
        let storage = storage
            .ok_or_else(|| Error::invalid_operation("The tree has no implementation (m_treePtr) to hold nodes."))?;
        let is_nested = object(graph, storage)?.get("tree").is_some();
        let codec = if is_nested { "hkcdCompressedAabbCodecs::Aabb6BytesCodec" } else { "hkcdStaticTreeCodec3Axis6" };
        let codec = graph.new_record(codec)?;

        let storage = object_mut(graph, storage)?;
        let tree = if is_nested { storage.record_mut("tree")? } else { storage };
        self.domain.write_fields(tree.record_mut("domain")?)?;
        write_list(tree, "nodes", &self.nodes, &codec, |node, record| {
            record.set("xyz", node.xyz.to_vec())?;
            record.set("hiData", node.hi_data)?;
            record.set("loData", node.lo_data)
        })
    }
}

/// The face tree a navmesh holds itself: 2019's cached face iterator. Other SDKs have none.
pub fn cached_face_tree(graph: &ObjectGraph, mesh: ObjectId) -> Result<Option<ObjectId>> {
    match optional_pointer(object(graph, mesh)?, "cachedFaceIterator")? {
        Some(iterator) => optional_pointer(object(graph, iterator)?, "tree"),
        None => Ok(None),
    }
}

fn sdk(graph: &ObjectGraph) -> HavokSdk {
    HavokSdk::from_version_string(graph.registry().sdk_version())
}

/// The query mediators of a file (hkaiStaticTreeNavMeshQueryMediator). Only 2018's files hold their face trees so.
pub fn query_mediators(graph: &ObjectGraph) -> Vec<ObjectId> {
    if sdk(graph) != HavokSdk::Hk2018 {
        return Vec::new();
    }
    graph.objects_of("hkaiStaticTreeNavMeshQueryMediator").map(|(id, _)| id).collect()
}

/// The navmesh a query mediator is for.
pub fn mediator_nav_mesh(graph: &ObjectGraph, mediator: ObjectId) -> Result<Option<ObjectId>> {
    object(graph, mediator)?.pointer("navMesh")
}

pub fn set_mediator_nav_mesh(graph: &mut ObjectGraph, mediator: ObjectId, mesh: Option<ObjectId>) -> Result<()> {
    object_mut(graph, mediator)?.set("navMesh", mesh)
}

/// The face tree over a query mediator's navmesh.
pub fn mediator_face_tree(graph: &ObjectGraph, mediator: ObjectId) -> Result<Option<ObjectId>> {
    object(graph, mediator)?.pointer("tree")
}

/// An object an hkRootLevelContainer names.
#[derive(Debug, Clone, PartialEq)]
pub struct NamedVariant {
    pub name: Option<String>,
    pub class_name: Option<String>,
    pub variant: Option<ObjectId>,
}

/// The objects a file names at its root.
pub fn named_variants(graph: &ObjectGraph, root: ObjectId) -> Result<Vec<NamedVariant>> {
    read_list(object(graph, root)?, "namedVariants", |entry| {
        Ok(NamedVariant {
            name: entry.str("name")?.map(Into::into),
            class_name: entry.str("className")?.map(Into::into),
            variant: entry.pointer("variant")?,
        })
    })
}

/// Takes out the named variants whose object doesn't pass, and gives how many went.
pub fn keep_only_variants(
    graph: &mut ObjectGraph,
    root: ObjectId,
    mut keep: impl FnMut(&ObjectGraph, Option<ObjectId>) -> bool,
) -> Result<usize> {
    let kept: Vec<bool> = named_variants(graph, root)?.iter().map(|entry| keep(graph, entry.variant)).collect();
    let entries = object_mut(graph, root)?.list_mut::<Record>("namedVariants")?;
    let mut passes = kept.iter().copied();
    entries.retain(|_| passes.next().unwrap_or(true));
    Ok(kept.len() - entries.len())
}

/// Face trees held by the root itself rather than by a query mediator or the mesh: 2014's bare hkcdStaticAabbTree next
/// to the mesh (DS3, BB). Empty for the other SDKs, whose trees the mesh or its mediator reach.
pub fn loose_face_trees(graph: &ObjectGraph, root: ObjectId) -> Result<Vec<ObjectId>> {
    if sdk(graph) != HavokSdk::Hk2014 {
        return Ok(Vec::new());
    }
    let is_tree = |id: &ObjectId| graph.get(*id).is_some_and(|object| object.ty().is_a("hkcdStaticAabbTree"));
    Ok(named_variants(graph, root)?.into_iter().filter_map(|entry| entry.variant).filter(is_tree).collect())
}

/// Adds an empty hkaiUserEdgeSetupArray to the root, named as given. If the name and class name are equal, which is how
/// the map editor adds one, they are one string in the file where the format shares strings (SDT, ER, NR, DB).
pub fn add_user_edge_setups(graph: &mut ObjectGraph, root: ObjectId, name: &str, class_name: &str) -> Result<ObjectId> {
    let setups = graph.create("hkaiUserEdgeSetupArray")?;
    let mut entry = graph.new_record("hkRootLevelContainer::NamedVariant")?;
    let name: Arc<str> = name.into();
    let class_name = if *name == *class_name { name.clone() } else { class_name.into() };
    entry.set("name", name)?;
    entry.set("className", class_name)?;
    entry.set("variant", setups)?;
    object_mut(graph, root)?.list_mut::<Record>("namedVariants")?.push(entry);
    Ok(setups)
}

/// `hkaiUserEdgeUtils::UserEdgeDirection`
pub mod user_edge_direction {
    pub const BLOCKED: u8 = 0;
    pub const A_TO_B: u8 = 1;
    pub const B_TO_A: u8 = 2;
    pub const BIDIRECTIONAL: u8 = 3;
}

/// `hkaiUserEdgeUtils::UserEdgeSetup`, the same in every SDK: two oriented boxes the game joins with user edges when
/// the navmesh loads (DS3, BB and SDT build their jump and drop links so). Box A is where the link starts, B where it
/// lands. Each box's transform has its x axis along the edge.
#[derive(Debug, Clone, PartialEq)]
pub struct UserEdgeSetup {
    pub transform_a: Matrix4x4,
    pub half_extents_a: Vector4,
    pub transform_b: Matrix4x4,
    pub half_extents_b: Vector4,
    pub user_data_a: u32,
    pub user_data_b: u32,
    pub cost_a_to_b: f32,
    pub cost_b_to_a: f32,
    pub world_up_a: Vector4,
    pub world_up_b: Vector4,
    /// See [`user_edge_direction`].
    pub direction: u8,
    pub world_space: bool,
    pub force_align: bool,
}

/// `UserEdgeSetupSpace`
const SPACE_WORLD: u8 = 0;
const SPACE_LOCAL: u8 = 1;

impl UserEdgeSetup {
    fn read_fields(record: &Record) -> Result<Self> {
        let (a, b) = (record.record("obbA")?, record.record("obbB")?);
        Ok(Self {
            transform_a: matrix(a, "transform")?,
            half_extents_a: a.vector4("halfExtents")?,
            transform_b: matrix(b, "transform")?,
            half_extents_b: b.vector4("halfExtents")?,
            user_data_a: record.int("userDataA")?,
            user_data_b: record.int("userDataB")?,
            cost_a_to_b: record.f32("costAtoB")?,
            cost_b_to_a: record.f32("costBtoA")?,
            world_up_a: record.vector4("worldUpA")?,
            world_up_b: record.vector4("worldUpB")?,
            direction: record.int("direction")?,
            world_space: record.int::<u8>("space")? == SPACE_WORLD,
            force_align: record.bool("forceAlign")?,
        })
    }

    fn write_fields(&self, record: &mut Record) -> Result<()> {
        for (field, transform, half_extents) in
            [("obbA", self.transform_a, self.half_extents_a), ("obbB", self.transform_b, self.half_extents_b)]
        {
            let obb = record.record_mut(field)?;
            obb.set("transform", transform.rows())?;
            obb.set("halfExtents", half_extents)?;
        }
        record.set("userDataA", self.user_data_a)?;
        record.set("userDataB", self.user_data_b)?;
        record.set("costAtoB", self.cost_a_to_b)?;
        record.set("costBtoA", self.cost_b_to_a)?;
        record.set("worldUpA", self.world_up_a)?;
        record.set("worldUpB", self.world_up_b)?;
        record.set("direction", self.direction)?;
        record.set("space", if self.world_space { SPACE_WORLD } else { SPACE_LOCAL })?;
        record.set("forceAlign", self.force_align)
    }
}

/// The user edges of an hkaiUserEdgeSetupArray.
pub fn user_edge_setups(graph: &ObjectGraph, setups: ObjectId) -> Result<Vec<UserEdgeSetup>> {
    read_list(object(graph, setups)?, "edgeSetups", UserEdgeSetup::read_fields)
}

pub fn add_user_edge_setup(graph: &mut ObjectGraph, setups: ObjectId, setup: &UserEdgeSetup) -> Result<()> {
    let mut record = graph.new_record("hkaiUserEdgeUtils::UserEdgeSetup")?;
    setup.write_fields(&mut record)?;
    object_mut(graph, setups)?.list_mut::<Record>("edgeSetups")?.push(record);
    Ok(())
}

pub fn remove_user_edge_setup(graph: &mut ObjectGraph, setups: ObjectId, index: usize) -> Result<()> {
    let records = object_mut(graph, setups)?.list_mut::<Record>("edgeSetups")?;
    if index >= records.len() {
        return Err(Error::invalid_operation(format!("There is no user edge setup {index}.")));
    }
    records.remove(index);
    Ok(())
}

/// Moves the boxes of the setups placed in world space by an offset. Local ones follow their mesh.
pub fn translate_user_edge_setups(graph: &mut ObjectGraph, setups: ObjectId, offset: Vector3) -> Result<()> {
    for setup in object_mut(graph, setups)?.list_mut::<Record>("edgeSetups")? {
        if setup.int::<u8>("space")? != SPACE_WORLD {
            continue;
        }
        for obb in ["obbA", "obbB"] {
            let obb = setup.record_mut(obb)?;
            let mut transform = matrix(obb, "transform")?;
            transform.set_translation(transform.translation() + offset);
            obb.set("transform", transform.rows())?;
        }
    }
    Ok(())
}

record_struct! {
    /// `hkaiDirectedGraphExplicitCost::Node`
    GraphNode {
        start_edge_index: i32 = "startEdgeIndex",
        num_edges: i32 = "numEdges",
    }
}

record_struct! {
    /// `hkaiDirectedGraphExplicitCost::Edge`
    GraphEdge {
        /// Files keep only the upper half of the float.
        cost: f32 = "cost",
        flags: u16 = "flags",
        target: u32 = "target",
    }
}

/// hkaiDirectedGraphExplicitCost, without its node and edge data and streaming sets, which stay in the object. DS3, BB
/// and SDT have one a file, a cluster graph over its mesh: one node per cluster (the faces' `cluster_index`), at a face
/// centre, and an edge each way between clusters that touch.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DirectedGraph {
    pub positions: Vec<Vector4>,
    pub nodes: Vec<GraphNode>,
    pub edges: Vec<GraphEdge>,
}

impl DirectedGraph {
    /// A graph of nodes at these positions, each with its edges (target and cost) in order.
    pub fn new(positions: Vec<Vector4>, edges_of_node: &[Vec<(i32, f32)>]) -> Self {
        let mut graph = Self { positions, ..Self::default() };
        for edges in edges_of_node {
            graph.nodes.push(GraphNode { start_edge_index: graph.edges.len() as i32, num_edges: edges.len() as i32 });
            graph.edges.extend(edges.iter().map(|&(target, cost)| GraphEdge { cost, flags: 0, target: target as u32 }));
        }
        graph
    }

    pub fn read(graph: &ObjectGraph, id: ObjectId) -> Result<Self> {
        let record = object(graph, id)?;
        Ok(Self {
            positions: Field::read(record, "positions")?,
            nodes: read_list(record, "nodes", GraphNode::read_fields)?,
            edges: read_list(record, "edges", GraphEdge::read_fields)?,
        })
    }

    pub fn write(&self, graph: &mut ObjectGraph, id: ObjectId) -> Result<()> {
        let node = graph.new_record("hkaiDirectedGraphExplicitCost::Node")?;
        let edge = graph.new_record("hkaiDirectedGraphExplicitCost::Edge")?;
        let record = object_mut(graph, id)?;
        self.positions.write(record, "positions")?;
        write_list(record, "nodes", &self.nodes, &node, GraphNode::write_fields)?;
        write_list(record, "edges", &self.edges, &edge, GraphEdge::write_fields)
    }
}
