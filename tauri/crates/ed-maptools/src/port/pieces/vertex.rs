//! Map DS3's independent real UVs and blend channels to the ER shader donor.
//! ER stores tiled UVs in a signed Short2 divided by 2048. Translating a whole
//! connected island by an integer does not move the material on the surface.
use super::super::geometry;
use sb_assets::flver::{
    flver2::{BoundingBoxes, Flver2, Mesh},
    LayoutMember, LayoutSemantic as S, LayoutType as T, Vertex, VertexColor,
};
use sb_contract::{AppError, Result};
use sb_io::{Vector2, Vector3, Vector4};
use std::collections::{BTreeMap, BTreeSet};

const SCALE: f32 = 2048.;
const LOW: f32 = -16.;
const HIGH: f32 = 32767. / SCALE;

pub fn entries(ty: T) -> usize {
    if matches!(ty, T::Float4 | T::UByte4Norm | T::Short4 | T::Half4) {
        2
    } else {
        1
    }
}
fn float(ty: T) -> bool {
    matches!(ty, T::Float2 | T::Float3 | T::Float4)
}

pub fn half_normal(v: Vector3) -> Vector3 {
    let half = |c: f32| half::f16::from_bits((c * 32767. + 32767.).round_ties_even() as u16).to_f32();
    Vector3::new(half(v.x), half(v.y), half(v.z))
}

