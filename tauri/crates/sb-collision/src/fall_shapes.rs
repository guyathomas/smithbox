//! Fall protection walls as the bodies of a physics scene: hk2018 (ER, NR, DB_NT) has a body per wall run with an
//! extern mesh, AC6 (hk2019) one body with a compound of them all.

use std::collections::VecDeque;

use sb_havok::{HavokDocument, HavokSdk, ObjectGraph, ObjectId, Record, Value};
use sb_io::{Error, Quaternion, Result, Vector3, Vector4};

use crate::fall_walls::WallBody;
use crate::{compare, corners};

/// The wall height of every wall in ER's and NR's fall protection files.
pub const GAME_WALL_HEIGHT: f32 = 1.8;
/// The wall height of every wall in AC6's.
pub const GAME_WALL_HEIGHT_AC6: f32 = 10.0;

/// The motion properties of a body with none, as those of ER, NR and AC6. DB_NT's are 0.
pub const NO_MOTION_PROPERTIES: u16 = 0xFFFF;

/// hknpShape::FlagsEnum::IS_COMPOSITE_SHAPE
const COMPOSITE_SHAPE: u32 = 4;
/// hknpCollisionDispatchType::COMPOSITE
const COMPOSITE_DISPATCH: u32 = 3;
/// hknpCompoundShapeBoundingVolumeType::SIMD_TREE
const SIMD_TREE: u32 = 2;

/// The least and greatest corner of a box.
type Bounds = (Vector3, Vector3);

const EMPTY: Bounds = (Vector3::splat(f32::MAX), Vector3::splat(f32::MIN));

fn union(a: Bounds, b: Bounds) -> Bounds {
    (a.0.min(b.0), a.1.max(b.1))
}

fn is_2019(graph: &ObjectGraph) -> bool {
    HavokSdk::from_version_string(graph.registry().sdk_version()) == HavokSdk::Hk2019
}

/// The physics systems of a file's physics scene, or none if it isn't a scene of hk2018 or hk2019.
fn systems(document: &HavokDocument) -> Result<Vec<Option<ObjectId>>> {
    let graph = &document.objects;
    let sdk = HavokSdk::from_version_string(graph.registry().sdk_version());
    let root = document.root();
    if !matches!(sdk, HavokSdk::Hk2018 | HavokSdk::Hk2019) || !root.ty().is_a("hkRootLevelContainer") {
        return Ok(Vec::new());
    }
    for variant in root.list::<Record>("namedVariants")? {
        let object = variant.pointer("variant")?.and_then(|id| graph.get(id));
        if let Some(scene) = object.filter(|object| object.ty().is_a("hknpPhysicsSceneData")) {
            let system = |value: &Value| if let Value::Pointer(id) = value { *id } else { None };
            return Ok(scene.list::<Value>("systemDatas")?.iter().map(system).collect());
        }
    }
    Ok(Vec::new())
}

/// The physics system of a fall protection file, whose `bodyCinfos` are the walls: the first of its physics scene.
pub fn system(document: &HavokDocument) -> Result<Option<ObjectId>> {
    Ok(systems(document)?.first().copied().flatten())
}

/// Whether a file can be the base of a new fall protection file: a physics scene with a single system.
pub fn is_template(document: &HavokDocument) -> Result<bool> {
    Ok(matches!(systems(document)?[..], [Some(_)]))
}

/// The bodies of walls, to go in a system's `bodyCinfos`: one per wall run, or in AC6 one for all, which always has
/// [`NO_MOTION_PROPERTIES`].
pub fn make_bodies(
    graph: &mut ObjectGraph,
    walls: &[WallBody],
    collision_filter: u32,
    motion_properties: u16,
) -> Result<Vec<Record>> {
    if is_2019(graph) {
        let compound = make_compound(graph, walls)?;
        return Ok(vec![make_body(graph, compound, collision_filter, NO_MOTION_PROPERTIES)?]);
    }
    let body = |wall: &WallBody| {
        let shape = make_extern_mesh(graph, &wall.vertices, &wall.triangles)?;
        make_body(graph, shape, collision_filter, motion_properties)
    };
    walls.iter().map(body).collect()
}

/// A static, unnamed body at the origin. The games' collision filters are 0 or 1 (ER's legacy dungeons only use 1).
fn make_body(graph: &ObjectGraph, shape: ObjectId, collision_filter: u32, motion_properties: u16) -> Result<Record> {
    let mut id = graph.new_record("hknpBodyId")?;
    id.set("serialAndIndex", 0x00FF_FFFFu32)?;
    let mut body = graph.new_record("hknpPhysicsSystemData::bodyCinfoWithAttachment")?;
    body.set("shape", shape)?;
    body.set("collisionFilterInfo", collision_filter)?;
    body.set("orientation", Quaternion::IDENTITY)?;
    body.set("mass", -1.0f32)?;
    body.set("motionPropertiesId", motion_properties)?;
    body.set("desiredBodyId", id)?;
    body.set("motionId", 0x7FFF_FFFFu32)?;
    body.set("attachedBody", -1)?;
    Ok(body)
}

