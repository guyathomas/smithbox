//! The face tree of a navmesh, through which the game finds the face at a point: finding a file's trees and building one.
//!
//! - Each node's box is stored against its parent's: a byte for each axis, whose high half h and low half l give
//!   min = parent min + h² / 226 × extent and max = parent max − l² / 226 × extent. The root is all zeros: the domain.
//! - An inner node has bit 0x80 of `hi_data` set. Its left child is the next node, and its right one is
//!   ((hi_data & 0x7F) << 16 | lo_data) × 2 nodes further on.
//! - A leaf holds its face's index in the same 23 bits.

use sb_havok::{HavokDocument, ObjectGraph, ObjectId};
use sb_hkgeom::nav::{self, Aabb, FaceTree, NavMesh, NavTreeNode};
use sb_io::{Result, Vector3, Vector4};
use sb_recast::sort_unstable_dotnet;

use super::{compare_floats, NavMeshExt};

const SCALE: f32 = 226.0;

/// The navmeshes of a file. The game's files have one.
pub fn meshes(objects: &ObjectGraph) -> impl Iterator<Item = ObjectId> + '_ {
    objects.objects_of("hkaiNavMesh").map(|(id, _)| id)
}

/// The first navmesh of a file, for files that must have one.
pub(crate) fn first_mesh(objects: &ObjectGraph) -> Result<ObjectId> {
    meshes(objects).next().ok_or_else(|| sb_io::Error::invalid_data("The file has no navmesh."))
}

/// The root of a file, if it is a list of named objects.
pub(crate) fn root_container(document: &HavokDocument) -> Option<ObjectId> {
    let root = document.objects.get(document.root)?;
    root.ty().is_a("hkRootLevelContainer").then_some(document.root)
}

/// The face trees of a file that index one of its meshes, each with nodes to hold: 2018's query mediators that name the
/// mesh, 2019's cached face iterator of the mesh itself, and 2014's bare tree next to the file's one mesh.
pub fn trees_of(document: &HavokDocument, mesh: ObjectId) -> Result<Vec<ObjectId>> {
    let objects = &document.objects;
    let mut trees = Vec::new();
    for mediator in nav::query_mediators(objects) {
        if nav::mediator_nav_mesh(objects, mediator)? == Some(mesh) {
            trees.extend(nav::mediator_face_tree(objects, mediator)?.filter(|&tree| has_nodes(objects, tree)));
        }
    }
    let mut others = Vec::from_iter(nav::cached_face_tree(objects, mesh)?);
    if let Some(root) = root_container(document).filter(|_| meshes(objects).take(2).count() == 1) {
        others.extend(nav::loose_face_trees(objects, root)?);
    }
    for tree in others {
        if has_nodes(objects, tree) && !trees.contains(&tree) {
            trees.push(tree);
        }
    }
    Ok(trees)
}

/// Whether a tree has an object that can hold its nodes.
pub(crate) fn has_nodes(objects: &ObjectGraph, tree: ObjectId) -> bool {
    objects.get(tree).is_some_and(|tree| matches!(tree.pointer("treePtr"), Ok(Some(_))))
}

/// The bounds of each face, from its corners.
pub fn face_bounds(mesh: &NavMesh) -> Result<Vec<(Vector3, Vector3)>> {
    (0..mesh.faces.len()).map(|face| Ok(bounds(mesh.face_corners(face)?.into_iter().map(|c| (c, c))))).collect()
}

fn bounds(boxes: impl Iterator<Item = (Vector3, Vector3)>) -> (Vector3, Vector3) {
    let empty = (Vector3::splat(f32::MAX), Vector3::splat(f32::MIN));
    boxes.fold(empty, |(min, max), (a, b)| (min.min(a), max.max(b)))
}

struct Node {
    min: Vector3,
    max: Vector3,
    content: Content,
}

enum Content {
    Face(usize),
    Children(Box<[Node; 2]>),
}

