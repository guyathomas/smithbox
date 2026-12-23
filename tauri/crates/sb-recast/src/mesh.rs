use crate::contours::{xz, BORDER_VERTEX};
use crate::{filled, out_of_memory, ContourSet, BORDER_REG, MAX_ARRAY};
use sb_io::{Error, Result, Vector3};

/// No vertex, or no neighbour.
pub const MESH_NULL_IDX: i32 = 0xFFFF;

const VERTEX_BUCKET_COUNT: usize = 0x1000;

/// Set in an index of a polygon that is being triangulated where the vertex before it and the one after it see each
/// other, so that it can be cut off.
const CAN_REMOVE: i32 = i32::MIN;
const INDEX_MASK: i32 = 0x0FFF_FFFF;

/// Convex polygons that share their vertices.
#[derive(Debug, Clone, PartialEq)]
pub struct PolyMesh {
    /// X, Y and Z of each vertex in cells, from `bmin`.
    pub verts: Vec<[i32; 3]>,
    /// For each polygon the indices of its `nvp` vertices, then the polygons on the other side of its `nvp` edges.
    /// `MESH_NULL_IDX` fills up what it doesn't have.
    pub polys: Vec<i32>,
    pub regs: Vec<i32>,
    pub areas: Vec<i32>,
    /// The most vertices a polygon has.
    pub nvp: usize,
    pub bmin: Vector3,
    pub bmax: Vector3,
    pub cs: f32,
    pub ch: f32,
    pub border_size: i32,
    pub max_edge_error: f32,
}

impl PolyMesh {
    pub fn npolys(&self) -> usize {
        self.regs.len()
    }

    /// The vertices of a polygon, in an order in which its normal points up: `(b - a) x (c - a)`.
    pub fn poly(&self, i: usize) -> &[i32] {
        poly_verts(&self.polys[i * self.nvp * 2..][..self.nvp])
    }
}

/// A point seen from above: X and Z.
pub(crate) type Point = [i32; 2];

pub(crate) fn previous(i: usize, n: usize) -> usize {
    if i == 0 {
        n - 1
    } else {
        i - 1
    }
}

pub(crate) fn next(i: usize, n: usize) -> usize {
    if i + 1 >= n {
        0
    } else {
        i + 1
    }
}

/// Twice the area of a triangle, negative if `c` is on the left of the line from `a` to `b`. It wraps, as in C#.
fn area2(a: Point, b: Point, c: Point) -> i32 {
    let from_a = |p: Point| [p[0].wrapping_sub(a[0]), p[1].wrapping_sub(a[1])];
    let ([bx, bz], [cx, cz]) = (from_a(b), from_a(c));
    bx.wrapping_mul(cz).wrapping_sub(cx.wrapping_mul(bz))
}

pub(crate) fn left(a: Point, b: Point, c: Point) -> bool {
    area2(a, b, c) < 0
}

pub(crate) fn left_on(a: Point, b: Point, c: Point) -> bool {
    area2(a, b, c) <= 0
}

fn collinear(a: Point, b: Point, c: Point) -> bool {
    area2(a, b, c) == 0
}

pub(crate) fn v_equal(a: Point, b: Point) -> bool {
    a == b
}

/// Whether two segments cross at a point inside both.
fn intersect_prop(a: Point, b: Point, c: Point, d: Point) -> bool {
    if collinear(a, b, c) || collinear(a, b, d) || collinear(c, d, a) || collinear(c, d, b) {
        return false;
    }
    (left(a, b, c) != left(a, b, d)) && (left(c, d, a) != left(c, d, b))
}

/// Whether `c` is on the segment from `a` to `b`.
fn between(a: Point, b: Point, c: Point) -> bool {
    if !collinear(a, b, c) {
        return false;
    }
    let axis = usize::from(a[0] == b[0]);
    (a[axis] <= c[axis] && c[axis] <= b[axis]) || (a[axis] >= c[axis] && c[axis] >= b[axis])
}

/// Whether two segments touch or cross.
pub(crate) fn intersect(a: Point, b: Point, c: Point, d: Point) -> bool {
    intersect_prop(a, b, c, d) || between(a, b, c) || between(a, b, d) || between(c, d, a) || between(c, d, b)
}

