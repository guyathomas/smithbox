//! Cutting a box out of a triangle mesh.
//!
//! Triangles wholly inside the box are removed, triangles wholly outside are kept as they are, and triangles that
//! cross it are cut along its faces: only the part outside the box is kept, triangulated again, with the material and
//! shape key of the triangle it came from.
//!
//! The cut is worked out in the box's unit space (-0.5 to 0.5 on each axis), which the caller gives as a matrix from
//! the space of the mesh. That map is affine, so a point a fraction along an edge in one space is the same fraction
//! along it in the other, and new points are placed in the mesh's own space by that fraction.
//!
//! So that the mesh stays welded along the cut, a point where an original edge crosses a face of the box is made once
//! and shared by both triangles of that edge; one within a millimetre of an end of its edge is that end. A triangle
//! that only touches the box is kept, but split at any points its cut neighbours left on their shared edges, so there
//! are no T-junctions along the cut. The part inside the box is found by clipping the triangle to each face in turn
//! (Sutherland-Hodgman); the part kept is the triangle with that convex piece taken out, traced as loops of the
//! triangle's outline and the piece's inner edges, then ear-clipped. Where the box is inside a large triangle without
//! reaching its edges, the triangle is first split in three about the middle of the piece, so each part is notched
//! rather than holed.

use std::collections::HashMap;

use sb_containers::sort_unstable_dotnet;
use sb_io::{Error, Matrix4x4, Result, Vector2, Vector3};

use crate::{compare, corners, pack};

/// Crossings closer than this to an end of their edge, as a fraction of it, are taken as the end.
const PARAMETER_EPSILON: f32 = 1e-6;
/// Crossings closer than this (in the mesh's units, metres) to an end of their edge are taken as the end, so a face
/// passing just by a vertex doesn't leave a sliver.
const SNAP_DISTANCE: f32 = 1e-3;
/// Areas (square metres) at or below this have nothing to collide with.
const AREA_EPSILON: f32 = 1e-8;
/// The edges of a triangle (one bit each) that each of its corners is on: edge 0 goes from corner 0 to 1, and so on.
const CORNER_EDGES: [u8; 3] = [0b101, 0b011, 0b110];

/// A mesh with a box cut out.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Subtraction {
    /// Those that are still used, in the order of their first use.
    pub vertices: Vec<Vector3>,
    pub triangles: Vec<[i32; 3]>,
    /// The material of each triangle, and its key: that of the triangle it was cut from.
    pub materials: Vec<u32>,
    pub keys: Vec<u32>,
    /// How many of the original triangles were taken out whole.
    pub removed: usize,
    /// How many were cut and partly kept.
    pub cut: usize,
}

impl Subtraction {
    pub fn is_changed(&self) -> bool {
        self.removed > 0 || self.cut > 0
    }
}

/// How many triangles the box would remove and how many it would cut. `to_box` takes a point of the mesh into the
/// box's unit space.
pub fn count(vertices: &[Vector3], triangles: &[[i32; 3]], to_box: &Matrix4x4) -> Result<(usize, usize)> {
    let mut cutter = Cutter::new(vertices, to_box);
    let (mut removed, mut cut) = (0, 0);
    for &triangle in triangles {
        match cutter.count(corners(triangle, vertices.len())?) {
            Outcome::Kept => {}
            Outcome::Removed => removed += 1,
            Outcome::Cut => cut += 1,
        }
    }
    Ok((removed, cut))
}

/// Cuts the box out of the mesh, which has a material and a key for each triangle. `to_box` takes a point of the mesh
/// into the box's unit space.
pub fn subtract(
    vertices: &[Vector3],
    triangles: &[[i32; 3]],
    materials: &[u32],
    keys: &[u32],
    to_box: &Matrix4x4,
) -> Result<Subtraction> {
    if materials.len() < triangles.len() || keys.len() < triangles.len() {
        return Err(Error::invalid_operation("Not every triangle has a material and a key."));
    }
    let mut cutter = Cutter::new(vertices, to_box);
    let (mut removed, mut cut) = (0, 0);
    for ((&triangle, &material), &key) in triangles.iter().zip(materials).zip(keys) {
        match cutter.cut(Source { corners: corners(triangle, vertices.len())?, material, key }) {
            Outcome::Kept => {}
            Outcome::Removed => removed += 1,
            Outcome::Cut => cut += 1,
        }
    }
    cutter.keep_deferred();
    Ok(Subtraction { removed, cut, ..cutter.compact() })
}

enum Outcome {
    Kept,
    Removed,
    Cut,
}

