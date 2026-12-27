//! Ladders and drops of an NGP: strips of faces between two floors, cut into them as in the games' files.

use std::collections::{BTreeMap, HashMap, HashSet};

use sb_io::{Vector2, Vector3};
use sb_nav::ngp::ids;
use sb_nav::Ngp;

use super::flags::{self, ATTRIBUTE_MASK, DEFAULT_LEVEL, DROP, LADDER, LADDER_LANDING, LEVEL_MASK};
use super::geometry::slope;
use super::models::{is_within_limits, set_meshes};
use super::rebuild::ends;
use super::work_mesh::{flat, Location, WorkMesh, CORNER_SNAP};
use crate::nav_model::{min, EditError, EditResult};

const LADDER_WIDTH: f32 = 0.70;
const LANDING_DEPTH: f32 = 0.70;
const LADDER_ROW_HEIGHT: f32 = 2.5;
/// How much of the floor behind a strip is cut away.
const BACK_DEPTH: f32 = 0.05;
const LANDING_SNAP: f32 = 1.0;
/// How far from the floor's height the corners of a landing may be.
const LANDING_TOLERANCE: f32 = 0.75;

macro_rules! refused {
    ($name:literal) => {
        EditError::Refused(concat!("MAP_Navigation_Ngp_Strip_Problem_", $name))
    };
}

/// A strip that was made.
#[derive(Debug, Clone, PartialEq)]
pub struct Strip {
    /// The mesh with its faces
    pub mesh: usize,
    /// The meshes that have changed
    pub changed: Vec<usize>,
    /// The mesh whose floor its lower end is joined to
    pub bottom_mesh: Option<usize>,
    pub top_mesh: Option<usize>,
    pub bottom: f32,
    pub top: f32,
    pub strip_faces: usize,
    pub landing_faces: usize,
    /// In degrees
    pub min_slope: f32,
    /// How it was joined, or why not
    pub notes: Vec<String>,
    /// 1 if all faces of a ladder look forward, -1 if all look back, and 0 for some of each
    pub facing: i32,
    /// The vertices along the lower end of a drop
    pub bottom_points: usize,
}

/// The meshes that a strip changes.
type Work = BTreeMap<usize, WorkMesh>;

fn work_on(ngp: &Ngp, work: &mut Work, mesh: usize) {
    work.entry(mesh).or_insert_with(|| WorkMesh::new(&ngp.meshes[mesh]));
}

/// Puts the changed meshes into the NGP. Returns their numbers.
fn finish(ngp: &mut Ngp, work: &Work) -> EditResult<Vec<usize>> {
    let meshes: BTreeMap<_, _> = work.iter().map(|(&mesh, work)| (mesh, work.finish())).collect();
    // A mesh with too many vertices has numbers that went over, but its lists have all of them
    if !meshes.values().all(is_within_limits) {
        return Err(refused!("Limit"));
    }
    set_meshes(ngp, meshes)?;
    Ok(work.keys().copied().collect())
}

/// The best floor for a point: one that is there rather than one beside it, and then the nearest.
fn find_floor(ngp: &Ngp, p: Vector2, near: f32, accept: &dyn Fn(f32) -> bool, snap: f32) -> Option<(usize, Location)> {
    let mut best: Option<(usize, Location)> = None;
    let mut best_score = f32::MAX;
    for (m, mesh) in ngp.meshes.iter().enumerate() {
        let Some(location) = WorkMesh::new(mesh).locate(p, near, accept, snap) else { continue };
        let is_inside = location.edge.is_none();
        let is_best_inside = best.is_some_and(|(_, best)| best.edge.is_none());
        let beside = if is_inside { 0.0 } else { flat(location.point).distance(p) };
        let score = (location.point.y - near).abs() + beside;
        if (is_inside && !is_best_inside) || (is_inside == is_best_inside && score < best_score) {
            best = Some((m, location));
            best_score = score;
        }
    }
    best
}

/// A ladder while it is being made.
struct Ladder<'a> {
    ngp: &'a Ngp,
    work: Work,
    /// The mesh that gets its faces
    home: usize,
    foot: Vector3,
    side: Vector3,
    /// The level of the last floor it was joined to
    level: u32,
    landing_faces: usize,
    notes: Vec<String>,
}

