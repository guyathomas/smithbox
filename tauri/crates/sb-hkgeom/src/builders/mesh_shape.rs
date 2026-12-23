//! Puts a [`MeshBuild`] into the shape objects of an SDK: an fsnpCustomParamCompressedMeshShape, its data and its
//! FromSoftware parameters. The games of 2014 to 2019 have these shapes, except DS2S, whose meshes [`hkp`](super::hkp)
//! makes.
//!
//! What the SDKs do differently:
//!
//! - 2014 and 2016 pack the counts of a section into the start indices (`count | first << 8`).
//! - 2014's SIMD tree is a stub of two empty nodes, since those games query the mesh tree. 2016 stores
//!   `value << 1 | is leaf` in its nodes, and 2018 and 2019 the value alone, next to a field for the flag.
//! - 2014 has a bit per primitive that tells whether a quad is flat, and an empty map of welded edges.
//! - Whether a triangle is interior is only a hint for welding. None is marked.

use sb_havok::{HavokSdk, ObjectGraph, ObjectId, Record};
use sb_io::{Error, Result, Vector4};

use super::compressed_mesh::{Bounds, MeshBuild, Section};

/// A shape's `flags` value for one that is made of others, which meshes are.
pub const IS_COMPOSITE_SHAPE: u16 = 1 << 2;
/// A shape's `flags` value that DS3's meshes have, but BB's don't.
pub const NO_GET_SHAPE_KEYS_ON_SPU: u16 = 1 << 9;

/// What the games of 2014 set differently on their meshes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Variant2014 {
    pub convex_radius: f32,
    pub flags: u16,
}

impl Variant2014 {
    pub const DS3: Self = Self { convex_radius: 0.01, flags: IS_COMPOSITE_SHAPE | NO_GET_SHAPE_KEYS_ON_SPU };
    pub const BB: Self = Self { convex_radius: 0.0, flags: IS_COMPOSITE_SHAPE };
}

/// The number each SDK's parameters start with.
const PARAM_VERSION: u32 = 0x10_0000;

/// Adds the shape of a compressed mesh, in the classes of the graph's SDK. It has no user data or properties.
/// `flags_2014` are the shape's flags in 2014 (see [`Variant2014`]): the later SDKs have only one for meshes.
///
/// Fails without adding anything if the SDK has no compressed meshes.
pub fn add_compressed_mesh(graph: &mut ObjectGraph, mesh: &MeshBuild, flags_2014: u16) -> Result<ObjectId> {
    let version = graph.registry().sdk_version();
    let sdk = HavokSdk::from_version_string(version);
    if !matches!(sdk, HavokSdk::Hk2014 | HavokSdk::Hk2016 | HavokSdk::Hk2018 | HavokSdk::Hk2019) {
        return Err(Error::unsupported(format!("Havok {version} has no FromSoftware compressed meshes.")));
    }

    let mut data = graph.new_record("hknpCompressedMeshShapeData")?;
    set_mesh_tree(data.record_mut("meshTree")?, mesh, sdk)?;
    set_simd_tree(data.record_mut("simdTree")?, mesh, sdk)?;
    if has_newer_trees(sdk) {
        data.set("hasSimdTree", true)?;
    }
    let mut param = graph.new_record("fsnpCustomMeshParameter")?;
    set_param(&mut param, mesh)?;

    let mut shape = graph.new_record("fsnpCustomParamCompressedMeshShape")?;
    shape.set("flags", if sdk == HavokSdk::Hk2014 { flags_2014 } else { IS_COMPOSITE_SHAPE })?;
    shape.set("numShapeKeyBits", mesh.bits_per_key)?;
    shape.set("dispatchType", 3)?; // COMPOSITE
    shape.set("convexRadius", mesh.convex_radius)?;
    shape.set("shapeTagCodecInfo", u32::MAX)?;
    set_bits(&mut shape, "triangleIsInterior", mesh.max_key_value.saturating_add(1))?;
    shape.set("triangleIndexToShapeKey", mesh.stored_keys().collect::<Vec<u32>>())?;
    if sdk == HavokSdk::Hk2014 {
        shape.record_mut("edgeWeldingMap")?.set("secondaryKeyMask", u32::MAX)?;
        set_bits(&mut shape, "quadIsFlat", (mesh.max_key_value >> 1) + 1)?;
    } else {
        // COMPRESSED_MESH, which 2019 numbers differently
        shape.set("type", if sdk == HavokSdk::Hk2019 { 8 } else { 9 })?;
    }

    shape.set("data", graph.add(data))?;
    shape.set("pParam", graph.add(param))?;
    Ok(graph.add(shape))
}