/// The polygon that is being cut into triangles.
struct Ears<'a> {
    verts: &'a [[i32; 4]],
    indices: &'a mut Vec<i32>,
}

impl Ears<'_> {
    fn len(&self) -> usize {
        self.indices.len()
    }

    fn next(&self, i: usize) -> usize {
        next(i, self.len())
    }

    fn previous(&self, i: usize) -> usize {
        previous(i, self.len())
    }

    fn vertex(&self, i: usize) -> i32 {
        self.indices[i] & INDEX_MASK
    }

    fn point(&self, i: usize) -> Point {
        xz(self.verts[self.vertex(i) as usize])
    }

    /// Whether the segment between two corners crosses no edge. `loose` allows it to touch them.
    fn diagonalie(&self, i: usize, j: usize, loose: bool) -> bool {
        let (d0, d1) = (self.point(i), self.point(j));
        !(0..self.len()).any(|k| {
            let k1 = self.next(k);
            if k == i || k1 == i || k == j || k1 == j {
                return false;
            }
            let (p0, p1) = (self.point(k), self.point(k1));
            if v_equal(d0, p0) || v_equal(d1, p0) || v_equal(d0, p1) || v_equal(d1, p1) {
                return false;
            }
            if loose {
                intersect_prop(d0, d1, p0, p1)
            } else {
                intersect(d0, d1, p0, p1)
            }
        })
    }

    /// Whether corner `j` is inside the angle at corner `i`. `loose` allows it on the angle's sides.
    fn in_cone(&self, i: usize, j: usize, loose: bool) -> bool {
        let (at, to) = (self.point(i), self.point(j));
        let (after, before) = (self.point(self.next(i)), self.point(self.previous(i)));
        if left_on(before, at, after) {
            let left = if loose { left_on } else { left };
            left(at, to, before) && left(to, at, after)
        } else {
            !(left_on(at, to, after) && left_on(to, at, before))
        }
    }

    fn diagonal(&self, i: usize, j: usize) -> bool {
        self.in_cone(i, j, false) && self.diagonalie(i, j, false)
    }

    fn diagonal_loose(&self, i: usize, j: usize) -> bool {
        self.in_cone(i, j, true) && self.diagonalie(i, j, true)
    }

    /// Marks a corner by whether its neighbours see each other.
    fn update(&mut self, i: usize) {
        if self.diagonal(self.previous(i), self.next(i)) {
            self.indices[i] |= CAN_REMOVE;
        } else {
            self.indices[i] &= INDEX_MASK;
        }
    }

    fn length_squared(&self, i: usize, j: usize) -> i32 {
        let (a, b) = (self.point(i), self.point(j));
        let (dx, dz) = (b[0].wrapping_sub(a[0]), b[1].wrapping_sub(a[1]));
        dx.wrapping_mul(dx).wrapping_add(dz.wrapping_mul(dz))
    }
}

/// The first corner with the smallest value. As in C#, a negative one (from wrapping) is replaced by whatever follows.
fn shortest(lengths: impl Iterator<Item = (usize, i32)>) -> Option<usize> {
    let mut best: Option<(usize, i32)> = None;
    for (i, length) in lengths {
        if best.is_none_or(|(_, shortest)| shortest < 0 || length < shortest) {
            best = Some((i, length));
        }
    }
    best.map(|(i, _)| i)
}