/// Makes a ladder at a foot, with a landing at each end. It leads forward at the top, which is near `top_hint`. If no floor is
/// found it goes into `fallback_mesh`.
pub fn add_ladder(
    ngp: &mut Ngp,
    foot: Vector3,
    forward: Vector3,
    top_hint: f32,
    fallback_mesh: Option<usize>,
) -> EditResult<Strip> {
    let forward = Vector3::new(forward.x, 0.0, forward.z);
    if forward.length_squared() < 1e-8 {
        return Err(refused!("Ladder_Facing"));
    }
    let forward = forward.normalize();
    let side = Vector3::new(-forward.z, 0.0, forward.x) * (LADDER_WIDTH / 2.0);

    // The floor behind the foot, and the one ahead of the top, at least a metre higher
    let beside = forward * (LANDING_DEPTH / 2.0);
    let is_foot = |y: f32| (y - foot.y).abs() <= 1.0;
    let bottom_floor = find_floor(ngp, flat(foot - beside), foot.y, &is_foot, LANDING_SNAP);
    let bottom = bottom_floor.map_or(foot.y, |(_, location)| location.point.y);
    let is_top = |y: f32| y > bottom + 1.0 && (y - top_hint).abs() <= 1.5;
    let top_floor = find_floor(ngp, flat(foot + beside), top_hint, &is_top, LANDING_SNAP);
    let top = top_floor.map_or(top_hint, |(_, location)| location.point.y);
    if top < bottom + 1.0 {
        return Err(refused!("Ladder_Height"));
    }
    let [bottom_floor, top_floor] = [bottom_floor, top_floor].map(|floor| floor.map(|(mesh, _)| mesh));
    let home = bottom_floor.or(top_floor).or(fallback_mesh).filter(|&home| home < ngp.meshes.len());
    let home = home.ok_or(refused!("Ladder_No_Floor"))?;

    let mut ladder =
        Ladder { ngp, work: Work::new(), home, foot, side, level: DEFAULT_LEVEL, landing_faces: 0, notes: Vec::new() };
    work_on(ngp, &mut ladder.work, home);
    let (first, is_bottom_joined) = ladder.landing(bottom_floor, bottom, -forward, "bottom");
    let (last, is_top_joined) = ladder.landing(top_floor, top, forward, "top");
    let Ladder { mut work, level, landing_faces, notes, .. } = ladder;
    // A floor that nothing was joined to stays as it was
    let bottom_mesh = bottom_floor.filter(|_| is_bottom_joined);
    let top_mesh = top_floor.filter(|_| is_top_joined);
    work.retain(|&mesh, _| mesh == home || Some(mesh) == bottom_mesh || Some(mesh) == top_mesh);

    let mesh = work.get_mut(&home).ok_or(refused!("Ladder_No_Floor"))?;
    let height = |vertex: usize| mesh.vertices[vertex].y;
    let (bottom, top) = (height(first[0]), height(last[0]));
    let count = (((top - bottom) / LADDER_ROW_HEIGHT).ceil() as i32).max(1);
    let mut rows = vec![first];
    for row in 1..count {
        let t = row as f32 / count as f32;
        rows.push([0, 1].map(|i| {
            let at = mesh.vertices[first[i]].lerp(mesh.vertices[last[i]], t);
            mesh.add_vertex(at)
        }));
    }
    rows.push(last);
    // The other way round than the landing, whose edge the first row is on
    let landing = mesh.edge_faces(first).first().copied();
    let is_reversed = landing.is_some_and(|face| mesh.has_directed(face, first[0], first[1]));
    let flags = flags::with_type(level, LADDER);
    let mut added = Vec::new();
    for pair in rows.windows(2) {
        let ([a, b], [c, d]) = (pair[0], pair[1]);
        let faces = if is_reversed { [[b, a, c], [b, c, d]] } else { [[a, b, d], [a, d, c]] };
        added.extend(faces.map(|face| mesh.add_face(face, flags)));
    }
    let along = added.iter().filter(|&&f| normal(mesh, f).dot(forward) > 0.0).count();
    let facing = if along == added.len() {
        1
    } else if along == 0 {
        -1
    } else {
        0
    };
    let min_slope = min_slope(mesh, &added);
    Ok(Strip {
        mesh: home,
        changed: finish(ngp, &work)?,
        bottom_mesh,
        top_mesh,
        bottom,
        top,
        strip_faces: added.len(),
        landing_faces,
        min_slope,
        notes,
        facing,
        bottom_points: 0,
    })
}