/// A triangle to cut, and what its parts take from it.
#[derive(Clone, Copy)]
struct Source {
    corners: [usize; 3],
    material: u32,
    key: u32,
}

/// A corner of a clipped polygon: its vertex, and the edges of the triangle it lies on (as in [`CORNER_EDGES`]).
#[derive(Clone, Copy)]
struct ClipVertex {
    id: usize,
    edges: u8,
}

#[derive(Default)]
struct Cutter {
    /// Positions in the mesh's space, and the same points in the box's unit space. New points are added to both.
    positions: Vec<Vector3>,
    box_positions: Vec<Vector3>,
    /// The point where an edge (its lower and higher vertex) crosses a face, made once for both its triangles.
    edge_points: HashMap<(usize, usize, usize), usize>,
    /// The new points made on each edge, whichever face they are on.
    points_on_edge: HashMap<(usize, usize), Vec<usize>>,
    /// Triangles that reach the box without any of their area being inside it.
    deferred: Vec<Source>,
    triangles: Vec<[usize; 3]>,
    materials: Vec<u32>,
    keys: Vec<u32>,
}

impl Cutter {
    fn new(vertices: &[Vector3], to_box: &Matrix4x4) -> Self {
        Self {
            positions: vertices.to_vec(),
            box_positions: vertices.iter().map(|v| v.transform(to_box)).collect(),
            ..Self::default()
        }
    }

    /// What happens to a triangle that is apart from the box on an axis, or has every corner in it. None if it has to
    /// be clipped to tell.
    fn without_clipping(&self, corners: [usize; 3]) -> Option<Outcome> {
        let [a, b, c] = corners.map(|i| self.box_positions[i]);
        let (min, max) = (a.min(b.min(c)), a.max(b.max(c)));
        let is_inside = |p: Vector3| p.x.abs() <= 0.5 && p.y.abs() <= 0.5 && p.z.abs() <= 0.5;
        if min.x > 0.5 || min.y > 0.5 || min.z > 0.5 || max.x < -0.5 || max.y < -0.5 || max.z < -0.5 {
            Some(Outcome::Kept)
        } else if is_inside(a) && is_inside(b) && is_inside(c) {
            Some(Outcome::Removed)
        } else {
            None
        }
    }

    fn count(&mut self, corners: [usize; 3]) -> Outcome {
        if let Some(outcome) = self.without_clipping(corners) {
            return outcome;
        }
        match self.clip_to_box(corners) {
            None => Outcome::Kept,
            Some(inside) if self.is_whole(&inside, corners) => Outcome::Removed,
            Some(_) => Outcome::Cut,
        }
    }

    fn cut(&mut self, source: Source) -> Outcome {
        match self.without_clipping(source.corners) {
            Some(Outcome::Kept) => {
                self.emit(source.corners, source);
                Outcome::Kept
            }
            Some(outcome) => outcome,
            None => self.cut_across(source, true),
        }
    }

    fn cut_across(&mut self, source: Source, can_split: bool) -> Outcome {
        let Some(inside) = self.clip_to_box(source.corners) else {
            // Only touches the box: kept, but a neighbour cut along a shared edge may put points on it
            self.deferred.push(source);
            return Outcome::Kept;
        };
        if self.is_whole(&inside, source.corners) {
            return Outcome::Removed;
        }

        // The piece inside doesn't reach the triangle's outline: split about its middle, so each part is notched
        if inside.iter().all(|v| v.edges == 0) {
            if !can_split {
                // Hardly ever happens, as the middle is inside the box; kept whole rather than left with a hole
                self.deferred.push(source);
                return Outcome::Kept;
            }
            let middle = |positions: &[Vector3]| {
                inside.iter().fold(Vector3::ZERO, |sum, v| sum + positions[v.id]) / inside.len() as f32
            };
            let middle = self.add_vertex(middle(&self.positions), middle(&self.box_positions));
            let [a, b, c] = source.corners;
            for corners in [[a, b, middle], [b, c, middle], [c, a, middle]] {
                self.cut_across(Source { corners, ..source }, false);
            }
            return Outcome::Cut;
        }

        for outline in self.outside_loops(source.corners, &inside) {
            self.triangulate(&outline, source);
        }
        Outcome::Cut
    }

    /// Whether the piece inside the box is all of the triangle.
    fn is_whole(&self, inside: &[ClipVertex], corners: [usize; 3]) -> bool {
        self.polygon_area(inside) >= self.area(corners) * (1.0 - 1e-5)
    }

