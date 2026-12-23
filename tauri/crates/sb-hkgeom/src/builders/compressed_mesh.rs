//! Makes the data of a FromSoftware compressed mesh from triangles (`HavokCompressedMeshBuilder`). It is the same for
//! every SDK; [`mesh_shape`](super::mesh_shape) puts it into the shape objects of one.
//!
//! The layout is what the games' files hold:
//!
//! - The mesh is split into sections of at most 127 primitives and 255 vertices. Each section has a binary tree of
//!   4-byte boxes over its primitives, and a binary tree of 5-byte boxes runs over the sections.
//! - A vertex of one section is packed (11/11/10 bits, over the box of the section's packed vertices). A vertex of
//!   several is shared (21/21/22 bits, over the mesh's domain), so that the seams between sections match exactly.
//! - A shape key is `section << 8 | primitive << 1 | quad half`.
//! - A tree with four boxes a node, for SIMD, holds the shape keys in its leaves. Node 0 is an empty sentinel and
//!   node 1 the root.
//! - The domains of the mesh and of its sections are larger than the triangles by the convex radius.
//! - The FromSoftware parameters list the triangles in the order they came in, grouped by collision material.
//!
//! Primitives are always single triangles. The games' files also merge pairs into quads, which only saves space.

use std::collections::{HashMap, VecDeque};

use sb_io::{Error, Result, Vector3};

use crate::collision::{decompress_packed_vertex, decompress_shared_vertex};

/// The convex radius of most of ER's map collision, and of the meshes that replace another kind of shape in the games
/// after DS3.
pub const DEFAULT_CONVEX_RADIUS: f32 = 0.015;

const MAX_SECTION_PRIMITIVES: usize = 127;
const MAX_SECTION_VERTICES: usize = 255;

/// The largest step between packed vertices (the games' sections go up to about 2 cm). A section that would need
/// a larger one shares all its vertices instead of being split further, as the games' large sections do.
const MAX_PACKED_STEP: f32 = 0.02;

const MAX_PACKED: Vector3 = Vector3::new(0x7FF as f32, 0x7FF as f32, 0x3FF as f32);
const MAX_SHARED: Vector3 = Vector3::new(0x1F_FFFF as f32, 0x1F_FFFF as f32, 0x3F_FFFF as f32);

/// A box along the axes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bounds {
    pub min: Vector3,
    pub max: Vector3,
}

impl Bounds {
    /// Inside out, so that it adds nothing to a union.
    pub const EMPTY: Self = Self { min: Vector3::splat(f32::MAX), max: Vector3::splat(-f32::MAX) };

    fn of_triangle([a, b, c]: [Vector3; 3]) -> Self {
        Self { min: a.min(b).min(c), max: a.max(b).max(c) }
    }

    fn of_points(points: impl Iterator<Item = Vector3>) -> Self {
        points.fold(Self::EMPTY, |all, point| all.union(Self { min: point, max: point }))
    }

    fn of_triangles(triangles: &[usize], bounds: &[Self]) -> Self {
        triangles.iter().fold(Self::EMPTY, |all, &t| all.union(bounds[t]))
    }

    fn union(self, other: Self) -> Self {
        Self { min: self.min.min(other.min), max: self.max.max(other.max) }
    }

    fn grown(self, radius: f32) -> Self {
        Self { min: self.min - Vector3::splat(radius), max: self.max + Vector3::splat(radius) }
    }

    fn extent(self) -> Vector3 {
        self.max - self.min
    }
}