/// Cuts a polygon into triangles of indices into `verts`, always at the shortest diagonal. Where that isn't possible,
/// the triangles up to there and false.
fn triangulate(verts: &[[i32; 4]]) -> Result<(Vec<[i32; 3]>, bool)> {
    if verts.len() < 3 {
        return Err(Error::invalid_data(format!("A polygon has {} corners.", verts.len())));
    }
    let mut indices: Vec<i32> = (0..verts.len() as i32).collect();
    let mut ears = Ears { verts, indices: &mut indices };
    let mut tris = Vec::with_capacity(verts.len() - 2);

    for i in 0..ears.len() {
        let i1 = ears.next(i);
        if ears.diagonal(i, ears.next(i1)) {
            ears.indices[i1] |= CAN_REMOVE;
        }
    }
    while ears.len() > 3 {
        let removable = (0..ears.len()).filter(|&i| ears.indices[ears.next(i)] & CAN_REMOVE != 0);
        let best = shortest(removable.map(|i| (i, ears.length_squared(i, ears.next(ears.next(i)))))).or_else(|| {
            // Overlapping outlines can leave no diagonal: allow those that touch other edges
            let loose = (0..ears.len()).filter(|&i| ears.diagonal_loose(i, ears.next(ears.next(i))));
            // As in C#, the length is that to the corner after the diagonal's
            shortest(loose.map(|i| (i, ears.length_squared(i, ears.next(ears.next(ears.next(i)))))))
        });
        let Some(i) = best else { return Ok((tris, false)) };

        let i1 = ears.next(i);
        tris.push([ears.vertex(i), ears.vertex(i1), ears.vertex(ears.next(i1))]);
        ears.indices.remove(i1);
        let i1 = if i1 >= ears.len() { 0 } else { i1 };
        ears.update(ears.previous(i1));
        ears.update(i1);
    }
    tris.push([ears.vertex(0), ears.vertex(1), ears.vertex(2)]);
    Ok((tris, true))
}

/// The vertices that a polygon has of those it has room for.
fn poly_verts(poly: &[i32]) -> &[i32] {
    &poly[..poly.iter().position(|&vert| vert == MESH_NULL_IDX).unwrap_or(poly.len())]
}

/// Polygons with room for `nvp` vertices each, with a region and an area.
struct Polys {
    nvp: usize,
    verts: Vec<i32>,
    regs: Vec<i32>,
    areas: Vec<i32>,
}

impl Polys {
    fn new(nvp: usize) -> Self {
        Self { nvp, verts: Vec::new(), regs: Vec::new(), areas: Vec::new() }
    }

    fn len(&self) -> usize {
        self.regs.len()
    }

    fn poly(&self, i: usize) -> &[i32] {
        poly_verts(&self.verts[i * self.nvp..][..self.nvp])
    }

    fn push(&mut self, verts: &[i32], reg: i32, area: i32) -> Result<()> {
        self.verts.try_reserve(self.nvp).map_err(|_| out_of_memory())?;
        self.verts.extend_from_slice(verts);
        self.verts.resize((self.len() + 1) * self.nvp, MESH_NULL_IDX);
        self.regs.push(reg);
        self.areas.push(area);
        Ok(())
    }

    fn swap_remove(&mut self, i: usize) {
        let last = (self.len() - 1) * self.nvp;
        self.verts.copy_within(last.., i * self.nvp);
        self.verts.truncate(last);
        self.regs.swap_remove(i);
        self.areas.swap_remove(i);
    }

    /// Merges two polygons at a time while the result is convex and has room, those with the longest common edge first.
    /// A polygon from several regions has region 0.
    fn merge(&mut self, verts: &[[i32; 3]]) {
        if self.nvp <= 3 {
            return;
        }
        loop {
            let mut best_value = 0;
            let mut best = None;
            for a in 0..self.len().saturating_sub(1) {
                for b in a + 1..self.len() {
                    let Some((value, edge_a, edge_b)) = merge_value(self.poly(a), self.poly(b), verts, self.nvp) else {
                        continue;
                    };
                    if value > best_value {
                        best_value = value;
                        best = Some((a, b, edge_a, edge_b));
                    }
                }
            }
            let Some((a, b, edge_a, edge_b)) = best else { break };

            let without_edge = |poly: &[i32], edge: usize| -> Vec<i32> {
                (1..poly.len()).map(|i| poly[(edge + i) % poly.len()]).collect()
            };
            let mut merged = without_edge(self.poly(a), edge_a);
            merged.extend(without_edge(self.poly(b), edge_b));
            merged.resize(self.nvp, MESH_NULL_IDX);
            self.verts[a * self.nvp..][..self.nvp].copy_from_slice(&merged);
            if self.regs[a] != self.regs[b] {
                self.regs[a] = 0;
            }
            self.swap_remove(b);
        }
    }
}

