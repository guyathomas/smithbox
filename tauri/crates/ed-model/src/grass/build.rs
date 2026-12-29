//! GRASS uses the reverse of the conventional triangle winding. A volume
//! stores half-open face ranges, absolute child indices and a six-bit mask.
//! Build the same preorder as GrassBuilder.cs so every leaf spans a
//! contiguous slice and faces keep their original order on equal keys.
use sb_assets::flver::flver2::Mesh;
use sb_contract::{AppError, Result};
use sb_io::Vector3;
use sb_mapfiles::grass::{BoundingBox, Face, Grass, Vertex, Volume};
use std::collections::HashMap;

pub type Triangle = [Vector3; 3];
const LEAF_FACES: usize = 32;

/// The first unflagged face set, with a fallback for unusual assets.
pub fn triangles(mesh: &Mesh) -> Vec<Triangle> {
    let Some(set) = mesh.face_sets.iter().find(|s| s.flags == 0).or(mesh.face_sets.first()) else { return Vec::new() };
    let v = &mesh.vertices;
    let points = set.triangulate(v.len() < usize::from(u16::MAX), false);
    points
        .as_chunks::<3>()
        .0
        .iter()
        .filter_map(|&[a, b, c]| {
            Some([v.get(a as usize)?.position, v.get(b as usize)?.position, v.get(c as usize)?.position])
        })
        .collect()
}

fn finite(v: Vector3) -> bool {
    [v.x, v.y, v.z].into_iter().all(f32::is_finite)
}
fn normal([a, b, c]: Triangle, angle: f32) -> Option<Vector3> {
    let n = (c - a).cross(b - a);
    let len = n.length();
    if !len.is_finite() || len < 1e-9 {
        return None;
    }
    let unit = n / len;
    (angle >= 180. || unit.y.clamp(-1., 1.).acos() * 180. / std::f32::consts::PI <= angle + 1e-4).then_some(unit)
}

pub fn count(triangles: &[Triangle], angle: f32) -> usize {
    triangles.iter().filter(|&&t| normal(t, angle).is_some()).count()
}

/// .NET compares Vector3 components for equality. Treat both zero signs
/// as the same key without quantizing small nonzero coordinates.
fn key(v: Vector3) -> [u32; 3] {
    [v.x, v.y, v.z].map(|n| if n == 0. { 0 } else { n.to_bits() })
}

pub fn build(
    triangles: impl IntoIterator<Item = Triangle>,
    angle: f32,
    densities: [f32; 6],
    mut cancel: impl FnMut() -> Result<()>,
) -> Result<Grass> {
    if !(0.0..=180.).contains(&angle) || densities.iter().any(|&d| !d.is_finite() || d < 0.) {
        return Err(AppError::invalid("Invalid grass angle or densities"));
    }
    let mut grass = Grass::default();
    let mut lookup = HashMap::new();
    for (i, t) in triangles.into_iter().enumerate() {
        if i % 2048 == 0 {
            cancel()?
        }
        if !t.into_iter().all(finite) {
            return Err(AppError::invalid("Non-finite position in grass source"));
        }
        let Some(normal) = normal(t, angle) else { continue };
        if grass.vertices.len() > i32::MAX as usize - 3 || grass.faces.len() >= i32::MAX as usize {
            return Err(AppError::invalid("Too many grass vertices or triangles"));
        }
        let [a, b, c] = t.map(|position| {
            *lookup.entry(key(position)).or_insert_with(|| {
                let index = grass.vertices.len();
                grass.vertices.push(Vertex { position, grass_densities: densities });
                index as i32
            })
        });
        if a != b && a != c && b != c {
            grass.faces.push(Face { vertex_index_a: a, vertex_index_b: b, vertex_index_c: c, normal });
        }
    }
    hierarchy(&mut grass, &mut cancel)?;
    Ok(grass)
}

fn vertices(face: &Face) -> [usize; 3] {
    [face.vertex_index_a as usize, face.vertex_index_b as usize, face.vertex_index_c as usize]
}
fn hierarchy(grass: &mut Grass, cancel: &mut impl FnMut() -> Result<()>) -> Result<()> {
    if grass.faces.is_empty() {
        return Ok(());
    }
    let mut centers = Vec::with_capacity(grass.faces.len());
    for face in &grass.faces {
        let [a, b, c] = vertices(face).map(|i| grass.vertices[i].position);
        let center = (a + b + c) / 3.;
        if !finite(center) {
            return Err(AppError::invalid("Grass face center is out of range"));
        }
        centers.push(center);
    }
    let mut order: Vec<usize> = (0..centers.len()).collect();
    let tree = &mut grass.bounding_volume_hierarchy;
    let mut stack = vec![(0, order.len(), None::<usize>, false)];
    while let Some((start, end, parent, left)) = stack.pop() {
        cancel()?;
        let node = tree.len();
        let index = i32::try_from(node).map_err(|_| AppError::invalid("Too many grass volumes"))?;
        if let Some(p) = parent {
            if left {
                tree[p].start_child_index = index
            } else {
                tree[p].end_child_index = index
            }
        }
        let volume = Volume { start_face_index: start as i32, end_face_index: end as i32, ..Volume::default() };
        if end - start > LEAF_FACES {
            let mut lo = centers[order[start]];
            let mut hi = lo;
            for &i in &order[start..end] {
                lo = lo.min(centers[i]);
                hi = hi.max(centers[i]);
            }
            let size = hi - lo;
            if size.x > 0. || size.y > 0. || size.z > 0. {
                let axis = if size.x >= size.y && size.x >= size.z {
                    0
                } else if size.y >= size.z {
                    1
                } else {
                    2
                };
                let component = |i: usize| {
                    let v = centers[i];
                    [v.x, v.y, v.z][axis]
                };
                order[start..end].sort_unstable_by(|&x, &y| {
                    component(x).partial_cmp(&component(y)).unwrap_or(std::cmp::Ordering::Equal).then(x.cmp(&y))
                });
                let middle = start + (end - start) / 2;
                stack.push((middle, end, Some(node), false));
                stack.push((start, middle, Some(node), true))
            }
        }
        tree.push(volume);
    }
    grass.faces = order.into_iter().map(|i| grass.faces[i].clone()).collect();
    refresh(grass)
}

