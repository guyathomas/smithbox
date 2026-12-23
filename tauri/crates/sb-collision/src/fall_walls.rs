//! Fall protection walls: which outer edges of a mesh can be fallen off, and the upright strips along them.

use std::collections::HashMap;

use sb_io::{Matrix4x4, Vector2, Vector3};

/// Which outer edges of a mesh get walls, by the world direction they face. North is +Z and east +X, as the open
/// world's map numbers go up.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Direction {
    #[default]
    All,
    North,
    East,
    South,
    West,
}

/// The edges of one strip, so a long run of edges doesn't make one large body (the games' longest have around 64
/// triangles).
pub const MAX_SEGMENTS_PER_BODY: usize = 32;

/// The default for [`DropFilter::min_normal_y`]: slopes up to about 60 degrees.
pub const WALKABLE_NORMAL_Y: f32 = 0.5;

/// How far past an edge the ground is looked for.
pub const PROBE_DISTANCE: f32 = 0.25;

/// How far above an edge the look for ground starts, so ground a little higher (a kerb, a step up) counts as ground
/// rather than a drop.
pub const PROBE_RISE: f32 = 0.5;

/// Corners closer than this are the same vertex, as decoded meshes store shared vertices per section.
const WELD_TOLERANCE: f32 = 1e-3;

/// By x and z.
type Cell = (i32, i32);

/// The ground to look for past an edge: world triangles bucketed on a flat grid, so the highest one under a point is
/// found from the few in its cell.
#[derive(Debug, Clone, Default)]
pub struct Ground {
    triangles: Vec<[Vector3; 3]>,
    cells: HashMap<Cell, Vec<usize>>,
    /// Triangles over more cells than are worth filling, with the first and last cell.
    wide: Vec<(usize, Cell, Cell)>,
}

impl Ground {
    const CELL_SIZE: f32 = 2.0;
    const MAX_CELLS: u64 = 1 << 12;

    pub fn triangle_count(&self) -> usize {
        self.triangles.len()
    }

    /// Adds triangles (corners in threes), placed in the world by the matrix. Walls and other upright faces can't be
    /// stood on, so they are left out.
    pub fn add(&mut self, corners: &[Vector3], world: &Matrix4x4) {
        for corners in corners.as_chunks::<3>().0 {
            let [a, b, c] = corners.map(|p| p.transform(world));
            let normal = (b - a).cross(c - a);
            if normal.length_squared() < 1e-12 || normal.normalize().y.abs() < 0.1 {
                continue;
            }

            let index = self.triangles.len();
            self.triangles.push([a, b, c]);
            let first = Self::cell(a.min(b.min(c)));
            let last = Self::cell(a.max(b.max(c)));
            let side = |first: i32, last: i32| (i64::from(last) - i64::from(first) + 1).max(0) as u64;
            if side(first.0, last.0).saturating_mul(side(first.1, last.1)) > Self::MAX_CELLS {
                self.wide.push((index, first, last));
                continue;
            }
            for x in first.0..=last.0 {
                for z in first.1..=last.1 {
                    self.cells.entry((x, z)).or_default().push(index);
                }
            }
        }
    }

    fn cell(p: Vector3) -> Cell {
        ((p.x / Self::CELL_SIZE).floor() as i32, (p.z / Self::CELL_SIZE).floor() as i32)
    }

    /// The height of the highest ground straight below a point (or at it), or `None` if there is none.
    pub fn highest_below(&self, point: Vector3) -> Option<f32> {
        let cell = Self::cell(point);
        let near = self.cells.get(&cell).into_iter().flatten().copied();
        let wide = self
            .wide
            .iter()
            .filter(|(_, first, last)| (first.0..=last.0).contains(&cell.0) && (first.1..=last.1).contains(&cell.1));

        let mut best = None;
        for triangle in near.chain(wide.map(|(triangle, ..)| *triangle)) {
            // Where the point lies over the triangle, flat
            let [a, b, c] = self.triangles[triangle];
            let d = (b.z - c.z) * (a.x - c.x) + (c.x - b.x) * (a.z - c.z);
            if d.abs() < 1e-10 {
                continue;
            }
            let u = ((b.z - c.z) * (point.x - c.x) + (c.x - b.x) * (point.z - c.z)) / d;
            let v = ((c.z - a.z) * (point.x - c.x) + (a.x - c.x) * (point.z - c.z)) / d;
            let w = 1.0 - u - v;
            if u < -1e-5 || v < -1e-5 || w < -1e-5 {
                continue;
            }
            let y = u * a.y + v * b.y + w * c.y;
            if y <= point.y && best.is_none_or(|best| y > best) {
                best = Some(y);
            }
        }
        best
    }
}