impl Ladder<'_> {
    /// Makes the landing at one end, `away` from the ladder. Returns the ends of its edge on the ladder in the ladder's mesh,
    /// and whether it is part of a floor.
    fn landing(&mut self, floor: Option<usize>, y: f32, away: Vector3, end: &str) -> ([usize; 2], bool) {
        let at = Vector3::new(self.foot.x, y, self.foot.z);
        let inner = [at - self.side, at + self.side];
        let outer = inner.map(|corner| corner + away * LANDING_DEPTH);
        if let Some(floor) = floor {
            work_on(self.ngp, &mut self.work, floor);
            let edge = self.cut_landing(floor, inner, outer, away, end);
            if let Some(edge) = edge.or_else(|| self.bridge_landing(floor, inner, away, end)) {
                return (edge, true);
            }
        }

        // Not on a floor, but on its own
        let flags = flags::with_type(self.level, LADDER_LANDING);
        let Some(home) = self.work.get_mut(&self.home) else { return ([0, 0], false) };
        let [a, b, c, d] = [inner[0], inner[1], outer[1], outer[0]].map(|corner| home.add_vertex(corner));
        let looks_up = (inner[1] - inner[0]).cross(outer[1] - inner[0]).y > 0.0;
        let faces = if looks_up { [[a, c, b], [a, d, c]] } else { [[a, b, c], [a, c, d]] };
        faces.into_iter().for_each(|face| _ = home.add_face(face, flags));
        self.landing_faces += 2;
        ([a, b], false)
    }

    /// Cuts the landing into a floor. From the floor of another mesh it goes into the ladder's, and they meet at a gate.
    fn cut_landing(
        &mut self,
        floor: usize,
        inner: [Vector3; 2],
        outer: [Vector3; 2],
        away: Vector3,
        end: &str,
    ) -> Option<[usize; 2]> {
        let mesh = self.work.get_mut(&floor)?;
        let before = mesh.clone();
        let corners = [inner[0], inner[1], outer[1], outer[0]];
        let cut = match mesh.cut(&corners, LANDING_TOLERANCE, LANDING_SNAP, true, CORNER_SNAP) {
            Ok(cut) if mesh.clear_behind([cut.corners[0], cut.corners[1]], flat(away), BACK_DEPTH) => Ok(cut),
            Ok(_) => Err("behind not cleared".to_owned()),
            Err(why) => Err(why),
        };
        let cut = match cut {
            Ok(cut) => cut,
            Err(why) => {
                self.notes.push(format!("{end}: {why}"));
                *mesh = before;
                return None;
            }
        };
        // What was cut away can have split the landing's faces too
        let faces = mesh.faces_inside(&cut.around);
        let faces = faces.unwrap_or_else(|| cut.faces.into_iter().filter(|&f| mesh.faces[f].is_some()).collect());
        if let Some(&first) = faces.first() {
            self.level = mesh.flags[first] & LEVEL_MASK;
        }
        for &f in &faces {
            mesh.flags[f] = flags::with_type(mesh.flags[f] & !ATTRIBUTE_MASK, LADDER_LANDING);
        }
        self.landing_faces += faces.len();
        let edge = [cut.corners[0], cut.corners[1]];
        if floor == self.home {
            return Some(edge);
        }

        let mut taken = Vec::new();
        for f in faces {
            taken.extend(mesh.faces[f].map(|face| (face, mesh.flags[f])));
            mesh.remove_face(f);
        }
        let vertices = mesh.vertices.clone();
        let home = self.work.get_mut(&self.home)?;
        let mut numbers = HashMap::new();
        for (face, flags) in taken {
            let face = face.map(|v| *numbers.entry(v).or_insert_with(|| home.add_vertex(vertices[v])));
            home.add_face(face, flags);
        }
        Some(edge.map(|v| *numbers.entry(v).or_insert_with(|| home.add_vertex(vertices[v]))))
    }

    /// Joins the ladder to the open edge of a floor that ends before it. A generated floor keeps away from ledges.
    fn bridge_landing(&mut self, floor: usize, inner: [Vector3; 2], away: Vector3, end: &str) -> Option<[usize; 2]> {
        let mesh = self.work.get_mut(&floor)?;
        let reach = LANDING_DEPTH + LANDING_SNAP;
        let (path, face) = mesh.open_edge_ahead(inner, flat(away), reach, LANDING_TOLERANCE)?;
        self.level = mesh.flags[face] & LEVEL_MASK;
        let is_forward = mesh.has_directed(face, path[0], path[1]);
        let points: Vec<_> = path.iter().map(|&v| mesh.vertices[v]).collect();
        let home = self.work.get_mut(&self.home)?;
        let count = path.len();
        let mut down =
            if floor == self.home { path } else { points.into_iter().map(|point| home.add_vertex(point)).collect() };
        let [a, b] = inner.map(|corner| home.add_vertex(corner));
        let mut top = [a, b];
        if !is_forward {
            down.reverse();
            top = [b, a];
        }
        self.landing_faces += add_strip(home, top, &down, flags::with_type(self.level, LADDER_LANDING)).len();
        self.notes.push(format!("{end}: bridged to the floor's edge ({count} vertices)"));
        Some([a, b])
    }
}

