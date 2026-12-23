//! The Model and Time Act Editors hold every model as a FLVER2. Those of Demon's Souls are FLVER0: they are converted
//! when they are read, and back when they are saved. `Flver0Converter.cs`

use std::collections::HashMap;
use std::sync::Arc;

use sb_assets::flver::flver0::{self, Flver0};
use sb_assets::flver::flver2::{self, FaceSet, Flver2, SkeletonSet, VertexBuffer};
use sb_containers::{read_file_with, write_file, BinderFile, DcxType, ReadOptions};
use sb_contract::{AppError, ProjectType, Result};

/// A model file as the editors have it.
#[derive(Debug, Clone)]
pub struct ModelFile {
    pub flver: Flver2,
    /// Only for a FLVER0. [`write`] needs it, also after `flver` was edited.
    pub origin: Option<Arc<Flver0Origin>>,
    pub compression: DcxType,
}

/// What a FLVER2 doesn't hold of the FLVER0 it was converted from.
#[derive(Debug, Clone)]
pub struct Flver0Origin {
    header: flver0::Header,
    /// The FLVER2's buffer layout for each layout of each material.
    material_layouts: Vec<Vec<i32>>,
    buffer_layout_count: usize,
    /// The textures with an empty `param_name`, by material and place in it, and whether they had none at all. A FLVER2
    /// can't tell the two apart.
    empty_param_names: HashMap<(usize, usize), bool>,
}

impl ModelFile {
    /// `data` may be a DCX.
    pub fn read(game: ProjectType, data: &[u8], options: &ReadOptions) -> Result<Self> {
        if game == ProjectType::DES {
            let (flver, compression) = read_file_with(data, options)?;
            let (flver, origin) = to_flver2(flver);
            return Ok(Self { flver, origin: Some(Arc::new(origin)), compression });
        }
        let (flver, compression) = read_file_with(data, options)?;
        Ok(Self { flver, origin: None, compression })
    }

    pub fn write(&self, game: ProjectType) -> Result<Vec<u8>> {
        write(game, &self.flver, self.origin.as_deref(), self.compression)
    }
}

/// The bytes of a model held by the editors: of a FLVER0 for Demon's Souls, otherwise of the FLVER2 it is. Fails if the
/// model has something a FLVER0 can't store.
pub fn write(
    game: ProjectType,
    flver: &Flver2,
    origin: Option<&Flver0Origin>,
    compression: DcxType,
) -> Result<Vec<u8>> {
    Ok(match game {
        ProjectType::DES => write_file(&to_flver0(flver, origin)?, compression)?,
        _ => write_file(flver, compression)?,
    })
}

/// The index of a binder's model, whatever it is called, if there is exactly one.
pub fn only_flver_file(files: &[BinderFile]) -> Option<usize> {
    let is_model = |file: &BinderFile| {
        let name = file.name.as_deref().unwrap_or_default().to_ascii_lowercase();
        [".flver", ".flv", ".flver.dcx"].iter().any(|end| name.ends_with(end))
    };
    let mut models = files.iter().enumerate().filter(|(_, file)| is_model(file)).map(|(index, _)| index);
    models.next().filter(|_| models.next().is_none())
}

fn to_flver2(source: Flver0) -> (Flver2, Flver0Origin) {
    let header = flver2::Header {
        big_endian: source.header.big_endian,
        // Its vertices have indices of the mesh's own bone table, as those of a FLVER0
        version: 0x20005,
        unicode: source.header.unicode,
        bounding_box_min: source.header.bounding_box_min,
        bounding_box_max: source.header.bounding_box_max,
        ..Default::default()
    };
    let mut origin = Flver0Origin {
        header: source.header,
        material_layouts: Vec::with_capacity(source.materials.len()),
        buffer_layout_count: 0,
        empty_param_names: HashMap::new(),
    };

    // A FLVER0 has its buffer layouts in the materials, a FLVER2 in one list that the meshes have indices of
    let mut buffer_layouts = Vec::new();
    let mut materials = Vec::with_capacity(source.materials.len());
    for (m, material) in source.materials.into_iter().enumerate() {
        let mut textures = Vec::with_capacity(material.textures.len());
        for (t, texture) in material.textures.into_iter().enumerate() {
            if texture.param_name.as_deref().unwrap_or_default().is_empty() {
                origin.empty_param_names.insert((m, t), texture.param_name.is_none());
            }
            let param_name = texture.param_name.unwrap_or_default();
            textures.push(flver2::Texture { param_name, path: texture.path, ..Default::default() });
        }
        let first = buffer_layouts.len() as i32;
        buffer_layouts.extend(material.layouts);
        origin.material_layouts.push((first..buffer_layouts.len() as i32).collect());
        materials.push(flver2::Material {
            name: material.name,
            mtd: material.mtd,
            textures,
            gx_index: -1,
            index: m as i32,
        });
    }
    origin.buffer_layout_count = buffer_layouts.len();

    let meshes = source.meshes.into_iter().map(|mesh| {
        let layouts = origin.material_layouts.get(usize::from(mesh.material_index));
        let layout = layouts.and_then(|layouts| layouts.get(usize::try_from(mesh.layout_index).ok()?));
        flver2::Mesh {
            use_bone_weights: mesh.dynamic == 1,
            material_index: mesh.material_index.into(),
            node_index: mesh.node_index.into(),
            bone_indices: mesh.bone_indices.iter().take_while(|&&bone| bone >= 0).map(|&bone| bone.into()).collect(),
            face_sets: vec![FaceSet {
                flags: 0,
                triangle_strip: mesh.triangle_strip,
                cull_backfaces: mesh.cull_backfaces,
                unk06: 0,
                indices: mesh.indices,
            }],
            vertex_buffers: layout
                .map(|&layout_index| VertexBuffer { layout_index, ..Default::default() })
                .into_iter()
                .collect(),
            vertices: mesh.vertices,
            bounding_box: None,
        }
    });

    let flver = Flver2 {
        header,
        dummies: source.dummies,
        materials,
        gx_lists: Vec::new(),
        nodes: source.nodes,
        meshes: meshes.collect(),
        buffer_layouts,
        skeletons: Some(SkeletonSet::default()),
    };
    (flver, origin)
}