fn bounds<'a>(points: &[Vertex], faces: impl Iterator<Item = &'a Face>) -> Result<(BoundingBox, i32)> {
    let mut bbox = None::<BoundingBox>;
    let mut mask = 0;
    for face in faces {
        for idx in vertices(face) {
            let v = points.get(idx).ok_or_else(|| AppError::invalid("Grass face vertex index out of range"))?;
            let pos = v.position;
            if !finite(pos) {
                return Err(AppError::invalid("Invalid grass vertex"));
            }
            let b = bbox.get_or_insert(BoundingBox { min: pos, max: pos });
            b.min = b.min.min(pos);
            b.max = b.max.max(pos);
            for (slot, &value) in v.grass_densities.iter().enumerate() {
                if value > 0. {
                    mask |= 1 << slot
                }
            }
        }
    }
    Ok((bbox.unwrap_or_default(), mask))
}

/// Restore tight boxes and density masks after a vertex or density edit.
/// Validate all slices before touching a file with potentially bad indices.
pub fn refresh(grass: &mut Grass) -> Result<()> {
    let updates = grass
        .bounding_volume_hierarchy
        .iter()
        .map(|volume| {
            let range = volume.start_face_index as usize..volume.end_face_index as usize;
            let faces =
                grass.faces.get(range).ok_or_else(|| AppError::invalid("Grass volume face range out of bounds"))?;
            bounds(&grass.vertices, faces.iter())
        })
        .collect::<Result<Vec<_>>>()?;
    for (volume, update) in grass.bounding_volume_hierarchy.iter_mut().zip(updates) {
        (volume.bounding_box, volume.unk10) = update;
    }
    Ok(())
}

/// Check counts, winding metadata, preorder and leaf coverage independently
/// of the builder. Retail files can have one-child internal nodes; their
/// uncovered portion is a leaf range of that node itself.
pub fn check(grass: &Grass) -> Result<()> {
    let tree = &grass.bounding_volume_hierarchy;
    if grass.faces.is_empty() {
        return if tree.is_empty() { Ok(()) } else { Err(AppError::invalid("Grass volumes without faces")) };
    }
    for face in &grass.faces {
        if !finite(face.normal) || (face.normal.length() - 1.).abs() > 1e-3 {
            return Err(AppError::invalid("Grass face normal is not unit length"));
        }
    }
    let mut coverage = vec![0usize; grass.faces.len()];
    let mut next = 0;
    let mut todo = vec![0usize];
    while let Some(idx) = todo.pop() {
        if idx != next {
            return Err(AppError::invalid("Grass volumes out of preorder or cyclic"));
        }
        next += 1;
        let node = |i: usize| tree.get(i).ok_or_else(|| AppError::invalid("Grass child index out of range"));
        let volume = node(idx)?;
        let range = volume.start_face_index as usize..volume.end_face_index as usize;
        let faces =
            grass.faces.get(range.clone()).ok_or_else(|| AppError::invalid("Grass volume face range out of bounds"))?;
        let (expected, mask) = bounds(&grass.vertices, faces.iter())?;
        let invalid = |a: Vector3, b: Vector3| !finite(a) || (a - b).length() > 1e-4;
        if mask != volume.unk10
            || invalid(volume.bounding_box.min, expected.min)
            || invalid(volume.bounding_box.max, expected.max)
        {
            return Err(AppError::invalid("Grass volume bounds or density mask do not fit its faces"));
        }
        let left = volume.start_child_index as usize;
        let right = volume.end_child_index as usize;
        match (left, right) {
            (0, 0) => {
                for n in &mut coverage[range] {
                    *n += 1;
                }
            }
            (0, child) | (child, 0) => {
                let c = node(child)?;
                if c.start_face_index < volume.start_face_index || c.end_face_index > volume.end_face_index {
                    return Err(AppError::invalid("Grass child outside parent range"));
                }
                for i in range {
                    if i < c.start_face_index as usize || i >= c.end_face_index as usize {
                        coverage[i] += 1
                    }
                }
                todo.push(child);
            }
            (l, r) => {
                let a = node(l)?;
                let b = node(r)?;
                if a.start_face_index != volume.start_face_index
                    || a.end_face_index != b.start_face_index
                    || b.end_face_index != volume.end_face_index
                {
                    return Err(AppError::invalid("Grass faces do not split between children"));
                }
                todo.extend([r, l]);
            }
        }
    }
    if tree.len() != next || coverage.iter().any(|&n| n != 1) {
        return Err(AppError::invalid("Uncovered grass volumes or overlapping leaves"));
    }
    Ok(())
}