/// The squared length of the edge two polygons have in common and its index in both, if they can be merged there.
fn merge_value(a: &[i32], b: &[i32], verts: &[[i32; 3]], nvp: usize) -> Option<(i32, usize, usize)> {
    let (na, nb) = (a.len(), b.len());
    if na + nb - 2 > nvp {
        return None;
    }
    let edge = |poly: &[i32], i: usize| {
        let (from, to) = (poly[i], poly[(i + 1) % poly.len()]);
        (from.min(to), from.max(to))
    };
    let mut common = None;
    for i in 0..na {
        if let Some(j) = (0..nb).find(|&j| edge(a, i) == edge(b, j)) {
            common = Some((i, j));
        }
    }
    let (i, j) = common?;

    let point = |vert: i32| {
        let vert = verts[vert as usize];
        [vert[0], vert[2]]
    };
    // Convex at both ends of the edge
    if !left(point(a[(i + na - 1) % na]), point(a[i]), point(b[(j + 2) % nb]))
        || !left(point(b[(j + nb - 1) % nb]), point(b[j]), point(a[(i + 2) % na]))
    {
        return None;
    }
    let (from, to) = (point(a[i]), point(a[(i + 1) % na]));
    let (dx, dz) = (from[0].wrapping_sub(to[0]), from[1].wrapping_sub(to[1]));
    Some((dx.wrapping_mul(dx).wrapping_add(dz.wrapping_mul(dz)), i, j))
}

/// The vertices of the mesh while it is built. Those of one column at most two cells apart are the same.
struct Vertices {
    verts: Vec<[i32; 3]>,
    first: Vec<Option<usize>>,
    next: Vec<Option<usize>>,
}

impl Vertices {
    fn add(&mut self, [x, y, z]: [i32; 3]) -> i32 {
        let hash = (-1918454973i32).wrapping_mul(x).wrapping_add(3407524639u32.cast_signed().wrapping_mul(z));
        let bucket = hash as usize & (VERTEX_BUCKET_COUNT - 1);
        let mut at = self.first[bucket];
        while let Some(i) = at {
            let vert = self.verts[i];
            if vert[0] == x && vert[1].wrapping_sub(y).unsigned_abs() <= 2 && vert[2] == z {
                return i as i32;
            }
            at = self.next[i];
        }
        let i = self.verts.len();
        self.verts.push([x, y, z]);
        self.next.push(self.first[bucket]);
        self.first[bucket] = Some(i);
        i as i32
    }
}

/// Fills contours with convex polygons of at most `nvp` corners, from 3 on. C# also takes 1 and 2, and makes polygons
/// without an area.
pub fn build_poly_mesh(set: &ContourSet, nvp: i32) -> Result<PolyMesh> {
    if nvp < 3 {
        return Err(Error::invalid_operation(format!("Polygons can't have at most {nvp} corners.")));
    }
    let nvp = nvp as usize;
    let contours = || set.conts.iter().filter(|contour| contour.verts.len() >= 3);
    let max_vertices: usize = contours().map(|contour| contour.verts.len()).sum();
    let max_tris: usize = contours().map(|contour| contour.verts.len() - 2).sum();
    if max_vertices >= 0xFFFE {
        return Err(Error::invalid_data(format!("The mesh has too many vertices: {max_vertices}.")));
    }
    // The two arrays of C# that grow with `nvp`
    let longest = contours().map(|contour| contour.verts.len()).max().unwrap_or(0);
    if nvp > MAX_ARRAY / (max_tris * 2).max(longest + 1) {
        return Err(Error::invalid_operation(format!("There is no room for polygons of {nvp} corners.")));
    }

    let mut vertices = Vertices { verts: Vec::new(), first: vec![None; VERTEX_BUCKET_COUNT], next: Vec::new() };
    let mut only_border = vec![false; max_vertices];
    let mut mesh = Polys::new(nvp);
    for contour in contours() {
        // Where it can't be cut to the end, what was cut is kept
        let (tris, _) = triangulate(&contour.verts)?;
        let mut indices = Vec::with_capacity(contour.verts.len());
        for &[x, y, z, reg] in &contour.verts {
            let index = vertices.add([x, y, z]);
            if reg & BORDER_VERTEX != 0 {
                only_border[index as usize] = true;
            }
            indices.push(index);
        }
        let mut polys = Polys::new(nvp);
        for tri in tris.iter().filter(|&&tri| has_three_corners(tri)) {
            polys.push(&tri.map(|i| indices[i as usize]), contour.reg, contour.area)?;
        }
        polys.merge(&vertices.verts);
        for i in 0..polys.len() {
            mesh.push(polys.poly(i), contour.reg, contour.area)?;
        }
    }

    let mut verts = vertices.verts;
    let mut i = 0;
    while i < verts.len() {
        if only_border[i] && can_remove_vertex(&mesh, i as i32) {
            remove_vertex(&mut mesh, &mut verts, i as i32, max_tris)?;
            only_border.remove(i);
        } else {
            i += 1;
        }
    }

    let polys = with_neighbours(&mesh, verts.len())?;
    let mut mesh = PolyMesh {
        verts,
        polys,
        regs: mesh.regs,
        areas: mesh.areas,
        nvp,
        bmin: set.bmin,
        bmax: set.bmax,
        cs: set.cs,
        ch: set.ch,
        border_size: set.border_size,
        max_edge_error: set.max_error,
    };
    if set.border_size > 0 {
        mark_portal_edges(&mut mesh, set.width, set.height);
    }
    if mesh.npolys() > 0xFFFF {
        return Err(Error::invalid_data(format!("The mesh has too many polygons: {}.", mesh.npolys())));
    }
    Ok(mesh)
}