/// A compressed mesh that isn't a Havok object yet.
#[derive(Debug, Clone, PartialEq)]
pub struct MeshBuild {
    pub convex_radius: f32,
    pub domain: Bounds,
    pub sections: Vec<Section>,
    /// Four vertex indices each, within the section. A triangle repeats its third.
    pub primitives: Vec<[u8; 4]>,
    pub packed_vertices: Vec<u32>,
    pub shared_vertices: Vec<u64>,
    /// Where each section's shared vertices are, past its packed ones.
    pub shared_vertices_index: Vec<u16>,
    /// The tree over the sections.
    pub tree_nodes: Vec<Node5>,
    pub simd_nodes: Vec<SimdNode>,
    /// The bit length of the largest key.
    pub bits_per_key: u32,
    pub max_key_value: u32,
    /// The shape key of each triangle that came in, not shifted.
    pub triangle_keys: Vec<u32>,
    pub material_groups: Vec<MaterialGroup>,
    /// One for each triangle that came in.
    pub triangle_params: Vec<TriangleParam>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Section {
    /// The offset of the packed vertices, then the size of their steps.
    pub codec_parms: [f32; 6],
    pub first_packed_vertex_index: u32,
    pub first_shared_vertex_index: u32,
    pub first_primitive_index: u32,
    pub first_data_run_index: u32,
    pub num_packed_vertices: u8,
    pub num_shared_indices: u8,
    pub num_primitives: u8,
    /// Its node in the tree over the sections.
    pub leaf_index: u16,
    pub domain: Bounds,
    /// The tree over the section's primitives.
    pub nodes: Vec<Node4>,
}

/// A node of a section's tree. Its left child follows it.
///
/// Its box is within that of its parent. How far each side is from the parent's is stored as the square root of a
/// fraction of 226 in 4 bits, the lower side's in the high ones, rounded so that the box only grows. The root stores
/// none, since it has the section's domain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Node4 {
    pub xyz: [u8; 3],
    /// A leaf's primitive times two, or how far away the right child is, with the lowest bit set.
    pub data: u8,
}

/// A node of the tree over the sections: a [`Node4`] with room for larger numbers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Node5 {
    pub xyz: [u8; 3],
    /// With `lo_data`, a leaf's section, or half of how far away the right child is, with the highest bit set.
    pub hi_data: u8,
    pub lo_data: u8,
}

/// Four boxes with a value each: a shape key in a leaf, else the index of a child node. Unused ones are
/// [`Bounds::EMPTY`] and 0.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SimdNode {
    pub is_leaf: bool,
    pub bounds: [Bounds; 4],
    pub data: [u32; 4],
}

/// The triangles of one collision material.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MaterialGroup {
    pub material_id: u32,
    pub vertex_count: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TriangleParam {
    pub material_group_index: u32,
    /// Counted within the group, as the vertices are.
    pub triangle_index: u32,
    pub vertex_a: u32,
    pub vertex_b: u32,
    pub vertex_c: u32,
}

impl MeshBuild {
    /// The shape key of each triangle that came in, as the FromSoftware parameters store it: moved to the top bits,
    /// with the unused ones set. [`shape_key`](crate::collision::shape_key) gives the same.
    pub fn stored_keys(&self) -> impl Iterator<Item = u32> + '_ {
        let unused = 32 - self.bits_per_key;
        self.triangle_keys.iter().map(move |key| key << unused | ((1 << unused) - 1))
    }
}