/// Builds the face tree of a mesh: a binary tree with one face per leaf, split at the median of the longest axis of the
/// face centres. Each box is rounded outwards, so it always holds its faces.
pub fn build(mesh: &NavMesh) -> Result<FaceTree> {
    let bounds = face_bounds(mesh)?;
    // An empty tree keeps the zero domain a new tree has
    if bounds.is_empty() {
        return Ok(FaceTree::default());
    }
    let root = split(&bounds, &mut Vec::from_iter(0..bounds.len()));
    let mut nodes = Vec::with_capacity(2 * bounds.len() - 1);
    encode(&mut nodes, &root, root.min, root.max, true);
    let corner = |v: Vector3| Vector4::new(v.x, v.y, v.z, 1.0);
    Ok(FaceTree { domain: Aabb { min: corner(root.min), max: corner(root.max) }, nodes })
}

fn split(face_bounds: &[(Vector3, Vector3)], faces: &mut [usize]) -> Node {
    let (min, max) = bounds(faces.iter().map(|&face| face_bounds[face]));
    if let &mut [face] = faces {
        return Node { min, max, content: Content::Face(face) };
    }

    let centres = faces.iter().map(|&face| (face_bounds[face].0 + face_bounds[face].1) / 2.0);
    let (centre_min, centre_max) = bounds(centres.map(|c| (c, c)));
    let extent = centre_max - centre_min;
    let axis = if extent.x >= extent.y && extent.x >= extent.z {
        |v: Vector3| v.x
    } else if extent.y >= extent.z {
        |v: Vector3| v.y
    } else {
        |v: Vector3| v.z
    };
    let centre = |face: usize| axis(face_bounds[face].0) + axis(face_bounds[face].1);
    sort_unstable_dotnet(faces, |&a, &b| compare_floats(centre(a), centre(b)).is_lt());

    let (left, right) = faces.split_at_mut(faces.len() / 2);
    let children = Box::new([split(face_bounds, left), split(face_bounds, right)]);
    Node { min, max, content: Content::Children(children) }
}

/// One axis of a box within its parent's, rounded outwards: min down, max up.
fn compress(min: f32, max: f32, parent_min: f32, parent_max: f32) -> u8 {
    let extent = parent_max - parent_min;
    if extent <= 0.0 {
        return 0;
    }
    let norm = SCALE / extent;
    let half = |distance: f32| (distance * norm).max(0.0).sqrt().floor().min(15.0) as u8;
    half(min - parent_min) << 4 | half(parent_max - max)
}

fn decompress(xyz: [u8; 3], parent_min: Vector3, parent_max: Vector3) -> (Vector3, Vector3) {
    let extent = parent_max - parent_min;
    let square = |half: u8| (i32::from(half) * i32::from(half)) as f32 / SCALE;
    let [low, high] = [|byte: u8| byte >> 4, |byte: u8| byte & 0xF]
        .map(|half| Vector3::new(square(half(xyz[0])), square(half(xyz[1])), square(half(xyz[2]))));
    (parent_min + low * extent, parent_max - high * extent)
}

fn encode(nodes: &mut Vec<NavTreeNode>, node: &Node, parent_min: Vector3, parent_max: Vector3, is_root: bool) {
    let index = nodes.len();
    let mut stored = NavTreeNode::default();
    if !is_root {
        stored.xyz = [
            compress(node.min.x, node.max.x, parent_min.x, parent_max.x),
            compress(node.min.y, node.max.y, parent_min.y, parent_max.y),
            compress(node.min.z, node.max.z, parent_min.z, parent_max.z),
        ];
    }
    nodes.push(stored);

    let (data, inner) = match &node.content {
        Content::Face(face) => (*face, 0),
        Content::Children(children) => {
            // The children are encoded within the box as stored, not as built
            let (min, max) = decompress(stored.xyz, parent_min, parent_max);
            encode(nodes, &children[0], min, max, false);
            // An even number: a binary tree with one face per leaf has an odd number of nodes
            let offset = (nodes.len() - index) / 2;
            encode(nodes, &children[1], min, max, false);
            (offset, 0x80)
        }
    };
    nodes[index].lo_data = data as u16;
    nodes[index].hi_data = (data >> 16) as u8 & 0x7F | inner;
}