fn has_three_corners([a, b, c]: [i32; 3]) -> bool {
    a != b && a != c && b != c
}

/// The polygons of the mesh with the neighbour at each of their edges.
fn with_neighbours(mesh: &Polys, nverts: usize) -> Result<Vec<i32>> {
    struct Edge {
        vert: [i32; 2],
        poly: [usize; 2],
        poly_edge: [usize; 2],
    }
    let nvp = mesh.nvp;
    let mut polys = filled(MESH_NULL_IDX, mesh.len() * nvp * 2)?;
    let edges_of = |i: usize| {
        let poly = mesh.poly(i);
        poly.iter().enumerate().map(move |(edge, &from)| (edge, from, poly[(edge + 1) % poly.len()]))
    };

    // Lists of the edges that start at a vertex. MESH_NULL_IDX ends one, also where it is the index of an edge, so as
    // in C# a mesh with more edges than that can lack neighbours
    let mut first = vec![MESH_NULL_IDX; nverts];
    let mut next = Vec::new();
    let mut edges: Vec<Edge> = Vec::new();
    for i in 0..mesh.len() {
        polys[i * nvp * 2..][..nvp].copy_from_slice(&mesh.verts[i * nvp..][..nvp]);
        for (edge, from, to) in edges_of(i) {
            if from < to {
                next.push(first[from as usize]);
                first[from as usize] = edges.len() as i32;
                edges.push(Edge { vert: [from, to], poly: [i, i], poly_edge: [edge, 0] });
            }
        }
    }
    for i in 0..mesh.len() {
        for (edge, from, to) in edges_of(i) {
            if from <= to {
                continue;
            }
            let mut at = first[to as usize];
            while at != MESH_NULL_IDX {
                let other = &mut edges[at as usize];
                if other.vert[1] == from && other.poly[0] == other.poly[1] {
                    other.poly[1] = i;
                    other.poly_edge[1] = edge;
                    break;
                }
                at = next[at as usize];
            }
        }
    }
    for Edge { poly: [a, b], poly_edge, .. } in edges {
        if a != b {
            polys[a * nvp * 2 + nvp + poly_edge[0]] = b as i32;
            polys[b * nvp * 2 + nvp + poly_edge[1]] = a as i32;
        }
    }
    Ok(polys)
}

/// Marks the edges on the sides of the heightfield, where another tile would go on.
fn mark_portal_edges(mesh: &mut PolyMesh, width: i32, height: i32) {
    let nvp = mesh.nvp;
    for i in 0..mesh.npolys() {
        let count = mesh.poly(i).len();
        for edge in 0..count {
            let at = i * nvp * 2;
            if mesh.polys[at + nvp + edge] != MESH_NULL_IDX {
                continue;
            }
            let a = mesh.verts[mesh.polys[at + edge] as usize];
            let b = mesh.verts[mesh.polys[at + (edge + 1) % count] as usize];
            let side = if a[0] == 0 && b[0] == 0 {
                0
            } else if a[2] == height && b[2] == height {
                1
            } else if a[0] == width && b[0] == width {
                2
            } else if a[2] == 0 && b[2] == 0 {
                3
            } else {
                continue;
            };
            mesh.polys[at + nvp + edge] = BORDER_REG | side;
        }
    }
}