/// Builds a compressed mesh of triangles, given as three vertex indices each. `materials` has the collision material of
/// each triangle; those past its end get the default one.
///
/// Fails if there are no triangles, if an index has no vertex, or if more vertices would be shared between sections
/// than a compressed mesh can refer to (65536).
///
/// Leave out triangles whose last two indices are the same: they are stored as the games store a convex piece, and in a
/// mesh with more than 1024 shared vertices they can be read as one.
pub fn build(
    vertices: &[Vector3],
    triangles: &[[i32; 3]],
    materials: &[u32],
    default_material: u32,
    convex_radius: f32,
) -> Result<MeshBuild> {
    if triangles.is_empty() {
        return Err(Error::invalid_operation("A compressed mesh needs at least one triangle."));
    }
    let is_vertex = |&index: &i32| usize::try_from(index).is_ok_and(|index| index < vertices.len());
    if let Some(index) = triangles.as_flattened().iter().find(|index| !is_vertex(index)) {
        let error = format!("Triangle index {index} isn't one of the {} vertices.", vertices.len());
        return Err(Error::invalid_operation(error));
    }
    let triangles: &[[u32; 3]] = &triangles.iter().map(|t| t.map(|index| index as u32)).collect::<Vec<_>>();
    let position = |vertex: u32| vertices[vertex as usize];

    let mut bounds: Vec<_> = triangles.iter().map(|t| Bounds::of_triangle(t.map(position))).collect();
    let centroids = triangles.iter().map(|t| {
        let [a, b, c] = t.map(position);
        (a + b + c) / 3.0
    });
    let centroids: Vec<_> = centroids.collect();
    let domain = Bounds::of_points(triangles.as_flattened().iter().map(|&v| position(v))).grown(convex_radius);

    let mut order: Vec<usize> = (0..triangles.len()).collect();
    let mut leaves = Vec::new();
    let mut section_tree = split_sections(&mut order, triangles, &bounds, &centroids, &mut leaves);

    // A vertex of more than one section is shared, as is every vertex of a section too large to pack precisely
    let section_vertices: Vec<_> = leaves.iter().map(|leaf| vertices_of(leaf, triangles)).collect();
    let mut sections_of_vertex = vec![0u32; vertices.len()];
    section_vertices.iter().flatten().for_each(|&v| sections_of_vertex[v as usize] += 1);
    let mut shared_slots: Vec<Option<u16>> = vec![None; vertices.len()];
    let mut shared_vertices = Vec::new();
    for (leaf, used) in leaves.iter().zip(&section_vertices) {
        let step = Bounds::of_triangles(leaf, &bounds).extent() / MAX_PACKED;
        let packable = step.x <= MAX_PACKED_STEP && step.y <= MAX_PACKED_STEP && step.z <= MAX_PACKED_STEP;
        for &v in used {
            let slot = &mut shared_slots[v as usize];
            if slot.is_none() && (!packable || sections_of_vertex[v as usize] > 1) {
                *slot = Some(u16::try_from(shared_vertices.len()).map_err(|_| {
                    Error::invalid_operation(
                        "The mesh has too many vertices shared between sections for a compressed mesh.",
                    )
                })?);
                shared_vertices.push(compress_shared_vertex(position(v), domain));
            }
        }
    }

    let mut mesh = MeshBuild {
        convex_radius,
        domain,
        sections: Vec::with_capacity(leaves.len()),
        primitives: Vec::with_capacity(triangles.len()),
        packed_vertices: Vec::new(),
        shared_vertices,
        shared_vertices_index: Vec::new(),
        tree_nodes: Vec::new(),
        simd_nodes: Vec::new(),
        bits_per_key: 0,
        max_key_value: 0,
        triangle_keys: vec![0; triangles.len()],
        material_groups: Vec::new(),
        triangle_params: Vec::new(),
    };

    // Everything after the compression goes by the decompressed vertices, so that the trees bound what the game reads
    for (s, (leaf, used)) in leaves.into_iter().zip(section_vertices).enumerate() {
        let (packed, shared): (Vec<u32>, Vec<u32>) =
            used.into_iter().partition(|&v| shared_slots[v as usize].is_none());
        let pack_bounds = if packed.is_empty() {
            Bounds::of_triangles(leaf, &bounds)
        } else {
            Bounds::of_points(packed.iter().map(|&v| position(v)))
        };
        let offset = pack_bounds.min;
        let scale = pack_bounds.extent().max(Vector3::splat(1e-4)) / MAX_PACKED;

        let mut section = Section {
            codec_parms: [offset.x, offset.y, offset.z, scale.x, scale.y, scale.z],
            first_packed_vertex_index: mesh.packed_vertices.len() as u32,
            first_shared_vertex_index: mesh.shared_vertices_index.len() as u32,
            first_primitive_index: mesh.primitives.len() as u32,
            first_data_run_index: s as u32,
            num_packed_vertices: packed.len() as u8,
            num_shared_indices: shared.len() as u8,
            num_primitives: leaf.len() as u8,
            leaf_index: 0,
            domain: Bounds::EMPTY,
            nodes: Vec::new(),
        };

        // Each vertex's index in the section, and where it is once decompressed
        let mut local = HashMap::with_capacity(packed.len() + shared.len());
        for v in packed {
            let vertex = compress_packed_vertex(position(v), scale, offset);
            mesh.packed_vertices.push(vertex);
            local.insert(v, (local.len() as u8, decompress_packed_vertex(vertex, scale, offset)));
        }
        for v in shared {
            let slot = shared_slots[v as usize].unwrap_or_default();
            mesh.shared_vertices_index.push(slot);
            let vertex = mesh.shared_vertices[usize::from(slot)];
            local.insert(v, (local.len() as u8, decompress_shared_vertex(vertex, domain.min, domain.max)));
        }
        for &t in &*leaf {
            bounds[t] = Bounds::of_triangle(triangles[t].map(|v| local[&v].1));
        }

        // Sorts the triangles into the order of the tree's leaves, which is that of the primitives
        let tree = split_primitives(leaf, &bounds, &centroids, convex_radius);
        for (p, &t) in leaf.iter().enumerate() {
            let [a, b, c] = triangles[t].map(|v| local[&v].0);
            mesh.primitives.push([a, b, c, c]);
            mesh.triangle_keys[t] = (s as u32) << 8 | (p as u32) << 1;
        }

        // Within the mesh's domain, so that it is inside the root of the tree over the sections
        section.domain = Bounds { min: tree.bounds.min.max(domain.min), max: tree.bounds.max.min(domain.max) };
        section.nodes = tree.compress(section.domain).into_iter().map(Node4::from).collect();
        mesh.sections.push(section);
    }

    section_tree.refit(&mut mesh.sections.iter().map(|s| s.domain));
    for (n, node) in section_tree.compress(domain).into_iter().enumerate() {
        if let Link::Leaf(section) = node.link {
            mesh.sections[section].leaf_index = n as u16;
        }
        mesh.tree_nodes.push(node.into());
    }

    mesh.max_key_value = mesh.triangle_keys.iter().copied().max().unwrap_or(0);
    mesh.bits_per_key = (32 - mesh.max_key_value.leading_zeros()).max(1);
    mesh.simd_nodes = simd_nodes(&mesh.triangle_keys, &bounds, &centroids);
    (mesh.material_groups, mesh.triangle_params) = material_params(triangles, materials, default_material);
    Ok(mesh)
}