/// Keeps only the outer edges that can be fallen off: the highest ground just past the edge is more than the minimum
/// drop below it, or there is none. An open seam between two pieces of floor has ground at the same height past it, so
/// it gets no wall.
#[derive(Debug, Clone, Copy)]
pub struct DropFilter<'a> {
    pub ground: &'a Ground,
    pub min_drop: f32,
    /// The least upward facing (the world normal's Y) of the triangle an edge belongs to: only ground that can be stood
    /// on can be fallen off, so the edges of walls, steep slopes and ceilings get no wall. Either side of a triangle
    /// counts as its top when this is negative.
    pub min_normal_y: f32,
}

impl<'a> DropFilter<'a> {
    pub fn new(ground: &'a Ground, min_drop: f32) -> Self {
        Self { ground, min_drop, min_normal_y: WALKABLE_NORMAL_Y }
    }

    /// Whether a triangle (its world corners in winding order) faces up enough to stand on.
    fn is_walkable(&self, [a, b, c]: [Vector3; 3]) -> bool {
        let normal = (b - a).cross(c - a);
        if normal.length_squared() < 1e-12 {
            return false;
        }
        let y = normal.normalize().y;
        if self.min_normal_y < 0.0 {
            y.abs() >= -self.min_normal_y
        } else {
            y >= self.min_normal_y
        }
    }

    /// Whether the ground just past an edge's middle (in the world) is more than the minimum drop below it, or missing.
    /// An edge whose facing can't be told has nowhere to look, so it keeps its wall.
    fn has_drop(&self, middle: Vector3, outward: Vector2) -> bool {
        if outward.length_squared() < 1e-12 {
            return true;
        }
        let step = outward.normalize() * PROBE_DISTANCE;
        let probe = Vector3::new(middle.x + step.x, middle.y + PROBE_RISE, middle.z + step.y);
        self.ground.highest_below(probe).is_none_or(|ground| ground < middle.y - self.min_drop)
    }
}

/// One wall body: its vertices (bottom, top, bottom, top...) and triangles, in the space of the part.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct WallBody {
    pub vertices: Vec<Vector3>,
    pub triangles: Vec<[i32; 3]>,
}

/// What a generation found.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Walls {
    pub outer_edges: usize,
    /// The outer edges that face the direction.
    pub facing_edges: usize,
    /// Those of them with a drop past them, or all without a drop filter.
    pub kept_edges: usize,
    pub bodies: Vec<WallBody>,
}

impl Walls {
    pub fn triangle_count(&self) -> usize {
        self.bodies.iter().map(|body| body.triangles.len()).sum()
    }
}

/// An edge with the third corner of the first triangle that has it.
struct Edge {
    count: usize,
    a: usize,
    b: usize,
    c: usize,
}

/// The walls along the outer edges of the triangles (corners in threes, in the space of the part) that face the
/// direction in the world. Up is the world's up, and the world matrix places the part. With a drop filter, only the edges
/// with a drop past them are kept.
pub fn build_walls<T: AsRef<[Vector3]>>(
    meshes: &[T],
    world: &Matrix4x4,
    direction: Direction,
    height: f32,
    drop: Option<&DropFilter>,
) -> Walls {
    let (positions, edges) = welded_edges(meshes);
    let mut walls = Walls::default();
    let mut kept = Vec::new();

    // The outer edges are those of a single triangle
    for edge in edges.iter().filter(|edge| edge.count == 1) {
        walls.outer_edges += 1;
        let corners @ [a, b, _] = [edge.a, edge.b, edge.c].map(|i| positions[i]);

        // A vertical edge has no length to stand a wall along
        let world_edge = (b - a).transform_normal(world);
        if world_edge.x * world_edge.x + world_edge.z * world_edge.z < 1e-8 {
            continue;
        }

        let world_corners = corners.map(|p| p.transform(world));
        let outward = outward(world_corners);
        if !faces(outward, direction) {
            continue;
        }
        walls.facing_edges += 1;

        let is_kept = drop.is_none_or(|drop| {
            drop.is_walkable(world_corners) && drop.has_drop(((a + b) * 0.5).transform(world), outward)
        });
        if is_kept {
            kept.push((edge.a, edge.b));
        }
    }
    walls.kept_edges = kept.len();

    // The world's up, in the space of the part, the wall height long
    let up = Vector3::new(0.0, height, 0.0);
    let up = world.invert().map_or(up, |inverse| up.transform_normal(&inverse));

    for chain in chains(&kept) {
        for start in (0..chain.len().saturating_sub(1)).step_by(MAX_SEGMENTS_PER_BODY) {
            let end = (start + MAX_SEGMENTS_PER_BODY).min(chain.len() - 1);
            walls.bodies.push(strip(chain[start..=end].iter().map(|&i| positions[i]), up));
        }
    }
    walls
}