/// The header values a FLVER2 doesn't hold come from the origin. A model without one gets those most models of Demon's
/// Souls have.
fn to_flver0(source: &Flver2, origin: Option<&Flver0Origin>) -> Result<Flver0> {
    let mut header = match origin {
        Some(origin) => origin.header.clone(),
        None => flver0::Header {
            big_endian: source.header.big_endian,
            version: 0x15,
            unicode: source.header.unicode,
            vertex_index_size: 16,
            unk4a: 1,
            unk4c: 0xFFFF,
            ..Default::default()
        },
    };
    header.bounding_box_min = source.header.bounding_box_min;
    header.bounding_box_max = source.header.bounding_box_max;

    if source.materials.len() > MAX_MATERIALS {
        return Err(AppError::invalid(format!(
            "FLVER0 holds at most {MAX_MATERIALS} materials; the model has {}.",
            source.materials.len()
        )));
    }

    // The layouts each material had still apply while there are as many materials and layouts as there were
    let mut material_layouts = origin
        .filter(|origin| {
            origin.material_layouts.len() == source.materials.len()
                && origin.buffer_layout_count == source.buffer_layouts.len()
        })
        .map_or_else(|| vec![Vec::new(); source.materials.len()], |origin| origin.material_layouts.clone());

    // Before the materials, which must have the layouts of their meshes
    let meshes = source.meshes.iter().enumerate();
    let meshes =
        meshes.map(|(i, mesh)| mesh_to_flver0(i, mesh, source, &mut material_layouts)).collect::<Result<_>>()?;

    let mut materials = Vec::with_capacity(source.materials.len());
    for (m, (material, layouts)) in source.materials.iter().zip(&material_layouts).enumerate() {
        let textures = material.textures.iter().enumerate().map(|(t, texture)| flver0::Texture {
            param_name: Some(texture.param_name.clone())
                .filter(|name| !name.is_empty() || !origin.is_some_and(|origin| origin.has_no_param_name(m, t))),
            path: texture.path.clone(),
        });
        materials.push(flver0::Material {
            name: material.name.clone(),
            mtd: material.mtd.clone(),
            textures: textures.collect(),
            layouts: layouts.iter().filter_map(|&l| source.buffer_layouts.get(l as usize).cloned()).collect(),
        });
    }

    Ok(Flver0 { header, dummies: source.dummies.clone(), materials, nodes: source.nodes.clone(), meshes })
}

const MAX_MATERIALS: usize = u8::MAX as usize + 1;

fn mesh_to_flver0(
    i: usize,
    mesh: &flver2::Mesh,
    source: &Flver2,
    material_layouts: &mut [Vec<i32>],
) -> Result<flver0::Mesh> {
    const MAX_BONES: usize = flver0::Mesh::MAX_BONE_COUNT;
    let material = mesh.material_index;
    let layouts = usize::try_from(material).ok().and_then(|material| material_layouts.get_mut(material));
    let (Some(layouts), Ok(material_index)) = (layouts, u8::try_from(material)) else {
        return Err(AppError::invalid(format!("Mesh {i} uses material {material}, which doesn't exist.")));
    };
    let bones = mesh.bone_indices.len();
    if bones > MAX_BONES {
        return Err(AppError::invalid(format!("Mesh {i} uses {bones} bones; FLVER0 meshes hold at most {MAX_BONES}.")));
    }
    let Some(&VertexBuffer { layout_index: layout, .. }) = mesh.vertex_buffers.first() else {
        return Err(AppError::invalid(format!("Mesh {i} has no vertex buffer.")));
    };
    if !usize::try_from(layout).is_ok_and(|layout| layout < source.buffer_layouts.len()) {
        return Err(AppError::invalid(format!("Mesh {i} uses buffer layout {layout}, which doesn't exist.")));
    }
    let layout_index = layouts.iter().position(|&other| other == layout).unwrap_or_else(|| {
        layouts.push(layout);
        layouts.len() - 1
    });

    // A FLVER0 has one face set per mesh: that of the full detail
    let face_set = mesh.face_sets.iter().find(|set| set.flags == 0).or(mesh.face_sets.first());
    let mut converted = flver0::Mesh {
        dynamic: mesh.use_bone_weights.into(),
        material_index,
        node_index: mesh.node_index as i16,
        layout_index: layout_index as i32,
        vertices: mesh.vertices.clone(),
        ..Default::default()
    };
    if let Some(face_set) = face_set {
        converted.triangle_strip = face_set.triangle_strip;
        converted.cull_backfaces = face_set.cull_backfaces;
        converted.indices.clone_from(&face_set.indices);
    }
    for (to, &bone) in converted.bone_indices.iter_mut().zip(&mesh.bone_indices) {
        *to = bone as i16;
    }
    Ok(converted)
}

impl Flver0Origin {
    /// Whether a texture with an empty `param_name` is one without. One that wasn't there is if any other is.
    fn has_no_param_name(&self, material: usize, texture: usize) -> bool {
        let known = self.empty_param_names.get(&(material, texture)).copied();
        known.unwrap_or_else(|| self.empty_param_names.values().any(|has_none| *has_none))
    }
}