/// Whether the SDK's trees and sections have a field for each value, instead of packing some together.
fn has_newer_trees(sdk: HavokSdk) -> bool {
    matches!(sdk, HavokSdk::Hk2018 | HavokSdk::Hk2019)
}

fn set_mesh_tree(tree: &mut Record, mesh: &MeshBuild, sdk: HavokSdk) -> Result<()> {
    set_domain(tree, mesh.domain, mesh.convex_radius)?;
    tree.set("numPrimitiveKeys", count(mesh.triangle_keys.len())?)?;
    tree.set("bitsPerKey", mesh.bits_per_key)?;
    tree.set("maxKeyValue", mesh.max_key_value)?;
    tree.set("packedVertices", mesh.packed_vertices.clone())?;
    tree.set("sharedVertices", mesh.shared_vertices.clone())?;
    tree.set("sharedVerticesIndex", mesh.shared_vertices_index.clone())?;
    set_list(tree, "nodes", &mesh.tree_nodes, |node, from| {
        node.set("xyz", from.xyz.to_vec())?;
        node.set("hiData", from.hi_data)?;
        node.set("loData", from.lo_data)
    })?;
    set_list(tree, "primitives", &mesh.primitives, |primitive, from| primitive.set("indices", from.to_vec()))?;
    set_list(tree, "sections", &mesh.sections, |section, from| {
        set_domain(section, from.domain, mesh.convex_radius)?;
        set_section(section, from, sdk)
    })?;
    // One run of each section, over all of its primitives
    set_list(tree, "primitiveDataRuns", &mesh.sections, |run, section| {
        if has_newer_trees(sdk) {
            run.set("value", u16::MAX)?;
        } else {
            run.record_mut("value")?.set("data", u16::MAX)?;
        }
        run.set("count", section.num_primitives)
    })
}

fn set_section(section: &mut Record, from: &Section, sdk: HavokSdk) -> Result<()> {
    section.set("codecParms", from.codec_parms.to_vec())?;
    section.set("numPackedVertices", from.num_packed_vertices)?;
    section.set("leafIndex", from.leaf_index)?;
    set_list(section, "nodes", &from.nodes, |node, from| {
        node.set("xyz", from.xyz.to_vec())?;
        node.set("data", from.data)
    })?;

    if has_newer_trees(sdk) {
        section.set("firstPackedVertexIndex", from.first_packed_vertex_index)?;
        section.set("firstSharedVertexIndex", from.first_shared_vertex_index)?;
        section.set("firstPrimitiveIndex", from.first_primitive_index)?;
        section.set("firstDataRunIndex", from.first_data_run_index)?;
        section.set("numPrimitives", from.num_primitives)?;
        return section.set("numDataRuns", 1);
    }
    section.set("firstPackedVertex", from.first_packed_vertex_index)?;
    section.set("numSharedIndices", from.num_shared_indices)?;
    let mut set_run =
        |field, count: u8, first: u32| section.record_mut(field)?.set("data", first << 8 | u32::from(count));
    set_run("sharedVertices", from.num_packed_vertices, from.first_shared_vertex_index)?;
    set_run("primitives", from.num_primitives, from.first_primitive_index)?;
    set_run("dataRuns", 1, from.first_data_run_index)
}

