//! The triangles of a map piece's or object's model, to make collision of.

use sb_assets::flver::{flver0, flver2, LayoutSemantic, LayoutType, Node};
use sb_assets::{Flver0, Flver2};
use sb_containers::{unwrap_dcx, BinderFileHeader, BinderReader, Bnd3Reader, Bnd4Reader, Bxf3, Bxf4, ReadOptions};
use sb_io::encoding::to_lower_invariant;
use sb_io::{Error, Matrix4x4, Result, SoulsFile, Vector3};

/// One mesh of a model.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ModelMesh {
    /// The name of its material, which gives a collision material when it is like `hkm_Name_Property`.
    pub material: String,
    /// Three corners a triangle in the model's space, placed by the mesh's or vertex's node where the mesh is static.
    pub corners: Vec<Vector3>,
}

/// Reads the model of an asset (`m2000B1A10`, `m24_01_00_00_000100`, `o0100`) from the container it is in, or gives
/// None if it isn't there.
///
/// That is a loose FLVER (map pieces of DES, DS1, DS1R and BB), a BND3 (objects of DES, DS1 and DS1R), a BND4 (BB, DS3
/// and later) or a split binder, whose data is read from the path beside it (DS2S's `model/map/m10_02_00_00.mapbhd`).
///
/// `read_file` gives None for a file that doesn't exist. `color_normal_is_node` says whether the W of normals of type
/// [`LayoutType::Color`] is the index of a node, which it is in every game but DS1, DS1R and NR.
pub fn read(
    read_file: impl Fn(&str) -> Result<Option<Vec<u8>>>,
    container_path: &str,
    asset_name: &str,
    color_normal_is_node: bool,
    options: &ReadOptions,
) -> Result<Option<Vec<ModelMesh>>> {
    let Some(model) = find_model(read_file, container_path, asset_name, options)? else { return Ok(None) };
    let model = unwrap_dcx(&model, options)?.0;
    let (is_big_endian, version) = match *model {
        [b'F', b'L', b'V', b'E', b'R', _, endian, _, a, b, c, d, ..] => (endian == b'B', [a, b, c, d]),
        _ => return Ok(None),
    };
    let version = if is_big_endian { i32::from_be_bytes(version) } else { i32::from_le_bytes(version) };
    if version >= 0x20000 {
        from_flver2(&Flver2::from_bytes_with(&model, options.ignore_asserts)?, color_normal_is_node).map(Some)
    } else {
        from_flver0(&Flver0::from_bytes_with(&model, options.ignore_asserts)?).map(Some)
    }
}

/// The model file, out of its container.
fn find_model(
    read_file: impl Fn(&str) -> Result<Option<Vec<u8>>>,
    container_path: &str,
    asset_name: &str,
    options: &ReadOptions,
) -> Result<Option<Vec<u8>>> {
    if container_path.is_empty() {
        return Ok(None);
    }
    let Some(data) = read_file(container_path)? else { return Ok(None) };

    if let Some(base) = strip_suffix_ignoring_case(container_path, "bhd") {
        let Some(bdt) = read_file(&format!("{base}bdt"))? else { return Ok(None) };
        let files = if data.starts_with(b"BHF3") {
            Bxf3::read_with(&data, &bdt, options)?.files
        } else {
            Bxf4::read_with(&data, &bdt, options)?.files
        };
        let index = pick(files.iter().map(|file| file.name.as_deref()), asset_name);
        return Ok(index.and_then(|index| files.into_iter().nth(index)).map(|file| file.bytes));
    }

    let data = unwrap_dcx(&data, options)?.0.into_owned();
    if data.starts_with(b"BND3") {
        let binder = Bnd3Reader::new(data, options)?;
        read_picked(&binder, &binder.files, asset_name)
    } else if data.starts_with(b"BND4") {
        let binder = Bnd4Reader::new(data, options)?;
        read_picked(&binder, &binder.files, asset_name)
    } else {
        Ok(data.starts_with(b"FLVER").then_some(data))
    }
}