/// An extern mesh of the triangles as the games' fall protection files hold them: vertices with w 1, triangles without a
/// material, a shape key bit more than the triangle count's bit length, and a compact simd tree. AC6's are mutable.
fn make_extern_mesh(graph: &mut ObjectGraph, vertices: &[Vector3], triangles: &[[i32; 3]]) -> Result<ObjectId> {
    let is_2019 = is_2019(graph);
    let tree = make_tree(graph, "hkcdSimdTree", &triangle_boxes(vertices, triangles)?)?;
    let records = triangles.iter().map(|corners| {
        let mut triangle = graph.new_record("hkGeometry::Triangle")?;
        for (field, &corner) in ["a", "b", "c"].into_iter().zip(corners) {
            triangle.set(field, corner)?;
        }
        triangle.set("material", -1)?;
        Ok(triangle)
    });
    let records = records.collect::<Result<Vec<_>>>()?;
    let key_bits = bit_length(triangles.len()) + 1;

    let geometry = graph.create("hkGeometry")?;
    graph[geometry].set("vertices", vertices.iter().map(|v| v.extend(1.0)).collect::<Vec<_>>())?;
    graph[geometry].set("triangles", records)?;
    let holder = graph.create("hknpDefaultExternMeshShapeGeometry")?;
    graph[holder].set("geometry", geometry)?;
    let data = graph.create("hknpExternMeshShapeData")?;
    graph[data].set("simdTree", tree)?;

    let mut shape = composite(graph, "hknpExternMeshShape", if is_2019 { 9 } else { 10 }, key_bits)?;
    shape.set("geometry", holder)?;
    shape.set("boundingVolumeData", data)?;
    if is_2019 {
        shape.set("isMutable", true)?;
    }
    Ok(graph.add(shape))
}

/// What extern meshes and compounds have in common.
fn composite(graph: &ObjectGraph, class: &str, ty: u32, key_bits: u32) -> Result<Record> {
    let mut shape = graph.new_record(class)?;
    shape.set("flags", COMPOSITE_SHAPE)?;
    shape.set("type", ty)?;
    shape.set("dispatchType", COMPOSITE_DISPATCH)?;
    shape.set("numShapeKeyBits", key_bits)?;
    shape.set("shapeTagCodecInfo", u32::MAX)?;
    Ok(shape)
}

/// AC6's compound of wall runs: one instance per run with an identity transform, key bits of the instance count's bit
/// length, the estimated key count the sum of each instance's key space, the box of the instances (its bounding radius
/// half its diagonal), and a compact simd tree whose points are each instance's min + max.
fn make_compound(graph: &mut ObjectGraph, walls: &[WallBody]) -> Result<ObjectId> {
    // The w slots of an instance's transform and of the tree's points hold small integers above 0.5's bits: the
    // transform's first row 64, its translation and the point the instance's index
    let half_plus = |n: usize| f32::from_bits(0.5f32.to_bits().wrapping_add(n as u32));

    let mut elements = Vec::with_capacity(walls.len());
    let mut boxes = Vec::with_capacity(walls.len());
    let mut key_count = 0i32;
    for (i, wall) in walls.iter().enumerate() {
        let shape = make_extern_mesh(graph, &wall.vertices, &wall.triangles)?;
        key_count = key_count.wrapping_add(1i32.wrapping_shl(bit_length(wall.triangles.len()) + 1));

        let mut element = graph.new_record("hkFreeListArrayElement<hknpShapeInstance>")?;
        let transform = [
            Vector4::new(1.0, 0.0, 0.0, half_plus(64)),
            Vector4::UNIT_Y,
            Vector4::UNIT_Z,
            Vector4::new(0.0, 0.0, 0.0, half_plus(i)),
        ];
        element.set("transform", transform)?;
        element.set("scale", Vector4::ONE)?;
        element.set("shape", shape)?;
        element.set("shapeTag", 0xFFFFu16)?;
        element.set("destructionTag", 0xFFFFu16)?;
        elements.push(element);
        boxes.push(wall.vertices.iter().fold(EMPTY, |bounds, &v| union(bounds, (v, v))));
    }

    let mut instances = graph.new_record("hkFreeListArray<hknpShapeInstance, 8>")?;
    instances.set("firstFree", -1)?;
    instances.set("numAllocated", count(walls.len())?)?;
    instances.set("elements", elements)?;

    let (min, max) = if boxes.is_empty() { Default::default() } else { boxes.iter().copied().fold(EMPTY, union) };
    let mut aabb = graph.new_record("hkAabb")?;
    aabb.set("min", min.extend(0.0))?;
    aabb.set("max", max.extend(0.0))?;

    let mut tree = make_tree(graph, "hknpCompoundShapeSimdTree", &boxes)?;
    let points = boxes.iter().enumerate().map(|(i, (min, max))| (*min + *max).extend(half_plus(i)));
    tree.set("points", points.collect::<Vec<_>>())?;
    let mut data = graph.new_record("hknpCompoundShapeData")?;
    data.set("type", SIMD_TREE)?;
    data.set("simdTree", tree)?;

    let mut shape = composite(graph, "hknpCompoundShape", 11, bit_length(walls.len()))?;
    shape.set("instances", instances)?;
    shape.set("aabb", aabb)?;
    shape.set("boundingRadius", (max - min).length() / 2.0)?;
    shape.set("isMutable", true)?;
    shape.set("estimatedNumShapeKeys", key_count)?;
    shape.set("boundingVolumeData", data)?;
    Ok(graph.add(shape))
}