/// The vertices some triangles use, each once, in order.
fn vertices_of(some: &[usize], triangles: &[[u32; 3]]) -> Vec<u32> {
    let mut used: Vec<u32> = some.iter().flat_map(|&t| triangles[t]).collect();
    used.sort_unstable();
    used.dedup();
    used
}

/// Sorts triangles by their centroids along the axis on which those are furthest apart. Equal ones keep the order they
/// came in, and NaN is before every number.
fn sort_by_centroid(triangles: &mut [usize], centroids: &[Vector3]) {
    let extent = Bounds::of_points(triangles.iter().map(|&t| centroids[t])).extent();
    let key: fn(Vector3) -> f32 = if extent.x >= extent.y && extent.x >= extent.z {
        |centroid| centroid.x
    } else if extent.y >= extent.z {
        |centroid| centroid.y
    } else {
        |centroid| centroid.z
    };
    triangles.sort_unstable_by(|&a, &b| {
        let (x, y) = (key(centroids[a]), key(centroids[b]));
        x.partial_cmp(&y).unwrap_or_else(|| y.is_nan().cmp(&x.is_nan())).then(a.cmp(&b))
    });
}

/// Splits the triangles in halves until they fit a section, and adds each section's to `leaves`.
fn split_sections<'a>(
    some: &'a mut [usize],
    triangles: &[[u32; 3]],
    bounds: &[Bounds],
    centroids: &[Vector3],
    leaves: &mut Vec<&'a mut [usize]>,
) -> Tree {
    let mut tree = Tree { bounds: Bounds::of_triangles(some, bounds), children: None };
    if some.len() <= MAX_SECTION_PRIMITIVES && vertices_of(some, triangles).len() <= MAX_SECTION_VERTICES {
        leaves.push(some);
        return tree;
    }
    sort_by_centroid(some, centroids);
    let halves = some.split_at_mut(some.len() / 2);
    tree.children =
        Some(Box::new([halves.0, halves.1].map(|half| split_sections(half, triangles, bounds, centroids, leaves))));
    tree
}

/// Splits a section's triangles in halves until they are single.
fn split_primitives(some: &mut [usize], bounds: &[Bounds], centroids: &[Vector3], radius: f32) -> Tree {
    let mut tree = Tree { bounds: Bounds::of_triangles(some, bounds).grown(radius), children: None };
    if some.len() > 1 {
        sort_by_centroid(some, centroids);
        let halves = some.split_at_mut(some.len() / 2);
        tree.children =
            Some(Box::new([halves.0, halves.1].map(|half| split_primitives(half, bounds, centroids, radius))));
    }
    tree
}

/// A binary tree of boxes. Its leaves are numbered from left to right.
struct Tree {
    bounds: Bounds,
    children: Option<Box<[Tree; 2]>>,
}

/// A node of a tree in a list where the left child follows its parent.
struct FlatNode {
    xyz: [u8; 3],
    link: Link,
}

enum Link {
    Leaf(usize),
    /// How far away the right child is. Always even, since a tree with n leaves has 2n - 1 nodes.
    Right(usize),
}

impl Tree {
    /// Gives the leaves other bounds, and the nodes above them the ones that follow.
    fn refit(&mut self, leaves: &mut impl Iterator<Item = Bounds>) {
        match &mut self.children {
            None => self.bounds = leaves.next().unwrap_or(self.bounds),
            Some(children) => {
                children.iter_mut().for_each(|child| child.refit(leaves));
                self.bounds = children[0].bounds.union(children[1].bounds);
            }
        }
    }

