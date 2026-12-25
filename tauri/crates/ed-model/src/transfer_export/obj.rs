//! A model as a Wavefront OBJ file with its MTL file (`FlverToObj.cs`).

use std::collections::BTreeSet;
use std::fmt::Write;

use sb_assets::flver::flver2::{Flver2, Material};
use sb_core::matching::contains_ignore_case;
use sb_io::{Matrix4x4, Vector3};
use sb_params::format_f32;
use sb_settings::ModelExportAxis;

/// How the axes of the model are turned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ObjOptions {
    /// Where +Z of the model goes.
    pub forward: ModelExportAxis,
    /// Where +Y goes.
    pub up: ModelExportAxis,
    /// Axes to negate afterwards.
    pub mirror: [bool; 3],
    /// A FLVER has V from the top, and most programs read an OBJ as from the bottom.
    pub flip_uvs: bool,
}

/// `None` for a number that is no axis.
fn axis(axis: ModelExportAxis) -> Option<Vector3> {
    Some(match axis {
        ModelExportAxis::PosX => Vector3::UNIT_X,
        ModelExportAxis::NegX => -Vector3::UNIT_X,
        ModelExportAxis::PosY => Vector3::UNIT_Y,
        ModelExportAxis::NegY => -Vector3::UNIT_Y,
        ModelExportAxis::PosZ => Vector3::UNIT_Z,
        ModelExportAxis::NegZ => -Vector3::UNIT_Z,
        _ => return None,
    })
}

/// `None` when forward and up are on the same axis. The third axis follows from the two, so that it is a pure rotation.
pub fn transform_to(options: &ObjOptions) -> Option<Matrix4x4> {
    let (forward, up) = (axis(options.forward)?, axis(options.up)?);
    if forward.dot(up) != 0.0 {
        return None;
    }
    let right = up.cross(forward);
    let axes = Matrix4x4 {
        m11: right.x,
        m12: right.y,
        m13: right.z,
        m21: up.x,
        m22: up.y,
        m23: up.z,
        m31: forward.x,
        m32: forward.y,
        m33: forward.z,
        ..Matrix4x4::IDENTITY
    };
    let [x, y, z] = options.mirror.map(|is_mirrored| if is_mirrored { -1.0 } else { 1.0 });
    // Of two zeros it depends on how it is calculated which one is negative, and the file has the sign
    Some(axes * Matrix4x4::from_scale(Vector3::new(x, y, z)))
}

fn clean(name: &str) -> String {
    if name.trim().is_empty() {
        return "material".to_owned();
    }
    name.chars().map(|c| if c.is_whitespace() || c == '/' || c == '\\' { '_' } else { c }).collect()
}

pub(super) const NO_MATERIAL: &str = "material_default";

/// The material of a mesh, which can refer to one that isn't there.
pub(super) fn material_of(flver: &Flver2, index: i32) -> Option<(usize, &Material)> {
    let index = usize::try_from(index).ok()?;
    Some((index, flver.materials.get(index)?))
}

fn push_vector(text: &mut String, kind: &str, numbers: &[f32]) {
    text.push_str(kind);
    for number in numbers {
        text.push(' ');
        text.push_str(&format_f32(*number));
    }
    text.push('\n');
}

/// The texts of the two files. `mtl` is the name of the second one. Meshes that aren't wanted, or have no vertices, are left out.
pub fn convert(
    flver: &Flver2,
    transform: &Matrix4x4,
    flip_uvs: bool,
    mtl: &str,
    is_wanted: impl Fn(usize) -> bool,
) -> (String, String) {
    // A mirrored model is inside out unless its triangles go the other way around
    let is_mirrored = transform.determinant() < 0.0;
    let mut obj = format!("# Converted from FLVER2 by FlverToObj\nmtllib {mtl}\n\n");
    let mut used = BTreeSet::new();
    // The numbers go on from one mesh to the next, and begin with 1
    let (mut vertices, mut uvs) = (1_i64, 1_i64);
    for (index, mesh) in flver.meshes.iter().enumerate().filter(|(index, _)| is_wanted(*index)) {
        let Some(first) = mesh.vertices.first() else { continue };
        let has_uvs = !first.uvs.is_empty();
        let name = match material_of(flver, mesh.material_index) {
            Some((place, material)) => {
                used.insert(place);
                clean(&material.name)
            }
            None => NO_MATERIAL.to_owned(),
        };
        // Writing to a text can't fail
        let _ = writeln!(obj, "g mesh_{index}\nusemtl {name}");
        for vertex in &mesh.vertices {
            let Vector3 { x, y, z } = vertex.position.transform(transform);
            push_vector(&mut obj, "v", &[x, y, z]);
        }
        for uv in mesh.vertices.iter().filter(|_| has_uvs).map(|vertex| vertex.uvs.first().copied().unwrap_or_default())
        {
            push_vector(&mut obj, "vt", &[uv.x, if flip_uvs { 1.0 - uv.y } else { uv.y }]);
        }
        for vertex in &mesh.vertices {
            // Some layouts have none
            let normal = if vertex.normal == Vector3::ZERO { Vector3::UNIT_Y } else { vertex.normal.normalize() };
            let Vector3 { x, y, z } = normal.transform_normal(transform);
            push_vector(&mut obj, "vn", &[x, y, z]);
        }
        // The most detailed one
        let face_set = mesh.face_sets.iter().find(|faces| faces.flags == 0).or(mesh.face_sets.first());
        let can_restart = mesh.vertices.len() < usize::from(u16::MAX);
        let triangles = face_set.map(|faces| faces.triangulate(can_restart, false)).unwrap_or_default();
        for [a, b, c] in triangles.as_chunks::<3>().0 {
            let corners = if is_mirrored { [a, c, b] } else { [a, b, c] };
            obj.push('f');
            for corner in corners.map(|corner| i64::from(*corner)) {
                let _ = match has_uvs {
                    true => write!(obj, " {}/{}/{}", corner + vertices, corner + uvs, corner + vertices),
                    false => write!(obj, " {0}//{0}", corner + vertices),
                };
            }
            obj.push('\n');
        }
        obj.push('\n');
        let count = mesh.vertices.len() as i64;
        vertices += count;
        uvs += if has_uvs { count } else { 0 };
    }
    (obj, mtl_text(flver, &used))
}

const COLOR: &str = "Kd 0.8 0.8 0.8";

fn mtl_text(flver: &Flver2, used: &BTreeSet<usize>) -> String {
    let mut mtl = "# Materials referenced by the converted OBJ\n\
        # Note: this only maps material/texture names; it does not export texture image data.\n\n"
        .to_owned();
    if used.is_empty() {
        let _ = writeln!(mtl, "newmtl {NO_MATERIAL}\n{COLOR}");
        return mtl;
    }
    for material in used.iter().map(|index| &flver.materials[*index]) {
        let _ = writeln!(mtl, "newmtl {}\n{COLOR}", clean(&material.name));
        let is_color = |name: &str| contains_ignore_case(name, "Diffuse") || contains_ignore_case(name, "Albedo");
        let color = material.textures.iter().find(|texture| is_color(&texture.param_name));
        if let Some(texture) = color.filter(|texture| !texture.path.trim().is_empty()) {
            let name = texture.path.rsplit(['/', '\\']).next().unwrap_or_default();
            let name = name.rsplit_once('.').map_or(name, |(name, _)| name);
            let _ = writeln!(mtl, "map_Kd {name}.png");
        }
        mtl.push('\n');
    }
    mtl
}