fn read_picked<B>(binder: &BinderReader<B>, files: &[BinderFileHeader], asset_name: &str) -> Result<Option<Vec<u8>>> {
    let index = pick(files.iter().map(|file| file.name.as_deref()), asset_name);
    let file = index.and_then(|index| files.get(index));
    file.map(|file| Ok(binder.read_file(file)?.into_owned())).transpose()
}

fn strip_suffix_ignoring_case<'a>(text: &'a str, suffix: &str) -> Option<&'a str> {
    let (start, end) = text.split_at_checked(text.len().checked_sub(suffix.len())?)?;
    end.eq_ignore_ascii_case(suffix).then_some(start)
}

/// The place of a binder's model: the one named as the asset, else one whose name holds it, else the only one.
fn pick<'a>(names: impl Iterator<Item = Option<&'a str>>, asset_name: &str) -> Option<usize> {
    let names = names.enumerate().filter_map(|(i, name)| Some((i, to_lower_invariant(name?))));
    let is_model = |name: &str| [".flver", ".flv", ".flver.dcx", ".flv.dcx"].iter().any(|end| name.ends_with(end));
    let models: Vec<_> = names.filter(|(_, name)| is_model(name)).collect();
    let find = |is_match: &dyn Fn(&str) -> bool| models.iter().find(|(_, name)| is_match(name));

    let asset_name = to_lower_invariant(asset_name);
    let stem = |name: &str| {
        let file = name.rsplit(['\\', '/']).next().unwrap_or(name);
        file.split('.').next() == Some(&asset_name)
    };
    let holds = |name: &str| !asset_name.is_empty() && name.contains(asset_name.trim_start_matches('m'));
    let only = || if let [model] = &*models { Some(model) } else { None };
    find(&stem).or_else(|| find(&holds)).or_else(only).map(|model| model.0)
}

/// A FLVER2's meshes. Those that aren't skinned are placed as the viewport draws them: by the mesh's node, or each
/// vertex by a node of its own. An error if a triangle has a vertex that doesn't exist.
pub fn from_flver2(flver: &Flver2, color_normal_is_node: bool) -> Result<Vec<ModelMesh>> {
    let nodes = world_matrices(&flver.nodes);
    let node = |index: i32| usize::try_from(index).ok().and_then(|index| nodes.get(index)).copied();
    flver.meshes.iter().map(|mesh| mesh_from_flver2(flver, mesh, node, color_normal_is_node)).collect()
}