    /// Lists the nodes, each box compressed against what its parent's decompresses to. The root's is the domain.
    fn compress(&self, domain: Bounds) -> Vec<FlatNode> {
        fn add(tree: &Tree, xyz: [u8; 3], bounds: Bounds, leaves: &mut usize, nodes: &mut Vec<FlatNode>) {
            let index = nodes.len();
            nodes.push(FlatNode { xyz, link: Link::Leaf(*leaves) });
            let Some(children) = &tree.children else {
                *leaves += 1;
                return;
            };
            for (i, child) in children.iter().enumerate() {
                if i == 1 {
                    nodes[index].link = Link::Right(nodes.len() - index);
                }
                let (xyz, bounds) = compress_box(child.bounds, bounds);
                add(child, xyz, bounds, leaves, nodes);
            }
        }

        let mut nodes = Vec::new();
        add(self, [0; 3], domain, &mut 0, &mut nodes);
        nodes
    }
}

impl From<FlatNode> for Node4 {
    fn from(node: FlatNode) -> Self {
        let data = match node.link {
            Link::Leaf(primitive) => primitive * 2,
            Link::Right(distance) => distance | 1,
        };
        Self { xyz: node.xyz, data: data as u8 }
    }
}

impl From<FlatNode> for Node5 {
    fn from(node: FlatNode) -> Self {
        let (value, flag) = match node.link {
            Link::Leaf(section) => (section, 0),
            Link::Right(distance) => (distance / 2, 0x80),
        };
        // More than 32767 sections don't fit, and wrap around as in C#
        Self { xyz: node.xyz, hi_data: (value >> 8 & 0x7F) as u8 | flag, lo_data: value as u8 }
    }
}

/// Compresses one axis of a box against that of its parent (see [`Node4`]).
fn compress_axis(min: f32, max: f32, parent_min: f32, parent_max: f32) -> u8 {
    let extent = parent_max - parent_min;
    if extent <= 0.0 {
        return 0;
    }
    let per_unit = 226.0 / extent;
    // NaN gives 0
    let root = |distance: f32| ((distance * per_unit).max(0.0).sqrt() as u8).min(15);
    root(min - parent_min) << 4 | root(parent_max - max)
}

fn decompress_axis(value: u8, parent_min: f32, parent_max: f32) -> (f32, f32) {
    let extent = parent_max - parent_min;
    let distance = |root: u8| f32::from(root) * f32::from(root) * (1.0 / 226.0) * extent;
    (parent_min + distance(value >> 4), parent_max - distance(value & 0xF))
}

fn compress_box(bounds: Bounds, parent: Bounds) -> ([u8; 3], Bounds) {
    let Bounds { min, max } = bounds;
    let x = compress_axis(min.x, max.x, parent.min.x, parent.max.x);
    let y = compress_axis(min.y, max.y, parent.min.y, parent.max.y);
    let z = compress_axis(min.z, max.z, parent.min.z, parent.max.z);
    let (min_x, max_x) = decompress_axis(x, parent.min.x, parent.max.x);
    let (min_y, max_y) = decompress_axis(y, parent.min.y, parent.max.y);
    let (min_z, max_z) = decompress_axis(z, parent.min.z, parent.max.z);
    ([x, y, z], Bounds { min: Vector3::new(min_x, min_y, min_z), max: Vector3::new(max_x, max_y, max_z) })
}

impl SimdNode {
    fn new(is_leaf: bool) -> Self {
        Self { is_leaf, bounds: [Bounds::EMPTY; 4], data: [0; 4] }
    }
}

struct SimdTree<'a> {
    bounds: Bounds,
    children: SimdChildren<'a>,
}