fn normal(mesh: &WorkMesh, f: usize) -> Vector3 {
    let [a, b, c] = mesh.corners(f);
    (b - a).cross(c - a)
}

fn min_slope(mesh: &WorkMesh, faces: &[usize]) -> f32 {
    faces.iter().filter_map(|&f| slope(mesh.corners(f))).fold(90.0, min)
}

/// Fills the space between an edge and a line of vertices below it, always across the shorter way.
fn add_strip(mesh: &mut WorkMesh, top: [usize; 2], down: &[usize], flags: u32) -> Vec<usize> {
    let mut added = Vec::new();
    let (mut i, mut j) = (0, 0);
    let last = down.len() - 1;
    while i < 1 || j < last {
        let distance = |a: usize, b: usize| mesh.vertices[a].distance(mesh.vertices[b]);
        if j == last || (i < 1 && distance(top[1], down[j]) < distance(top[i], down[j + 1])) {
            added.push(mesh.add_face([top[0], top[1], down[j]], flags));
            i = 1;
        } else {
            added.push(mesh.add_face([top[i], down[j + 1], down[j]], flags));
            j += 1;
        }
    }
    added
}

/// The open edge of a mesh that is nearest to a point, within a distance: its vertices. Edges of gates don't count.
pub fn nearest_open_edge(ngp: &Ngp, mesh: usize, point: Vector3, max_distance: f32) -> Option<[usize; 2]> {
    let refs = ngp.gate_edge_refs.iter().filter(|&&edge| ids::mesh_of(edge) as usize == mesh);
    let gates: HashSet<_> = refs.map(|&edge| ids::index_of(edge)).collect();
    let mesh = ngp.meshes.get(mesh)?;
    let mut best = (None, max_distance);
    for (e, edge) in (0..).zip(&mesh.edges) {
        let is_open = usize::try_from(edge.face1).map_or(true, |face| face >= mesh.faces.len());
        let Some([a, b]) = ends(mesh, edge).filter(|_| is_open && !gates.contains(&e)) else { continue };
        let along = b - a;
        let length = along.length_squared();
        let t = if length < 1e-12 { 0.0 } else { ((point - a).dot(along) / length).clamp(0.0, 1.0) };
        let distance = point.distance(a + along * t);
        if distance < best.1 {
            best = (Some([edge.vertex_a as usize, edge.vertex_b as usize]), distance);
        }
    }
    best.0
}

/// How a drop looks for the floor below.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DropSettings {
    /// How far it leads away from the ledge
    pub run: f32,
    pub min_drop: f32,
    pub max_drop: f32,
    /// How far beside a floor its end may be
    pub snap: f32,
}

impl Default for DropSettings {
    fn default() -> Self {
        Self { run: 0.5, min_drop: 0.5, max_drop: 30.0, snap: 1.5 }
    }
}

impl DropSettings {
    /// Where one end of a drop comes down: at the foot of a wall, or else on the floor it reaches.
    fn place(&self, mesh: &WorkMesh, from: Vector3, outward: Vector3) -> Option<Location> {
        let is_below = |y: f32| y <= from.y - self.min_drop && y >= from.y - self.max_drop;
        let near = from.y - self.min_drop;
        let reach = (self.run + 0.25) / 2.0 + 0.05;
        let foot = mesh.locate_open_edge(flat(from + outward * (self.run / 2.0)), near, &is_below, reach);
        // Not where a floor below the ledge ends
        let leads_out = |foot: &Location| {
            let [a, b, c] = mesh.corners(foot.face);
            // Not `<= 0`: NaN leads out too
            !matches!(((a + b + c) / 3.0 - foot.point).dot(outward).partial_cmp(&0.0), Some(order) if order.is_le())
        };
        foot.filter(leads_out).or_else(|| mesh.locate(flat(from + outward * self.run), near, &is_below, self.snap))
    }
}