/// Whether a hole without the vertex could be filled.
fn can_remove_vertex(mesh: &Polys, vertex: i32) -> bool {
    // The edges that would be left
    let mut remaining = 0;
    for i in 0..mesh.len() {
        let poly = mesh.poly(i);
        let removed = poly.iter().filter(|&&vert| vert == vertex).count();
        if removed > 0 {
            remaining += poly.len() as i32 - (removed as i32 + 1);
        }
    }
    if remaining <= 2 {
        return false;
    }

    // The other ends of the edges at the vertex, and how many polygons use each. More than two with one use mean that
    // the polygons around the vertex aren't connected
    let mut ends: Vec<(i32, i32)> = Vec::new();
    for i in 0..mesh.len() {
        let poly = mesh.poly(i);
        for (k, &a) in poly.iter().enumerate() {
            let b = poly[previous(k, poly.len())];
            if a != vertex && b != vertex {
                continue;
            }
            let end = if b == vertex { a } else { b };
            match ends.iter_mut().find(|(other, _)| *other == end) {
                Some((_, uses)) => *uses += 1,
                None => ends.push((end, 1)),
            }
        }
    }
    ends.iter().filter(|(_, uses)| *uses < 2).count() <= 2
}

/// Takes a vertex out of the mesh and fills the hole.
fn remove_vertex(mesh: &mut Polys, verts: &mut Vec<[i32; 3]>, vertex: i32, max_tris: usize) -> Result<()> {
    // The edges around the hole, with the region and area of the polygon that was there
    let mut edges: Vec<([i32; 2], i32, i32)> = Vec::new();
    let mut removed = 0;
    let mut i = 0;
    while i < mesh.len() {
        let poly = mesh.poly(i);
        let uses = poly.iter().filter(|&&vert| vert == vertex).count();
        if uses == 0 {
            i += 1;
            continue;
        }
        removed += uses;
        for (k, &b) in poly.iter().enumerate() {
            let a = poly[previous(k, poly.len())];
            if a != vertex && b != vertex {
                edges.push(([a, b], mesh.regs[i], mesh.areas[i]));
            }
        }
        mesh.swap_remove(i);
    }
    // C# has room for this many
    let max_corners = removed * mesh.nvp;

    verts.remove(vertex as usize);
    let used = mesh.verts.iter_mut().filter(|vert| **vert != MESH_NULL_IDX);
    for vert in used.chain(edges.iter_mut().flat_map(|edge| &mut edge.0)).filter(|vert| **vert > vertex) {
        *vert -= 1;
    }
    let Some(&([start, _], reg, area)) = edges.first() else { return Ok(()) };

    // String the edges together
    let mut hole = std::collections::VecDeque::from([(start, reg, area)]);
    loop {
        let mut added = false;
        let mut i = 0;
        while i < edges.len() {
            let ([a, b], reg, area) = edges[i];
            if hole[0].0 == b {
                hole.push_front((a, reg, area));
            } else if hole[hole.len() - 1].0 == a {
                hole.push_back((b, reg, area));
            } else {
                i += 1;
                continue;
            }
            if hole.len() > max_corners {
                return Err(Error::invalid_data("The hole around a removed vertex has too many corners."));
            }
            edges.swap_remove(i);
            added = true;
        }
        if !added || edges.is_empty() {
            break;
        }
    }

    let corners: Vec<[i32; 4]> = hole
        .iter()
        .map(|&(vert, ..)| {
            let [x, y, z] = verts[vert as usize];
            [x, y, z, 0]
        })
        .collect();
    let (tris, _) = triangulate(&corners)?;
    let mut polys = Polys::new(mesh.nvp);
    for tri in tris.into_iter().filter(|&tri| has_three_corners(tri)) {
        let [a, b, c] = tri.map(|i| hole[i as usize]);
        let reg = if a.1 == b.1 && b.1 == c.1 { a.1 } else { 0 };
        polys.push(&[a.0, b.0, c.0], reg, a.2)?;
    }
    polys.merge(verts);
    for i in 0..polys.len() {
        if mesh.len() >= max_tris {
            break;
        }
        mesh.push(polys.poly(i), polys.regs[i], polys.areas[i])?;
    }
    Ok(())
}