    /// The part of the triangle inside the box, as a convex polygon wound as the triangle is, or None if no part of
    /// it with any area is.
    fn clip_to_box(&mut self, corners: [usize; 3]) -> Option<Vec<ClipVertex>> {
        let mut polygon: Vec<_> = (0..3).map(|i| ClipVertex { id: corners[i], edges: CORNER_EDGES[i] }).collect();
        for face in 0..6 {
            if polygon.len() < 3 {
                break;
            }
            let mut clipped: Vec<ClipVertex> = Vec::with_capacity(polygon.len() + 2);
            let mut add = |vertex: ClipVertex| {
                if clipped.last().is_none_or(|last| last.id != vertex.id) {
                    clipped.push(vertex);
                }
            };
            for (i, &current) in polygon.iter().enumerate() {
                let next = polygon[(i + 1) % polygon.len()];
                let distances = [current, next].map(|v| face_distance(self.box_positions[v.id], face));
                let [current_in, next_in] = distances.map(|distance| distance <= 0.0);
                if current_in {
                    add(current);
                }
                if current_in != next_in {
                    add(self.crossing(corners, current, next, distances, face));
                }
            }
            // The first and last may be the same point
            while clipped.len() > 1 && clipped.first().map(|v| v.id) == clipped.last().map(|v| v.id) {
                clipped.pop();
            }
            polygon = clipped;
        }
        if polygon.len() < 3 || self.polygon_area(&polygon) <= AREA_EPSILON {
            return None;
        }
        Some(polygon)
    }

    /// Where a side of the polygon crosses a face, given how far its ends are from it. On an edge of the triangle, the
    /// point is the edge's own crossing, shared with the other triangle of the edge; otherwise it is a new point
    /// inside the triangle.
    fn crossing(
        &mut self,
        corners: [usize; 3],
        current: ClipVertex,
        next: ClipVertex,
        [current_distance, next_distance]: [f32; 2],
        face: usize,
    ) -> ClipVertex {
        let shared = current.edges & next.edges;
        if shared != 0 {
            let edge = match shared {
                0b001 => 0,
                0b010 => 1,
                _ => 2,
            };
            let id = self.edge_point(corners[edge], corners[(edge + 1) % 3], face);
            // A crossing at a corner is the corner itself
            let edges = corners.iter().position(|&corner| corner == id).map_or(1 << edge, |i| CORNER_EDGES[i]);
            return ClipVertex { id, edges };
        }

        // Not snapped by distance: a point on the triangle's outline is shared with a neighbour, which doesn't make
        // this crossing, so snapping to it would put the piece's corner where the neighbour's isn't
        let t = current_distance / (current_distance - next_distance);
        if t <= PARAMETER_EPSILON {
            return current;
        }
        if t >= 1.0 - PARAMETER_EPSILON {
            return next;
        }
        ClipVertex { id: self.add_between(current.id, next.id, t), edges: 0 }
    }

    /// The point where an edge of the mesh crosses a face, worked out from the edge's two vertices in the same order
    /// whichever triangle asks, so both triangles of the edge get the same vertex.
    fn edge_point(&mut self, u: usize, w: usize, face: usize) -> usize {
        let (low, high) = (u.min(w), u.max(w));
        if let Some(&id) = self.edge_points.get(&(low, high, face)) {
            return id;
        }

        let low_distance = face_distance(self.box_positions[low], face);
        let denominator = low_distance - face_distance(self.box_positions[high], face);
        let t = if denominator.abs() < 1e-12 { 0.5 } else { (low_distance / denominator).clamp(0.0, 1.0) };
        let length = self.positions[low].distance(self.positions[high]);

        // A crossing next to an end is the end itself: both triangles of the edge snap the same way, as they share
        // this point, so no sliver or crack is left there
        let id = if t <= PARAMETER_EPSILON || t * length <= SNAP_DISTANCE {
            low
        } else if t >= 1.0 - PARAMETER_EPSILON || (1.0 - t) * length <= SNAP_DISTANCE {
            high
        } else {
            let id = self.add_between(low, high, t);
            self.points_on_edge.entry((low, high)).or_default().push(id);
            id
        };
        self.edge_points.insert((low, high, face), id);
        id
    }

    fn add_between(&mut self, a: usize, b: usize, t: f32) -> usize {
        let position = self.positions[a].lerp(self.positions[b], t);
        self.add_vertex(position, self.box_positions[a].lerp(self.box_positions[b], t))
    }

    fn add_vertex(&mut self, position: Vector3, box_position: Vector3) -> usize {
        self.positions.push(position);
        self.box_positions.push(box_position);
        self.positions.len() - 1
    }