fn bit_length(n: usize) -> u32 {
    usize::BITS - n.leading_zeros()
}

fn count(n: usize) -> Result<u32> {
    u32::try_from(n).map_err(|_| Error::invalid_data("There are too many triangles."))
}

/// The box of each triangle.
fn triangle_boxes(vertices: &[Vector3], triangles: &[[i32; 3]]) -> Result<Vec<Bounds>> {
    let bounds = |&triangle: &[i32; 3]| {
        let [a, b, c] = corners(triangle, vertices.len())?.map(|corner| vertices[corner]);
        Ok((a.min(b.min(c)), a.max(b.max(c))))
    };
    triangles.iter().map(bounds).collect()
}

/// A compact simd tree over items with these boxes.
fn make_tree(graph: &ObjectGraph, class: &str, boxes: &[Bounds]) -> Result<Record> {
    let node = |source: TreeNode| {
        let mut node = graph.new_record("hkcdSimdTree::Node")?;
        node.set("isLeaf", source.is_leaf)?;
        node.set("data", source.data.to_vec())?;
        let bounds = source.lanes.map(|lane| lane.unwrap_or(EMPTY));
        let mut set = |field, value: fn(&Bounds) -> f32| {
            let [x, y, z, w] = [0, 1, 2, 3].map(|lane| value(&bounds[lane]));
            node.set(field, Vector4::new(x, y, z, w))
        };
        set("lx", |b| b.0.x)?;
        set("hx", |b| b.1.x)?;
        set("ly", |b| b.0.y)?;
        set("hy", |b| b.1.y)?;
        set("lz", |b| b.0.z)?;
        set("hz", |b| b.1.z)?;
        Ok(node)
    };
    let nodes = tree_nodes(boxes)?.into_iter().map(node).collect::<Result<Vec<_>>>()?;
    let mut tree = graph.new_record(class)?;
    tree.set("isCompact", true)?;
    tree.set("nodes", nodes)?;
    Ok(tree)
}

/// A node of a compact simd tree: the four lanes' child nodes (0 for none) or items (0xFFFFFFFF for none), and the box
/// of what each lane holds.
#[derive(Debug, Clone, PartialEq)]
struct TreeNode {
    is_leaf: bool,
    data: [u32; 4],
    lanes: [Option<Bounds>; 4],
}

impl TreeNode {
    fn empty(is_leaf: bool) -> Self {
        Self { is_leaf, data: [if is_leaf { u32::MAX } else { 0 }; 4], lanes: [None; 4] }
    }
}

/// The nodes of a compact four-wide tree, laid out as the games': node 0 is an empty sentinel, node 1 the root (never a
/// leaf), and the rest follow breadth first.
fn tree_nodes(boxes: &[Bounds]) -> Result<Vec<TreeNode>> {
    let centers: Vec<_> = boxes.iter().map(|(min, max)| (*min + *max) * 0.5).collect();
    let mut nodes = vec![TreeNode::empty(false), TreeNode::empty(false)];
    let mut pending = VecDeque::from([(1, (0..boxes.len()).collect::<Vec<_>>())]);

    while let Some((index, items)) = pending.pop_front() {
        if nodes[index].is_leaf {
            for (lane, item) in items.into_iter().enumerate() {
                nodes[index].data[lane] = count(item)?;
                nodes[index].lanes[lane] = Some(boxes[item]);
            }
            continue;
        }
        for (lane, group) in split(items, &centers).into_iter().enumerate() {
            nodes[index].data[lane] = count(nodes.len())?;
            nodes[index].lanes[lane] = Some(group.iter().map(|&item| boxes[item]).fold(EMPTY, union));
            pending.push_back((nodes.len(), group.clone()));
            nodes.push(TreeNode::empty(group.len() <= 4));
        }
    }
    Ok(nodes)
}

/// The children of an inner node: the items sorted along the longest side of their centres, cut into up to four runs
/// that each hold whole leaves of four, as evenly as they go.
fn split(mut items: Vec<usize>, centers: &[Vector3]) -> Vec<Vec<usize>> {
    let (min, max) = items.iter().map(|&item| (centers[item], centers[item])).fold(EMPTY, union);
    let size = max - min;
    let along = |item: usize| {
        let center = centers[item];
        if size.x >= size.y && size.x >= size.z {
            center.x
        } else if size.y >= size.z {
            center.y
        } else {
            center.z
        }
    };
    items.sort_by(|&a, &b| compare(along(a).into(), along(b).into()));

    let leaves = items.len().div_ceil(4);
    let children = leaves.min(4);
    let mut rest = items.into_iter();
    let group = |child| {
        let leaves = leaves / children + usize::from(child < leaves % children);
        rest.by_ref().take(4 * leaves).collect()
    };
    (0..children).map(group).collect()
}