fn mesh_from_flver2(
    flver: &Flver2,
    mesh: &flver2::Mesh,
    node: impl Fn(i32) -> Option<Matrix4x4>,
    color_normal_is_node: bool,
) -> Result<ModelMesh> {
    let item = |index: i32| usize::try_from(index).ok();
    let layouts = mesh.vertex_buffers.iter().filter_map(|b| flver.buffer_layouts.get(item(b.layout_index)?));
    let members: Vec<_> = layouts.flat_map(|layout| &layout.0).collect();
    let is_static = !mesh.use_bone_weights;

    // Static meshes: per vertex by the node in the normal's W where the layout stores one there (as the viewport's
    // vertex shader does); per vertex through the mesh's bone table where it lists several nodes (DS1R's m2200B1A10
    // mesh 18: bones 1, 2, each vertex at its own node, which puts it where DS1's same mesh is); else at the mesh's
    // own node
    let has_node_in_normal = is_static
        && members.iter().any(|m| {
            m.semantic == LayoutSemantic::Normal
                && (matches!(m.r#type, LayoutType::UByte4 | LayoutType::Byte4E)
                    || (color_normal_is_node && m.r#type == LayoutType::Color))
        });
    let has_node_in_bones = is_static
        && !has_node_in_normal
        && mesh.bone_indices.len() > 1
        && members.iter().any(|m| m.semantic == LayoutSemantic::BoneIndices);
    let own = if is_static { node(mesh.node_index) } else { None }.unwrap_or_default();

    let place = |index: i32| {
        let vertex = item(index).and_then(|index| mesh.vertices.get(index)).ok_or_else(|| {
            Error::invalid_data(format!("A triangle has vertex {index} of a mesh of {}.", mesh.vertices.len()))
        })?;
        let matrix = if has_node_in_normal {
            node(vertex.normal_w & 0xFF).unwrap_or_default()
        } else if has_node_in_bones {
            let bone = item(vertex.bone_indices[0]).and_then(|slot| mesh.bone_indices.get(slot));
            bone.and_then(|&bone| node(bone)).unwrap_or(own)
        } else {
            own
        };
        Ok(vertex.position.transform(&matrix))
    };
    Ok(ModelMesh {
        material: item(mesh.material_index)
            .and_then(|index| flver.materials.get(index))
            .map_or_else(String::new, |material| material.name.clone()),
        corners: mesh.faces(0).into_iter().flatten().map(place).collect::<Result<_>>()?,
    })
}

fn from_flver0(flver: &Flver0) -> Result<Vec<ModelMesh>> {
    let nodes = world_matrices(&flver.nodes);
    flver.meshes.iter().map(|mesh| mesh_from_flver0(flver, mesh, &nodes)).collect()
}

/// A FLVER0's mesh. In one that isn't skinned, each vertex is placed by the node of its first bone.
fn mesh_from_flver0(flver: &Flver0, mesh: &flver0::Mesh, nodes: &[Matrix4x4]) -> Result<ModelMesh> {
    let item = |index: i32| usize::try_from(index).ok();
    let material = flver.materials.get(usize::from(mesh.material_index));
    let has_bones = material
        .and_then(|material| material.layouts.get(item(mesh.layout_index)?))
        .is_some_and(|layout| layout.0.iter().any(|m| m.semantic == LayoutSemantic::BoneIndices));
    let used_bones = mesh.bone_indices.split(|&bone| bone < 0).next().unwrap_or_default();

    let place = |index: i32| {
        let vertex = mesh.vertices.get(item(index)?)?;
        let matrix = if mesh.dynamic == 0 {
            let bone = if has_bones {
                item(vertex.bone_indices[0]).and_then(|slot| used_bones.get(slot)).copied()
            } else {
                Some(mesh.node_index)
            };
            bone.and_then(|bone| nodes.get(item(bone.into())?)).copied().unwrap_or_default()
        } else {
            Matrix4x4::IDENTITY
        };
        Some(vertex.position.transform(&matrix))
    };
    let mut corners = Vec::new();
    for &[a, b, c] in mesh.triangulate(flver.header.version, false, false)?.as_chunks().0 {
        // A corner past the vertices drops the triangle
        if let (Some(a), Some(b), Some(c)) = (place(a), place(b), place(c)) {
            corners.extend([a, b, c]);
        }
    }
    Ok(ModelMesh { material: material.map_or_else(String::new, |material| material.name.clone()), corners })
}

/// Each node's transform to the model's space: its own, then its parents'. A loop of parents is followed for as many
/// steps as there are nodes.
fn world_matrices(nodes: &[Node]) -> Vec<Matrix4x4> {
    let locals: Vec<_> = nodes.iter().map(local_transform).collect();
    let parent = |node: usize| usize::try_from(nodes[node].parent_index).ok().filter(|&parent| parent < nodes.len());
    (0..nodes.len())
        .map(|node| {
            let ancestors = std::iter::successors(parent(node), |&node| parent(node)).take(nodes.len());
            ancestors.fold(locals[node], |matrix, ancestor| matrix * locals[ancestor])
        })
        .collect()
}

/// As [`Node::compute_local_transform`], whose last bits aren't those of C#, since it doesn't fuse its additions and
/// multiplications as .NET does.
fn local_transform(node: &Node) -> Matrix4x4 {
    Matrix4x4::from_scale(node.scale)
        * Matrix4x4::from_rotation_x(node.rotation.x)
        * Matrix4x4::from_rotation_z(node.rotation.z)
        * Matrix4x4::from_rotation_y(node.rotation.y)
        * Matrix4x4::from_translation(node.translation)
}