enum SimdChildren<'a> {
    /// Up to four triangles.
    Triangles(&'a [usize]),
    /// Up to four trees.
    Trees(Vec<SimdTree<'a>>),
}

/// The nodes of the SIMD tree, level by level.
fn simd_nodes(keys: &[u32], bounds: &[Bounds], centroids: &[Vector3]) -> Vec<SimdNode> {
    let mut order: Vec<usize> = (0..keys.len()).collect();
    let mut root = simd_tree(&mut order, bounds, centroids);
    // The root isn't a leaf even when one leaf holds every triangle
    if let SimdChildren::Triangles(_) = root.children {
        root = SimdTree { bounds: root.bounds, children: SimdChildren::Trees(vec![root]) };
    }

    let mut nodes = vec![SimdNode::new(false)];
    let mut queue = VecDeque::from([root]);
    while let Some(tree) = queue.pop_front() {
        let mut node = SimdNode::new(matches!(tree.children, SimdChildren::Triangles(_)));
        let mut lanes = node.bounds.iter_mut().zip(&mut node.data);
        match tree.children {
            SimdChildren::Triangles(triangles) => {
                for ((lane, data), &t) in lanes.zip(triangles) {
                    (*lane, *data) = (bounds[t], keys[t]);
                }
            }
            SimdChildren::Trees(trees) => {
                for (tree, (lane, data)) in trees.into_iter().zip(&mut lanes) {
                    *lane = tree.bounds;
                    queue.push_back(tree);
                    // Those in the queue come after this node
                    *data = (nodes.len() + queue.len()) as u32;
                }
            }
        }
        nodes.push(node);
    }
    nodes
}

/// Splits triangles into up to four trees. Each but the last holds as many as a full tree does (a power of four), so
/// that nearly every leaf has four triangles, as in the games' files.
fn simd_tree<'a>(some: &'a mut [usize], bounds: &[Bounds], centroids: &[Vector3]) -> SimdTree<'a> {
    let all = Bounds::of_triangles(some, bounds);
    if some.len() <= 4 {
        return SimdTree { bounds: all, children: SimdChildren::Triangles(some) };
    }
    let mut capacity = 4;
    while capacity * 4 < some.len() {
        capacity *= 4;
    }
    sort_by_centroid(some, centroids);
    let trees = some.chunks_mut(capacity).map(|part| simd_tree(part, bounds, centroids)).collect();
    SimdTree { bounds: all, children: SimdChildren::Trees(trees) }
}

/// Groups the triangles by material, in the order the materials come up.
fn material_params(
    triangles: &[[u32; 3]],
    materials: &[u32],
    default_material: u32,
) -> (Vec<MaterialGroup>, Vec<TriangleParam>) {
    #[derive(Default)]
    struct Group {
        material_id: u32,
        /// The indices the vertices have in the group.
        vertices: HashMap<u32, u32>,
        triangle_count: u32,
    }

    let mut group_of_material = HashMap::new();
    let mut groups: Vec<Group> = Vec::new();
    let materials = materials.iter().copied().chain(std::iter::repeat(default_material));
    let params = triangles.iter().zip(materials).map(|(&[a, b, c], material_id)| {
        let g = *group_of_material.entry(material_id).or_insert(groups.len());
        if g == groups.len() {
            groups.push(Group { material_id, ..Group::default() });
        }
        let group = &mut groups[g];
        let mut local = |vertex: u32| {
            let next = group.vertices.len() as u32;
            *group.vertices.entry(vertex).or_insert(next)
        };
        // The games' files number a triangle's new vertices from its last corner to its first
        let (vertex_c, vertex_b, vertex_a) = (local(c), local(b), local(a));
        let triangle_index = group.triangle_count;
        group.triangle_count += 1;
        TriangleParam { material_group_index: g as u32, triangle_index, vertex_a, vertex_b, vertex_c }
    });
    let params = params.collect();
    let groups =
        groups.iter().map(|g| MaterialGroup { material_id: g.material_id, vertex_count: g.vertices.len() as u32 });
    (groups.collect(), params)
}

/// The inverse of [`decompress_shared_vertex`], to the nearest step.
fn compress_shared_vertex(vertex: Vector3, domain: Bounds) -> u64 {
    let step = domain.extent() / MAX_SHARED;
    let x = quantize(vertex.x, domain.min.x, step.x, MAX_SHARED.x);
    let y = quantize(vertex.y, domain.min.y, step.y, MAX_SHARED.y);
    let z = quantize(vertex.z, domain.min.z, step.z, MAX_SHARED.z);
    u64::from(x) | u64::from(y) << 21 | u64::from(z) << 42
}

/// The inverse of [`decompress_packed_vertex`], to the nearest step.
fn compress_packed_vertex(vertex: Vector3, scale: Vector3, offset: Vector3) -> u32 {
    let x = quantize(vertex.x, offset.x, scale.x, MAX_PACKED.x);
    let y = quantize(vertex.y, offset.y, scale.y, MAX_PACKED.y);
    let z = quantize(vertex.z, offset.z, scale.z, MAX_PACKED.z);
    x | y << 11 | z << 22
}

/// The number of steps from an offset, up to a maximum. 0 for NaN, or if the steps have no size.
fn quantize(value: f32, offset: f32, step: f32, max: f32) -> u32 {
    if step <= 0.0 {
        return 0;
    }
    ((value - offset) / step).round_ties_even().clamp(0.0, max) as u32
}