fn set_simd_tree(tree: &mut Record, mesh: &MeshBuild, sdk: HavokSdk) -> Result<()> {
    if sdk == HavokSdk::Hk2014 {
        return set_list(tree, "nodes", 0..2, |node, _| set_simd_bounds(node, &[Bounds::EMPTY; 4]));
    }
    let newer = has_newer_trees(sdk);
    if newer {
        tree.set("isCompact", true)?;
    }
    set_list(tree, "nodes", &mesh.simd_nodes, |node, from| {
        set_simd_bounds(node, &from.bounds)?;
        if newer {
            node.set("isLeaf", from.is_leaf)?;
            return node.set("data", from.data.to_vec());
        }
        let lanes = from.bounds.iter().zip(from.data).map(|(bounds, data)| {
            let is_empty = bounds.min.x > bounds.max.x;
            if is_empty {
                0
            } else {
                data << 1 | u32::from(from.is_leaf)
            }
        });
        node.set("data", lanes.collect::<Vec<u32>>())
    })
}

fn set_simd_bounds(node: &mut Record, bounds: &[Bounds; 4]) -> Result<()> {
    let vector = |[x, y, z, w]: [f32; 4]| Vector4::new(x, y, z, w);
    node.set("lx", vector(bounds.map(|b| b.min.x)))?;
    node.set("hx", vector(bounds.map(|b| b.max.x)))?;
    node.set("ly", vector(bounds.map(|b| b.min.y)))?;
    node.set("hy", vector(bounds.map(|b| b.max.y)))?;
    node.set("lz", vector(bounds.map(|b| b.min.z)))?;
    node.set("hz", vector(bounds.map(|b| b.max.z)))
}

fn set_param(param: &mut Record, mesh: &MeshBuild) -> Result<()> {
    param.set("version", PARAM_VERSION)?;
    param.set("vertexDataStride", 1)?;
    set_list(param, "triangleDataArray", &mesh.triangle_params, |triangle, from| {
        triangle.set("primitiveDataIndex", from.material_group_index)?;
        triangle.set("triangleDataIndex", from.triangle_index)?;
        triangle.set("vertexIndexA", from.vertex_a)?;
        triangle.set("vertexIndexB", from.vertex_b)?;
        triangle.set("vertexIndexC", from.vertex_c)
    })?;
    set_list(param, "primitiveDataArray", &mesh.material_groups, |group, from| {
        group.set("vertexData", vec![0xFFu8; from.vertex_count as usize])?;
        group.set("materialNameData", from.material_id)
    })
}

/// The box, with the convex radius in the fourth components.
fn set_domain(owner: &mut Record, bounds: Bounds, radius: f32) -> Result<()> {
    let domain = owner.record_mut("domain")?;
    domain.set("min", bounds.min.extend(1.0 - radius))?;
    domain.set("max", bounds.max.extend(1.0 + radius))
}

/// Sets an hkBitField to a number of zeroes.
fn set_bits(owner: &mut Record, field: &str, bits: u32) -> Result<()> {
    let storage = owner.record_mut(field)?.record_mut("storage")?;
    storage.set("words", vec![0u32; bits.div_ceil(32) as usize])?;
    storage.set("numBits", bits)
}

/// Sets a list of structs to one for each item.
fn set_list<T>(
    owner: &mut Record,
    field: &str,
    items: impl IntoIterator<Item = T>,
    set: impl Fn(&mut Record, T) -> Result<()>,
) -> Result<()> {
    let ty = owner.ty();
    let member = ty.field_index(field).and_then(|index| ty.fields().get(index));
    let element = member.and_then(|member| ty.field_type(member).inherited_sub_type());
    let new = Record::new(element.ok_or_else(|| Error::invalid_operation(format!("{ty} has no list \"{field}\".")))?)?;
    let records = items.into_iter().map(|item| {
        let mut record = new.clone();
        set(&mut record, item)?;
        Ok(record)
    });
    owner.set(field, records.collect::<Result<Vec<Record>>>()?)
}

fn count(length: usize) -> Result<i32> {
    i32::try_from(length).map_err(|_| Error::invalid_operation("The mesh has too many triangles."))
}
