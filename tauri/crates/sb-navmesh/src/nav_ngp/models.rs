//! Meshes of an NGP as a whole: made from polygons, added, replaced and removed, and the names and collision groups of their
//! parts.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use sb_io::{Error, Result, Vector3};
use sb_nav::ngp::{ids, Face, Mesh};
use sb_nav::Ngp;

use super::flags::DEFAULT_LEVEL;
use super::geometry::vertices_of;
use super::rebuild::rebuild;
use super::NgpMap;
use crate::nav_model::Corners;

/// The most meshes that the numbers in an NGP have space for.
pub const MAX_MESHES: usize = 128;
/// The most faces, vertices and edges of a mesh.
pub const MAX_ELEMENTS: usize = 32767;

/// The names of a new model and its part: `n`, the area that most models have, and the block after the highest. `taken` are
/// the names of all parts. `None` if there is none left.
pub fn new_names(map: &NgpMap, taken: &[String]) -> Option<(String, String)> {
    let models = map.parts.iter().take(map.ngp.meshes.len()).map(|part| part.model.as_str());
    let parsed: Vec<_> = models.clone().filter_map(parse_model).collect();
    let mut counts = Vec::<(&str, usize)>::new();
    for &(area, _) in &parsed {
        match counts.iter_mut().find(|(other, _)| *other == area) {
            Some((_, count)) => *count += 1,
            None => counts.push((area, 1)),
        }
    }
    // The first one that no other is more common than
    let most = counts.iter().map(|&(_, count)| count).max();
    let area = counts.iter().find(|&&(_, count)| Some(count) == most).map_or("01", |&(area, _)| area);
    let first = parsed.iter().map(|&(_, block)| block).max().map_or(1, |highest| highest + 1);
    let numbers = (first..first + 100).flat_map(|block| (0..100).map(move |number| (block % 100, number)));
    numbers.map(|(block, number)| format!("n{area}_{block:02}{number:02}")).find_map(|model| {
        let part = format!("{model}_0000");
        let is_free = !models.clone().any(|other| other.eq_ignore_ascii_case(&model)) && !taken.contains(&part);
        is_free.then_some((model, part))
    })
}

/// The area and block of a model called nAA_BBCC.
fn parse_model(name: &str) -> Option<(&str, u32)> {
    let digits = name.strip_prefix(['n', 'N'])?;
    let is_right = digits.len() == 7
        && digits.bytes().enumerate().all(|(i, c)| if i == 2 { c == b'_' } else { c.is_ascii_digit() });
    is_right.then(|| Some((&digits[..2], digits[3..5].parse().ok()?)))?
}

/// Makes a mesh from polygons that share corners at the same places. `None` if it has no faces, or too many.
pub fn from_polygons(polygons: &[Vec<Vector3>], runtime_slot: i32) -> Option<Mesh> {
    let mut vertices = Corners::default();
    let mut faces = Vec::new();
    for polygon in polygons.iter().filter(|polygon| polygon.len() >= 3) {
        let corners: Vec<_> = polygon.iter().map(|&at| vertices.add(at)).collect();
        for pair in corners[1..].windows(2) {
            let [a, b, c] = [corners[0], pair[0], pair[1]];
            if a == b || b == c || a == c {
                continue;
            }
            let [at, bt, ct] = [a, b, c].map(|v| vertices.points[v]);
            let (b, c) = if (bt - at).cross(ct - at).y > 0.0 { (c, b) } else { (b, c) };
            faces.push(Face { v1: a as i16, v2: b as i16, v3: c as i16, ..Face::default() });
        }
    }
    let face_flags = vec![DEFAULT_LEVEL; faces.len()];
    let mesh = Mesh { runtime_slot, vertices: vertices.points, faces, face_flags, ..Mesh::default() };
    (!mesh.faces.is_empty() && is_within_limits(&mesh)).then_some(mesh)
}

/// The vertices, faces and flags of a mesh somewhere else, to be added to an NGP.
pub fn moved(mesh: &Mesh, offset: Vector3) -> Mesh {
    let face = |face: &Face| Face { v1: face.v1, v2: face.v2, v3: face.v3, ..Face::default() };
    Mesh {
        runtime_slot: mesh.runtime_slot,
        vertices: mesh.vertices.iter().map(|&vertex| vertex + offset).collect(),
        faces: mesh.faces.iter().map(face).collect(),
        face_flags: mesh.face_flags.clone(),
        ..Mesh::default()
    }
}