    /// Keeps the triangles that only touched the box. A cut neighbour may have left points on a shared edge (where its
    /// piece inside the box reaches the edge): the triangle is then split at them, so the edge stays welded.
    fn keep_deferred(&mut self) {
        let mut is_used = vec![false; self.positions.len()];
        self.triangles.iter().flatten().for_each(|&id| is_used[id] = true);
        for source in std::mem::take(&mut self.deferred) {
            let mut outline = Vec::new();
            for (start, end) in sides(&source.corners) {
                outline.push(start);
                let Some(points) = self.points_on_edge.get(&(start.min(end), start.max(end))) else { continue };
                let mut points: Vec<_> = points.iter().copied().filter(|&id| is_used[id]).collect();
                points.sort_by(|&a, &b| compare(self.along(a, start, end), self.along(b, start, end)));
                outline.extend(points);
            }
            if outline.len() == 3 {
                self.emit(source.corners, source);
            } else {
                self.triangulate(&outline, source);
            }
        }
    }

    /// Orders points by how far they are along an edge.
    fn along(&self, id: usize, start: usize, end: usize) -> f64 {
        let start = self.positions[start];
        (self.positions[id] - start).dot(self.positions[end] - start).into()
    }

    /// The outlines of what is left of the triangle once the piece inside the box is taken out, wound as the triangle
    /// is: the triangle's outline where it isn't the piece's, and the piece's inner sides run backwards.
    fn outside_loops(&self, corners: [usize; 3], inside: &[ClipVertex]) -> Vec<Vec<usize>> {
        // The triangle's outline, with the piece's points on each edge in order along it
        let mut outline = Vec::new();
        for (edge, (start, end)) in sides(&corners).enumerate() {
            outline.push(start);
            let on_edge = inside.iter().filter(|v| v.edges == 1 << edge && v.id != start && v.id != end);
            let mut on_edge: Vec<_> = on_edge.map(|v| (v.id, self.along(v.id, start, end))).collect();
            sort_unstable_dotnet(&mut on_edge, |a, b| compare(a.1, b.1).is_lt());
            for (id, _) in on_edge {
                if outline.last() != Some(&id) {
                    outline.push(id);
                }
            }
        }

        let piece: Vec<_> = inside.iter().map(|v| v.id).collect();
        let mut piece_sides = Vec::new();
        for side in sides(&piece) {
            if !piece_sides.contains(&side) {
                piece_sides.push(side);
            }
        }
        let outline_sides: Vec<_> = sides(&outline).collect();
        // A side of the outline inside the box is taken out
        let mut outer = Path::default();
        for side in outline_sides.iter().filter(|side| !piece_sides.contains(side)) {
            outer.set(side.0, side.1);
        }
        // The piece's sides across the triangle, run backwards so what is left is on their left as well
        let mut inner = Path::default();
        for side in piece_sides.iter().filter(|side| !outline_sides.contains(side)) {
            inner.set(side.1, side.0);
        }

        let mut loops = Vec::new();
        let max_steps = (outline.len() + inside.len() + 4) * 2;
        while let Some(&(start, _)) = outer.0.first() {
            let mut outline = Vec::new();
            let mut current = start;
            let mut came_along_outline = false;
            for _ in 0..max_steps {
                outline.push(current);
                // Where the piece touches the outline at one point, the loop turns in along the piece rather than
                // carrying on, so the piece isn't left inside what is kept
                let turn = if came_along_outline { inner.take(current) } else { None };
                (current, came_along_outline) = if let Some(next) = turn {
                    (next, false)
                } else if let Some(next) = outer.take(current) {
                    (next, true)
                } else if let Some(next) = inner.take(current) {
                    (next, false)
                } else {
                    break;
                };
            }
            // Closed on itself: the last point added is the first
            if outline.len() > 1 && outline.first() == outline.last() {
                outline.pop();
            }
            if outline.len() >= 3 {
                loops.push(outline);
            }
        }
        loops
    }