/// Makes a drop from an open edge of a mesh, named by its vertices, to the floor below it.
pub fn add_drop(ngp: &mut Ngp, mesh: usize, edge: [usize; 2], settings: &DropSettings) -> EditResult<Strip> {
    let [a, b] = edge;
    let no_edge = || refused!("Drop_No_Edge");
    let upper = WorkMesh::new(ngp.meshes.get(mesh).ok_or_else(no_edge)?);
    if a.max(b) >= upper.vertices.len() {
        return Err(no_edge());
    }
    let [ledge] = upper.edge_faces(edge)[..] else { return Err(no_edge()) };
    let [from, to] = edge.map(|v| upper.vertices[v]);
    let centre = |[a, b, c]: [Vector3; 3]| (a + b + c) / 3.0;
    let outward = Vector3::new(-(to.z - from.z), 0.0, to.x - from.x);
    if outward.length_squared() < 1e-8 {
        return Err(no_edge());
    }
    let mut outward = outward.normalize();
    if outward.dot(centre(upper.corners(ledge)) - (from + to) / 2.0) > 0.0 {
        outward = -outward;
    }

    // The mesh with the nearest floor below both ends
    let mut lower = (None, f32::MAX);
    for (m, other) in ngp.meshes.iter().enumerate() {
        let other = WorkMesh::new(other);
        let places = [from, to].map(|end| settings.place(&other, end, outward));
        let [Some(first), Some(second)] = places else { continue };
        let score = from.y - first.point.y + to.y - second.point.y;
        if score < lower.1 {
            lower = (Some(m), score);
        }
    }
    let lower = lower.0.ok_or(refused!("Drop_No_Floor"))?;
    let mut work = Work::from([(mesh, upper)]);
    work_on(ngp, &mut work, lower);
    let no_cut = || refused!("Drop_No_Cut");
    let floor = work.get_mut(&lower).ok_or_else(no_cut)?;
    let bottom = cut_bottom(floor, settings, [from, to], outward).ok_or_else(no_cut)?;
    let points: Vec<_> = bottom.iter().map(|&v| floor.vertices[v]).collect();

    // The cut can have split the ledge's face
    let upper = work.get_mut(&mesh).ok_or_else(no_cut)?;
    let [ledge] = upper.edge_faces(edge)[..] else { return Err(no_cut()) };
    let mut down = if lower == mesh {
        bottom
    } else {
        // In another mesh, so they meet at a gate
        points.iter().map(|&point| upper.add_vertex(point)).collect()
    };
    let mut top = [b, a];
    if !upper.has_directed(ledge, a, b) {
        top = [a, b];
    } else {
        down.reverse();
    }
    let flags = flags::with_type(upper.flags[ledge] & LEVEL_MASK, DROP);
    let added = add_strip(upper, top, &down, flags);
    let min_slope = min_slope(upper, &added);
    Ok(Strip {
        mesh,
        changed: finish(ngp, &work)?,
        bottom_mesh: Some(lower),
        top_mesh: Some(mesh),
        bottom: points.iter().map(|point| point.y).fold(f32::INFINITY, min),
        top: from.y.max(to.y),
        strip_faces: added.len(),
        landing_faces: 0,
        min_slope,
        notes: Vec::new(),
        facing: 0,
        bottom_points: points.len(),
    })
}

/// The lower end of a drop: a straight cut with the floor behind it cut away, or else along the open edges.
fn cut_bottom(
    floor: &mut WorkMesh,
    settings: &DropSettings,
    ends: [Vector3; 2],
    outward: Vector3,
) -> Option<Vec<usize>> {
    let first = settings.place(floor, ends[0], outward)?;
    let first = floor.insert(first, super::work_mesh::VERTEX_SNAP);
    let second = settings.place(floor, ends[1], outward)?;
    let second = floor.insert(second, super::work_mesh::VERTEX_SNAP);
    if first == second {
        return None;
    }
    let before = floor.clone();
    if floor.recover(first, second) && floor.clear_behind([first, second], flat(outward), BACK_DEPTH) {
        return Some(vec![first, second]);
    }
    *floor = before;
    floor.open_path(first, second)
}