/// Adds a mesh as the last one.
pub fn add_mesh(ngp: &mut Ngp, mesh: Mesh) -> Result<()> {
    let index = ngp.meshes.len();
    set_meshes(ngp, BTreeMap::from([(index, mesh)]))
}

/// Gives a mesh other faces. It keeps its runtime slot.
pub fn replace_mesh(ngp: &mut Ngp, index: usize, mesh: Mesh) -> Result<()> {
    let old = ngp.meshes.get(index).ok_or_else(|| Error::invalid_data("The mesh isn't there."))?;
    let runtime_slot = old.runtime_slot;
    set_meshes(ngp, BTreeMap::from([(index, Mesh { runtime_slot, ..mesh })]))
}

/// Puts meshes in the place of others, or after the last one.
pub(super) fn set_meshes(ngp: &mut Ngp, meshes: BTreeMap<usize, Mesh>) -> Result<()> {
    let mut whole = ngp.clone();
    let changed = meshes.keys().copied().collect();
    for (index, mesh) in meshes {
        match whole.meshes.get_mut(index) {
            Some(old) => *old = mesh,
            None => whole.meshes.push(mesh),
        }
    }
    rebuild(&mut whole, &changed, false)?;
    *ngp = whole;
    Ok(())
}

/// Removes a mesh with its gates. Later ones move down.
pub fn remove_mesh(ngp: &mut Ngp, index: usize) -> Result<()> {
    if index >= ngp.meshes.len() {
        return Err(Error::invalid_data("The mesh isn't there."));
    }
    let mut whole = ngp.clone();
    let map = whole.map_index();
    let index = index as u32;
    let shift = |mesh: u32| mesh - u32::from(mesh > index);
    whole.meshes.remove(index as usize);
    whole.gates.retain(|gate| ids::mesh_of(gate.mesh_a_id) != index && ids::mesh_of(gate.mesh_b_id) != index);
    for gate in &mut whole.gates {
        for id in [&mut gate.mesh_a_id, &mut gate.mesh_b_id] {
            *id = ids::mesh(map, shift(ids::mesh_of(*id)));
        }
    }
    for edge in &mut whole.gate_edge_refs {
        *edge = ids::edge_ref(map, shift(ids::mesh_of(*edge)), ids::index_of(*edge));
    }
    rebuild(&mut whole, &BTreeSet::new(), false)?;
    *ngp = whole;
    Ok(())
}

/// Whether the numbers in an NGP have space for a mesh.
pub fn is_within_limits(mesh: &Mesh) -> bool {
    let edges = mesh.faces.iter().flat_map(|face| {
        let [a, b, c] = vertices_of(face);
        [(a, b), (b, c), (c, a)].map(|(a, b)| (a.min(b), a.max(b)))
    });
    let edges = edges.collect::<HashSet<_>>().len();
    [mesh.faces.len(), mesh.vertices.len(), edges].into_iter().all(|count| count <= MAX_ELEMENTS)
}

/// The lowest of the 128 collision groups that are set.
pub fn group_bit(groups: [u32; 4]) -> Option<usize> {
    let word = groups.iter().position(|&word| word != 0)?;
    Some(word * 32 + groups[word].trailing_zeros() as usize)
}

/// One of the 128 collision groups.
pub fn group_of(bit: usize) -> [u32; 4] {
    std::array::from_fn(|word| if bit / 32 == word { 1 << (bit % 32) } else { 0 })
}

/// The collision group for a new part: the first one of its sources, or one that no part has. The second value is whether it is
/// from the sources. `None` if all are taken.
pub fn new_group_bit(sources: &[[u32; 4]], used: &[[u32; 4]]) -> Option<(usize, bool)> {
    let is_free = |&bit: &usize| used.iter().all(|groups| groups[bit / 32] >> (bit % 32) & 1 == 0);
    let from_source = sources.iter().find_map(|&groups| group_bit(groups)).map(|bit| (bit, true));
    from_source.or_else(|| (1..128).find(is_free).map(|bit| (bit, false)))
}