/// The corners of every mesh as shared vertices, and each undirected edge in the order found.
fn welded_edges<T: AsRef<[Vector3]>>(meshes: &[T]) -> (Vec<Vector3>, Vec<Edge>) {
    let mut positions = Vec::new();
    let mut welded = HashMap::new();
    let mut weld = |p: Vector3| {
        let key = [p.x, p.y, p.z].map(|v| (v / WELD_TOLERANCE).round_ties_even() as i64);
        *welded.entry(key).or_insert_with(|| {
            positions.push(p);
            positions.len() - 1
        })
    };
    let triangles: Vec<[usize; 3]> =
        meshes.iter().flat_map(|mesh| mesh.as_ref().as_chunks::<3>().0).map(|corners| corners.map(&mut weld)).collect();

    let mut edges: Vec<Edge> = Vec::new();
    let mut edge_of = HashMap::new();
    for [a, b, c] in triangles {
        if a == b || b == c || a == c {
            continue;
        }
        let normal = (positions[b] - positions[a]).cross(positions[c] - positions[a]);
        if normal.length_squared() < 1e-12 {
            continue;
        }
        for (a, b, c) in [(a, b, c), (b, c, a), (c, a, b)] {
            let index = *edge_of.entry((a.min(b), a.max(b))).or_insert_with(|| {
                edges.push(Edge { count: 0, a, b, c });
                edges.len() - 1
            });
            edges[index].count += 1;
        }
    }
    (positions, edges)
}

/// The world direction an outer edge a-b faces, flat: away from its triangle. A triangle standing straight up above its
/// edge has no inside to face away from, so its own facing is used.
fn outward([a, b, c]: [Vector3; 3]) -> Vector2 {
    let edge = Vector2::new(b.x - a.x, b.z - a.z);
    let to_inside = Vector2::new(c.x - a.x, c.z - a.z);

    // The part of the way to the third corner across the edge
    let across = to_inside - edge * (to_inside.dot(edge) / edge.length_squared());
    if across.length_squared() > 1e-8 {
        return -across;
    }
    let normal = (b - a).cross(c - a);
    Vector2::new(normal.x, normal.z)
}

/// Whether a flat world direction is nearest the given one.
fn faces(outward: Vector2, direction: Direction) -> bool {
    let along_z = outward.y.abs() >= outward.x.abs();
    match direction {
        Direction::All => true,
        Direction::North => along_z && outward.y > 0.0,
        Direction::South => along_z && outward.y < 0.0,
        Direction::East => !along_z && outward.x > 0.0,
        Direction::West => !along_z && outward.x < 0.0,
    }
}

/// Joins the edges into runs of vertices: a run carries on through a vertex with two edges, and stops at one with one
/// edge or more than two. Loops are closed by repeating their first vertex.
fn chains(edges: &[(usize, usize)]) -> Vec<Vec<usize>> {
    // The edges at each vertex, by the order the vertices are found in
    let mut vertices: Vec<(usize, Vec<usize>)> = Vec::new();
    let mut link_of = HashMap::new();
    for (e, &(a, b)) in edges.iter().enumerate() {
        for v in [a, b] {
            let index = *link_of.entry(v).or_insert_with(|| {
                vertices.push((v, Vec::new()));
                vertices.len() - 1
            });
            vertices[index].1.push(e);
        }
    }

    let mut used = vec![false; edges.len()];
    let mut chains = Vec::new();
    let mut walk = |start: usize, first: usize| {
        let mut chain = vec![start];
        let (mut vertex, mut next) = (start, Some(first));
        while let Some(edge) = next.filter(|&edge| !std::mem::replace(&mut used[edge], true)) {
            let (a, b) = edges[edge];
            vertex = if a == vertex { b } else { a };
            chain.push(vertex);
            next = match vertices[link_of[&vertex]].1[..] {
                [a, b] => Some(if a == edge { b } else { a }),
                _ => None,
            };
        }
        // Only the start: the edge was already in another run
        if chain.len() > 1 {
            chains.push(chain);
        }
    };

    // Open runs first, from their ends, then the loops left
    for (vertex, links) in vertices.iter().filter(|(_, links)| links.len() != 2) {
        links.iter().for_each(|&edge| walk(*vertex, edge));
    }
    for (e, &(a, _)) in edges.iter().enumerate() {
        walk(a, e);
    }
    chains
}

/// A strip of wall quads along a run of points: vertex 2i on the point, 2i+1 above it, each quad's triangles ordered as
/// the games' are (\[2,0,1\], \[1,3,2\] for the first).
fn strip(points: impl Iterator<Item = Vector3>, up: Vector3) -> WallBody {
    let vertices: Vec<_> = points.flat_map(|p| [p, p + up]).collect();
    let quads = (vertices.len() / 2).saturating_sub(1) as i32;
    let triangles = (0..quads).flat_map(|i| [[2, 0, 1], [1, 3, 2]].map(|t| t.map(|corner| 2 * i + corner))).collect();
    WallBody { vertices, triangles }
}