pub fn remap(v: &mut Vertex, src: &[LayoutMember], dst: &[LayoutMember], normal_w: i32, blend: bool) -> Result<()> {
    let mut channels = [Vec::new(), Vec::new()];
    let mut colors = BTreeMap::new();
    let mut uv = v.uvs.iter();
    let mut color = v.colors.iter();
    let mut tangents = v.tangents.iter();
    for m in src {
        match m.semantic {
            S::UV => {
                for _ in 0..entries(m.r#type) {
                    let u = *uv.next().ok_or_else(|| AppError::invalid("Missing source UV."))?;
                    channels[usize::from(m.r#type == T::UByte4Norm)].push(if float(m.r#type) { u / SCALE } else { u });
                }
            }
            S::VertexColor => {
                let c = color.next().ok_or_else(|| AppError::invalid("Missing source vertex color."))?;
                colors.insert(m.index, *c);
            }
            _ => {}
        }
    }
    let white = VertexColor { r: 1., g: 1., b: 1., a: 1. };
    let mut channels = channels.map(Vec::into_iter);
    let mut uvs = Vec::new();
    let mut mapped = Vec::new();
    let mut tangent = Vec::new();
    for m in dst {
        match m.semantic {
            S::UV => {
                for _ in 0..entries(m.r#type) {
                    uvs.push(channels[usize::from(m.r#type == T::UByte4Norm)].next().unwrap_or(Vector3::ZERO));
                }
            }
            S::VertexColor => {
                let c = colors.get(&m.index).copied().unwrap_or(white);
                let c = if blend && m.index == 0 {
                    VertexColor { a: c.a, ..white }
                } else if m.index == 1 {
                    VertexColor { g: 0., b: 0., ..white }
                } else {
                    c
                };
                mapped.push(c);
            }
            S::Tangent => tangent
                .push(tangents.next().or_else(|| v.tangents.first()).copied().unwrap_or(Vector4::new(1., 0., 0., 1.))),
            _ => {}
        }
    }
    let src_normal =
        src.iter().find(|m| m.semantic == S::Normal).ok_or_else(|| AppError::invalid("Missing source normal."))?.r#type;
    if src_normal == T::Half4 {
        v.normal = half_normal(v.normal);
        v.normal_w = half::f16::from_bits(v.normal_w as u16).to_f32().round_ties_even() as i32;
    }
    if normal_w >= 0 && !matches!(src_normal, T::UByte4 | T::UByte4Norm | T::Byte4) {
        v.normal_w = normal_w;
    }
    v.uvs = uvs;
    v.colors = mapped;
    v.tangents = tangent;
    Ok(())
}

#[derive(Default)]
pub struct Fix {
    float: bool,
    pub shift: Vec<Vector2>,
    pub repaired: BTreeSet<usize>,
    pub translated: usize,
    pub clamped: usize,
}

fn root(parent: &mut [usize], mut i: usize) -> usize {
    while parent[i] != i {
        parent[i] = parent[parent[i]];
        i = parent[i];
    }
    i
}

fn median(mut v: Vec<f32>) -> f32 {
    let i = v.len() / 2;
    if v.is_empty() {
        0.
    } else {
        *v.select_nth_unstable_by(i, f32::total_cmp).1
    }
}
fn fits(uv: Vector3) -> bool {
    (LOW..=HIGH).contains(&uv.x) && (LOW..=HIGH).contains(&uv.y)
}
fn finite(uv: Vector3) -> bool {
    uv.x.is_finite() && uv.y.is_finite()
}

pub fn fit(mesh: &mut Mesh, src: &[LayoutMember], dst: &[LayoutMember]) -> Fix {
    let mut fix =
        Fix { float: src.iter().find(|m| m.semantic == S::UV).is_some_and(|m| float(m.r#type)), ..Default::default() };
    let channels: Vec<_> = dst
        .iter()
        .filter(|m| m.semantic == S::UV)
        .flat_map(|m| std::iter::repeat_n(m.r#type, entries(m.r#type)))
        .enumerate()
        .filter_map(|(i, ty)| (ty != T::UByte4Norm).then_some(i))
        .collect();
    let n = mesh.vertices.len();
    if mesh.vertices.iter().all(|v| channels.iter().all(|&k| fits(v.uvs[k]))) {
        return fix;
    }
    let mut parent: Vec<_> = (0..n).collect();
    let mut adjacent = vec![Vec::new(); n];
    for f in &mesh.face_sets {
        let tris = f.triangulate(n < u16::MAX as usize, false);
        for t in tris.as_chunks::<3>().0 {
            for edge in 0..3 {
                let (a, b) = (t[edge] as usize, t[(edge + 1) % 3] as usize);
                if a >= n || b >= n {
                    continue;
                }
                let from = root(&mut parent, a);
                parent[from] = root(&mut parent, b);
                adjacent[a].push(b);
                adjacent[b].push(a);
            }
        }
    }
    let mut islands: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for i in 0..n {
        islands.entry(root(&mut parent, i)).or_default().push(i);
    }
    fix.shift.resize(n, Vector2::ZERO);
    let verts = &mut mesh.vertices;
    for island in islands.values() {
        for &k in &channels {
            let valid = || island.iter().map(|&i| verts[i].uvs[k]).filter(|u| finite(*u));
            let center = Vector2::new(median(valid().map(|u| u.x).collect()), median(valid().map(|u| u.y).collect()));
            let bad: BTreeSet<_> = island
                .iter()
                .copied()
                .filter(|&i| {
                    let u = verts[i].uvs[k];
                    !finite(u) || (u.x - center.x).abs() > 128. || (u.y - center.y).abs() > 128.
                })
                .collect();
            if bad.len() * 2 < island.len() || bad.iter().all(|&i| !finite(verts[i].uvs[k])) {
                for &i in &bad {
                    let mut sum = Vector3::ZERO;
                    let mut count = 0;
                    for &j in &adjacent[i] {
                        if !bad.contains(&j) {
                            sum += verts[j].uvs[k];
                            count += 1;
                        }
                    }
                    let z = verts[i].uvs[k].z;
                    verts[i].uvs[k] =
                        if count > 0 { sum / (count as f32) } else { Vector3::new(center.x, center.y, z) };
                    fix.repaired.insert(i);
                }
            }
            if island.iter().all(|&i| fits(verts[i].uvs[k])) {
                continue;
            }
            let (mut min, mut max) = (Vector3::splat(f32::MAX), Vector3::splat(f32::MIN));
            for &i in island {
                let uv = &mut verts[i].uvs[k];
                if !finite(*uv) {
                    uv.x = center.x;
                    uv.y = center.y;
                    fix.repaired.insert(i);
                }
                min = min.min(*uv);
                max = max.max(*uv);
            }
            let shift =
                Vector2::new(-((min.x + max.x) / 2.).round_ties_even(), -((min.y + max.y) / 2.).round_ties_even());
            fix.translated += 1;
            let mut clamped = false;
            for &i in island {
                let uv = &mut verts[i].uvs[k];
                uv.x += shift.x;
                uv.y += shift.y;
                if k == channels[0] {
                    fix.shift[i] = shift;
                }
                if !fits(*uv) {
                    uv.x = uv.x.clamp(LOW, HIGH);
                    uv.y = uv.y.clamp(LOW, HIGH);
                    clamped = true;
                    if k == channels[0] {
                        fix.repaired.insert(i);
                    }
                }
            }
            fix.clamped += usize::from(clamped);
        }
    }
    fix
}

pub fn bounds(mesh: &Mesh) -> BoundingBoxes {
    let mut min = mesh.vertices.first().map_or(Vector3::ZERO, |v| v.position);
    let mut max = min;
    for vertex in &mesh.vertices {
        min = min.min(vertex.position);
        max = max.max(vertex.position);
    }
    BoundingBoxes { min: (max - min) / 2., max: Vector3::ZERO, unk: (min + max) / 2. }
}

/// Check the decoded bytes, including byte-normal and fixed-point precision.
pub fn check(source: &Flver2, output: &Flver2, fixes: &[Fix]) -> Result<()> {
    if output.header.version != 0x2001a
        || output.skeletons.is_none()
        || source.meshes.len() != output.meshes.len()
        || source.materials.len() != output.materials.len()
        || fixes.len() != source.meshes.len()
    {
        return Err(AppError::invalid("Incorrect ER header, skeleton or mesh counts."));
    }
    for (index, ((a, b), fix)) in source.meshes.iter().zip(&output.meshes).zip(fixes).enumerate() {
        let failure = |what: &str| AppError::invalid(format!("Mesh {index}: {what} changed during conversion."));
        let half =
            geometry::members(a, &source.buffer_layouts).any(|m| m.semantic == S::Normal && m.r#type == T::Half4);
        if a.vertices.len() != b.vertices.len()
            || a.face_sets.len() != b.face_sets.len()
            || a.face_sets.iter().zip(&b.face_sets).any(|(fa, fb)| fa.indices != fb.indices)
        {
            return Err(failure("face set or vertex count"));
        }
        let bb = b.bounding_box.as_ref().ok_or_else(|| failure("bounding box"))?;
        for (i, (before, after)) in a.vertices.iter().zip(&b.vertices).enumerate() {
            if before.position != after.position {
                return Err(failure("position"));
            }
            let d = after.position - bb.unk;
            if bb.max != Vector3::ZERO
                || d.x.abs() > bb.min.x + 1e-3
                || d.y.abs() > bb.min.y + 1e-3
                || d.z.abs() > bb.min.z + 1e-3
            {
                return Err(failure("bounds"));
            }
            let normal = if half { half_normal(before.normal) } else { before.normal };
            if (normal - after.normal).length() >= 0.03 {
                return Err(failure("normal"));
            }
            if fix.repaired.contains(&i) {
                continue;
            }
            if let (Some(from), Some(to)) = (before.uvs.first(), after.uvs.first()) {
                let expected = Vector2::new(from.x, from.y) / if fix.float { SCALE } else { 1. }
                    + fix.shift.get(i).copied().unwrap_or(Vector2::ZERO);
                if (expected - Vector2::new(to.x, to.y)).length() > 1. / SCALE {
                    return Err(failure("UV0"));
                }
            }
        }
    }
    Ok(())
}
