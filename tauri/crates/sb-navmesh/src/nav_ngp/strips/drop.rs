use std::collections::{BTreeMap, HashSet};

use sb_io::Vector3;
use sb_nav::ngp::ids;
use sb_nav::Ngp;

use super::super::{ends, flags};
use super::work::{xz, Location, Work, VERTEX_SNAP};
use super::{add_strip, finish, min_slope, Strip, BACK_DEPTH};
use crate::nav_model::{EditError, EditResult};

#[derive(Debug, Clone, Copy)]
pub struct DropParameters {
    pub run: f32,
    pub min_drop: f32,
    pub max_drop: f32,
    pub snap: f32,
}
impl Default for DropParameters {
    fn default() -> Self {
        Self { run: 0.5, min_drop: 0.5, max_drop: 30., snap: 1.5 }
    }
}

const NO_EDGE: EditError = EditError::Refused("Drop_No_Edge");
const NO_CUT: EditError = EditError::Refused("Drop_No_Cut");
const NO_FLOOR: EditError = EditError::Refused("Drop_No_Floor");

pub fn nearest_open_edge(ngp: &Ngp, mesh: usize, point: Vector3, max_distance: f32) -> Option<(usize, usize)> {
    let m = ngp.meshes.get(mesh)?;
    let gated: HashSet<_> = ngp
        .gate_edge_refs
        .iter()
        .filter(|&&r| ids::mesh_of(r) as usize == mesh)
        .map(|&r| ids::index_of(r) as usize)
        .collect();
    let mut best = None;
    let mut distance = max_distance;
    for (i, e) in m.edges.iter().enumerate() {
        if (e.face1 as usize) < m.faces.len() || gated.contains(&i) {
            continue;
        }
        let Some([a, b]) = ends(m, e) else { continue };
        let ab = b - a;
        let t =
            if ab.length_squared() < 1e-12 { 0. } else { ((point - a).dot(ab) / ab.length_squared()).clamp(0., 1.) };
        let d = point.distance(a + ab * t);
        if d < distance {
            distance = d;
            best = Some((e.vertex_a as usize, e.vertex_b as usize));
        }
    }
    best
}

fn centre(work: &Work, f: usize) -> Vector3 {
    let [a, b, c] = work.points(f);
    (a + b + c) / 3.
}

fn place(work: &Work, p: Vector3, outward: Vector3, parameters: DropParameters) -> Option<Location> {
    let DropParameters { run, min_drop, max_drop, snap } = parameters;
    let below = |y| y <= p.y - min_drop && y >= p.y - max_drop;
    // Prefer a lower open edge facing the upper ledge, otherwise cut into the floor at the requested run.
    work.locate_open_edge(xz(p + outward * (run / 2.)), p.y - min_drop, below, (run + 0.25) / 2. + 0.05)
        .filter(|hit| (centre(work, hit.face) - hit.point).dot(outward) > 0.)
        .or_else(|| work.locate(xz(p + outward * run), p.y - min_drop, below, snap))
}

fn ledge(work: &Work, a: usize, b: usize) -> Option<usize> {
    let mut faces = work.edge_faces(a, b);
    let f = faces.next()?;
    faces.next().is_none().then_some(f)
}

pub fn with_drop(ngp: &Ngp, mesh: usize, a: usize, b: usize, parameters: DropParameters) -> EditResult<(Ngp, Strip)> {
    let mut upper = Work::new(ngp.meshes.get(mesh).ok_or(NO_EDGE)?)?;
    let (&p, &q) = (upper.vertices.get(a).ok_or(NO_EDGE)?, upper.vertices.get(b).ok_or(NO_EDGE)?);
    let top = ledge(&upper, a, b).ok_or(NO_EDGE)?;
    let mut outward = Vector3::new(-(q.z - p.z), 0., q.x - p.x);
    if outward.length_squared() < 1e-8 || !outward.length_squared().is_finite() {
        return Err(NO_EDGE);
    }
    outward = outward.normalize();
    if outward.dot(centre(&upper, top) - (p + q) / 2.) > 0. {
        outward = -outward
    }
    if ![parameters.run, parameters.min_drop, parameters.max_drop, parameters.snap].into_iter().all(f32::is_finite) {
        return Err(NO_FLOOR);
    }
    let location = |w: &Work, v| place(w, v, outward, parameters);
    let mut best = None;
    let mut score = f32::MAX;
    for (i, m) in ngp.meshes.iter().enumerate() {
        let w = Work::for_search(m)?;
        let (Some(start), Some(end)) = (location(&w, p), location(&w, q)) else { continue };
        let drop = p.y - start.point.y + q.y - end.point.y;
        if drop < score {
            score = drop;
            best = Some((i, start))
        }
    }
    let (lower_mesh, first) = best.ok_or(NO_FLOOR)?;
    let mut lower = Work::new(&ngp.meshes[lower_mesh])?;
    let la = lower.insert(first, VERTEX_SNAP);
    let second = location(&lower, q).ok_or(NO_CUT)?;
    let lb = lower.insert(second, VERTEX_SNAP);
    if la == lb {
        return Err(NO_CUT);
    }
    let mut cut = lower.clone();
    let mut down = if cut.recover(la, lb) && cut.clear_behind(la, lb, xz(outward), BACK_DEPTH) {
        lower = cut;
        vec![la, lb]
    } else {
        lower.open_path(la, lb).ok_or(NO_CUT)?
    };
    let bottom = down.iter().map(|&v| lower.vertices[v].y).fold(f32::MAX, f32::min);
    let mut work = BTreeMap::new();
    if lower_mesh == mesh {
        upper = lower
    } else {
        for v in &mut down {
            *v = upper.add_vertex(lower.vertices[*v])
        }
        work.insert(lower_mesh, lower);
    }
    let top = ledge(&upper, a, b).ok_or(NO_CUT)?;
    let edge = if upper.directed(top, a, b) {
        down.reverse();
        [b, a]
    } else {
        [a, b]
    };
    let flags = flags::with_type(upper.flags[top] & flags::LEVEL, 0x40);
    let faces = add_strip(&mut upper, edge, &down, flags);
    let result = Strip {
        mesh,
        strip_faces: faces.len(),
        bottom_points: down.len(),
        top_joined: true,
        bottom_joined: true,
        bottom_mesh: Some(lower_mesh),
        top: p.y.max(q.y),
        bottom,
        min_slope: min_slope(&upper, &faces),
        ..Default::default()
    };
    work.insert(mesh, upper);
    finish(ngp, work, result)
}