    /// Ear-clips a loop in the plane of the triangle it is part of, which it is wound the same way as.
    fn triangulate(&mut self, outline: &[usize], source: Source) {
        let [a, b, c] = source.corners.map(|i| self.positions[i]);
        let normal = (b - a).cross(c - a);
        if normal.length_squared() < 1e-20 {
            return;
        }
        let u = (b - a).normalize();
        let v = normal.cross(u).normalize();
        let flat = |&id: &usize| {
            let offset = self.positions[id] - a;
            (id, Vector2::new(offset.dot(u), offset.dot(v)))
        };
        let mut polygon: Vec<(usize, Vector2)> = outline.iter().map(flat).collect();

        for _ in 0..polygon.len() * polygon.len() + 16 {
            let count = polygon.len();
            if count <= 3 {
                break;
            }
            let around = |i: usize| [polygon[(i + count - 1) % count], polygon[i], polygon[(i + 1) % count]];
            let ear = (0..count).find(|&i| {
                let ear = around(i);
                let [prev, current, next] = ear.map(|v| v.1);
                if turn(prev, current, next) <= AREA_EPSILON {
                    return false;
                }
                let mut others = polygon.iter().filter(|other| ear.iter().all(|v| v.0 != other.0));
                !others.any(|other| is_in_triangle(other.1, prev, current, next))
            });
            if let Some(i) = ear {
                self.emit(around(i).map(|v| v.0), source);
                polygon.remove(i);
                continue;
            }
            // No ear: a corner with no turn is dropped, which leaves its neighbours' side straight
            let straight = (0..count).find(|&i| {
                let [prev, current, next] = around(i).map(|v| v.1);
                turn(prev, current, next).abs() <= AREA_EPSILON
            });
            match straight {
                Some(i) => polygon.remove(i),
                None => break,
            };
        }

        // What is left after the ears: a last triangle, or a loop that couldn't be clipped (one that touches itself),
        // fanned. A triangle turned the other way from the one it came from would overlap its neighbours, so it is
        // left out (it can only be a sliver, where a face of the box passes a hair's breadth from an edge).
        if let Some((first, rest)) = polygon.split_first() {
            for pair in rest.windows(2) {
                if turn(first.1, pair[0].1, pair[1].1) > 0.0 {
                    self.emit([first.0, pair[0].0, pair[1].0], source);
                }
            }
        }
    }

    /// Keeps a triangle, unless its corners are on one line and leave no area to collide with.
    fn emit(&mut self, corners: [usize; 3], source: Source) {
        let [a, b, c] = corners;
        if a == b || b == c || c == a || self.area(corners) <= AREA_EPSILON {
            return;
        }
        self.triangles.push(corners);
        self.materials.push(source.material);
        self.keys.push(source.key);
    }

    fn area(&self, corners: [usize; 3]) -> f32 {
        let [a, b, c] = corners.map(|i| self.positions[i]);
        (b - a).cross(c - a).length() * 0.5
    }

    fn polygon_area(&self, polygon: &[ClipVertex]) -> f32 {
        let Some((first, rest)) = polygon.split_first() else { return 0.0 };
        let offset = |v: &ClipVertex| self.positions[v.id] - self.positions[first.id];
        rest.windows(2).fold(Vector3::ZERO, |sum, v| sum + offset(&v[0]).cross(offset(&v[1]))).length() * 0.5
    }

    /// The kept triangles, with only the vertices they use.
    fn compact(self) -> Subtraction {
        let position = |id: usize| self.positions[id];
        let (vertices, triangles) = pack(self.triangles.into_iter(), self.positions.len(), position);
        Subtraction { vertices, triangles, materials: self.materials, keys: self.keys, ..Subtraction::default() }
    }
}

/// Where each point of an outline leads. Goes through the points in the order they were first set.
#[derive(Default)]
struct Path(Vec<(usize, usize)>);

impl Path {
    fn set(&mut self, from: usize, to: usize) {
        match self.0.iter_mut().find(|step| step.0 == from) {
            Some(step) => step.1 = to,
            None => self.0.push((from, to)),
        }
    }

    fn take(&mut self, from: usize) -> Option<usize> {
        let index = self.0.iter().position(|step| step.0 == from)?;
        Some(self.0.remove(index).1)
    }
}

/// Each point of a closed outline with the one after it.
fn sides(outline: &[usize]) -> impl Iterator<Item = (usize, usize)> + '_ {
    outline.iter().copied().zip(outline.iter().copied().cycle().skip(1))
}

/// How far a point (in the box's unit space) is outside a face: x+, x-, y+, y-, z+, z-.
fn face_distance(p: Vector3, face: usize) -> f32 {
    let value = match face / 2 {
        0 => p.x,
        1 => p.y,
        _ => p.z,
    };
    (if face.is_multiple_of(2) { value } else { -value }) - 0.5
}

/// Twice the area of a triangle, above zero if it turns anticlockwise.
fn turn(a: Vector2, b: Vector2, c: Vector2) -> f32 {
    (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)
}

/// Whether a point is inside a triangle or on its sides (wound anticlockwise).
fn is_in_triangle(p: Vector2, a: Vector2, b: Vector2, c: Vector2) -> bool {
    const EPSILON: f32 = -1e-7;
    turn(a, b, p) >= EPSILON && turn(b, c, p) >= EPSILON && turn(c, a, p) >= EPSILON
}
