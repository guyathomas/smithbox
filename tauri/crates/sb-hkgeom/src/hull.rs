//! Convex hulls, of two kinds: the triangles `CollisionGeometry.ConvexHull` makes to show a shape ([`convex_hull`]),
//! and the polygons `ConvexHullBuilder` makes to store one ([`Hull`]).

use std::collections::{HashMap, HashSet};
use std::f32::consts::FRAC_PI_2;

use sb_io::{Error, Matrix4x4, Quaternion, Result, Vector3, Vector4};

/// The faces of the convex hull of a point set (indices into it, wound outward). Incremental: a starting
/// tetrahedron, then each point outside the hull replaces the faces it sees, joined to the edges around them.
/// Fewer than 4 points, or points all in a plane, give no faces.
///
/// Round-off gives a flattened shape of many points far more faces than a hull has, as in C#: up to 989 for 100 points.
/// From about 800 points on that can take seconds.
pub fn convex_hull(points: &[Vector3]) -> Vec<[usize; 3]> {
    start(points).map_or_else(Vec::new, |start| start.grow())
}

struct Triangles<'a> {
    points: &'a [Vector3],
    /// How far outside a face a point has to be.
    tolerance: f32,
    /// The points of the starting tetrahedron.
    corners: [usize; 4],
    faces: Vec<[usize; 3]>,
}

/// The first point furthest away, by a measure that must be above zero.
fn furthest(points: &[Vector3], measure: impl Fn(Vector3) -> f32) -> Option<(usize, f32)> {
    let mut best = None;
    let mut best_distance = 0.0;
    for (i, &point) in points.iter().enumerate() {
        let distance = measure(point);
        if distance > best_distance {
            best_distance = distance;
            best = Some((i, distance));
        }
    }
    best
}

fn start(points: &[Vector3]) -> Option<Triangles<'_>> {
    if points.len() < 4 {
        return None;
    }

    let first = points[0];
    let low = points.iter().fold(first, |low, &p| low.min(p));
    let high = points.iter().fold(first, |high, &p| high.max(p));
    let size = (high - low).length() * 1e-5;
    let tolerance = if size.is_nan() { size } else { size.max(1e-6) };

    // Two far points, the point furthest from their line, and the one furthest from that plane
    let (i1, distance) = furthest(points, |p| p.distance_squared(first))?;
    if distance < tolerance * tolerance {
        return None;
    }
    let line = (points[i1] - first).normalize();
    let (i2, distance) = furthest(points, |p| {
        let v = p - first;
        (v - line * v.dot(line)).length_squared()
    })?;
    if distance < tolerance * tolerance {
        return None;
    }
    let normal = (points[i1] - first).cross(points[i2] - first).normalize();
    let (i3, distance) = furthest(points, |p| (p - first).dot(normal).abs())?;
    if distance < tolerance {
        return None;
    }

    let centroid = (first + points[i1] + points[i2] + points[i3]) / 4.0;
    let outward = |a: usize, b: usize, c: usize| {
        let normal = (points[b] - points[a]).cross(points[c] - points[a]);
        if normal.dot(points[a] - centroid) >= 0.0 {
            [a, b, c]
        } else {
            [a, c, b]
        }
    };
    let faces = vec![outward(0, i1, i2), outward(0, i1, i3), outward(0, i2, i3), outward(i1, i2, i3)];
    Some(Triangles { points, tolerance, corners: [0, i1, i2, i3], faces })
}

impl Triangles<'_> {
    fn sees(&self, [a, b, c]: [usize; 3], point: Vector3) -> bool {
        let a = self.points[a];
        let normal = (self.points[b] - a).cross(self.points[c] - a);
        let length = normal.length();
        length > 1e-12 && (normal / length).dot(point - a) > self.tolerance
    }

    fn grow(mut self) -> Vec<[usize; 3]> {
        let mut faces = std::mem::take(&mut self.faces);
        for (i, &point) in self.points.iter().enumerate() {
            if !self.corners.contains(&i) {
                extend_to(&mut faces, i, |face| self.sees(face, point));
            }
        }
        faces
    }
}

fn edges(corners: &[usize]) -> impl Iterator<Item = (usize, usize)> + '_ {
    corners.iter().copied().zip(corners.iter().copied().cycle().skip(1))
}

/// Puts faces to a point in place of those that see it, if any.
fn extend_to(faces: &mut Vec<[usize; 3]>, point: usize, sees: impl Fn([usize; 3]) -> bool) {
    let (visible, kept): (Vec<_>, Vec<_>) = faces.iter().copied().partition(|&face| sees(face));
    if visible.is_empty() {
        return;
    }

    // The horizon: edges of visible faces whose twin (reversed) edge isn't on a visible face
    let mut seen = HashSet::new();
    let edges: Vec<_> = visible.iter().flat_map(|face| edges(face)).filter(|&edge| seen.insert(edge)).collect();

    // Kept faces and the new ones keep their winding: an edge (a, b) of a removed face becomes (a, b, point)
    *faces = kept;
    faces.extend(edges.iter().filter(|&&(a, b)| !seen.contains(&(b, a))).map(|&(a, b)| [a, b, point]));
}

/// A convex hull as the polygons a convex shape stores: C#'s `ConvexHullBuilder.Hull`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Hull {
    /// The corners of the faces.
    pub vertices: Vec<Vector3>,
    pub faces: Vec<Face>,
}

/// A face of a [`Hull`]. Its plane is `normal · x + d = 0`, with the hull on the negative side.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Face {
    pub normal: Vector3,
    pub d: f32,
    /// Indices of vertices, counter-clockwise seen from outside.
    pub corners: Vec<usize>,
}

/// The volume, centre of mass and inertia of a solid of uniform density.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Solid {
    /// Zero when there is (nearly) none.
    pub volume: f32,
    pub centre: Vector3,
    /// The inertia tensor about the centre.
    pub inertia: [[f64; 3]; 3],
}

/// A box placed anywhere.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OrientedBox {
    pub centre: Vector3,
    /// Unit vectors at right angles, right-handed.
    pub axes: [Vector3; 3],
    /// Half the size along each axis.
    pub half: [f32; 3],
}

/// Hulls are made of this many points at most.
const MAX_INPUT: usize = 96;

/// Neighbouring triangles whose normals are this close (about 0.25 degrees) are one face.
const MERGE_COS: f64 = 0.99999;

/// `Enumerable.Min`: the first of the smallest values, or NaN when there is one.
fn least(values: impl Iterator<Item = f32>) -> Option<f32> {
    values.reduce(|least, value| if value < least || value.is_nan() { value } else { least })
}

/// `Enumerable.Max`: the first of the largest values. NaN only when there is nothing else.
fn greatest(values: impl Iterator<Item = f32>) -> Option<f32> {
    values.reduce(|greatest, value| if value > greatest || greatest.is_nan() { value } else { greatest })
}

impl Hull {
    /// The hull of points, without the ones that aren't finite. `None` when they don't span a volume: fewer than four,
    /// or flat.
    ///
    /// An incremental hull in double precision gives a closed mesh of triangles, and neighbours nearly in one plane are
    /// merged into a face. Points closer than 1/10,000 of the size count as one, and above 96 points only the 96 most
    /// spread ones are used. A hull that comes out open, from round-off, is made again from fewer points.
    pub fn build(points: &[Vector3]) -> Result<Option<Self>> {
        let is_finite = |p: &Vector3| p.x.is_finite() && p.y.is_finite() && p.z.is_finite();
        let points: Vec<_> = points.iter().copied().filter(is_finite).collect();
        let mut hull = build_once(&points)?;
        let mut count = points.len().min(MAX_INPUT) / 2;
        while count >= 16 && hull.as_ref().is_some_and(|hull| !hull.is_closed()) {
            hull = build_once(&spread(&points, count)?)?.or(hull);
            count /= 2;
        }
        Ok(hull)
    }

    /// The hull a polytope stores. Faces are given by their first index and number of indices, and those without a
    /// plane get a zero one.
    pub fn from_polytope(
        vertices: Vec<Vector3>,
        planes: &[Vector4],
        faces: impl IntoIterator<Item = (u16, u8)>,
        indices: &[u8],
    ) -> Result<Self> {
        let planes = planes.iter().copied().chain(std::iter::repeat(Vector4::ZERO));
        let faces = faces.into_iter().zip(planes).map(|((first, count), plane)| {
            let (first, count) = (usize::from(first), usize::from(count));
            let corners: Vec<_> = indices.iter().skip(first).take(count).map(|&i| i.into()).collect();
            if corners.len() < count {
                return Err(Error::invalid_data(format!(
                    "A face has indices {first} to {} of {}.",
                    first + count,
                    indices.len()
                )));
            }
            Ok(Face { normal: plane.xyz(), d: plane.w, corners })
        });
        Ok(Self { vertices, faces: faces.collect::<Result<_>>()? })
    }

    /// Whether every edge has its twin, the other way round, on a neighbouring face.
    pub fn is_closed(&self) -> bool {
        let mut seen = HashSet::new();
        self.faces.iter().flat_map(|face| edges(&face.corners)).all(|edge| seen.insert(edge))
            && seen.iter().all(|&(a, b)| seen.contains(&(b, a)))
    }

    /// Volume, centre and inertia for a mass: those of the tetrahedra between a point inside and the triangles of each
    /// face. An error when a face has an index past the vertices.
    pub fn solid(&self, mass: f32) -> Result<Solid> {
        let origin = self.vertices.iter().fold(Vector3::ZERO, |sum, &v| sum + v) / self.vertices.len() as f32;
        let corner = |i: usize| match self.vertices.get(i) {
            Some(&vertex) => Ok(vertex - origin),
            None => Err(Error::invalid_data(format!("A face has vertex {i} of {}.", self.vertices.len()))),
        };
        let mut volume = 0.0;
        let mut first = Vector3::ZERO;
        let mut second = [[0.0; 3]; 3];
        for face in &self.faces {
            for pair in face.corners.windows(2).skip(1) {
                let (a, b, c) = (corner(face.corners[0])?, corner(pair[0])?, corner(pair[1])?);
                let det = f64::from(a.dot(b.cross(c)));
                volume += det / 6.0;
                let sum = a + b + c;
                first += (det / 24.0) as f32 * sum;
                // The integral of x xᵀ over the tetrahedron
                let vectors = [a, b, c, sum].map(|v| [v.x, v.y, v.z].map(f64::from));
                for (i, row) in second.iter_mut().enumerate() {
                    for (j, value) in row.iter_mut().enumerate() {
                        let [a, b, c, sum] = vectors.map(|v| v[i] * v[j]);
                        *value += det / 120.0 * (a + b + c + sum);
                    }
                }
            }
        }

        if volume <= 1e-12 {
            return Ok(Solid { volume: 0.0, centre: origin, inertia: [[0.0; 3]; 3] });
        }
        let centre = first / volume as f32;
        let m = [centre.x, centre.y, centre.z].map(f64::from);
        let density = f64::from(mass) / volume;
        // The second moment about the centre C, then tr(C) Id - C
        let about_centre: [[f64; 3]; 3] =
            std::array::from_fn(|i| std::array::from_fn(|j| second[i][j] - volume * m[i] * m[j]));
        let trace = about_centre[0][0] + about_centre[1][1] + about_centre[2][2];
        let inertia = std::array::from_fn(|i| {
            std::array::from_fn(|j| density * ((if i == j { trace } else { 0.0 }) - about_centre[i][j]))
        });
        Ok(Solid { volume: volume as f32, centre: centre + origin, inertia })
    }

    /// The box the hull is, if it is one: six faces of four corners, in opposite pairs at right angles.
    pub fn as_box(&self) -> Option<OrientedBox> {
        if self.vertices.len() != 8 || self.faces.len() != 6 || self.faces.iter().any(|f| f.corners.len() != 4) {
            return None;
        }
        let normals: Vec<_> = self.faces.iter().map(|face| face.normal.normalize()).collect();
        let is_opposite = |a: &Vector3, b: Vector3| a.dot(b) < -0.9999;
        let mut axes = Vec::new();
        for &normal in &normals {
            if axes.iter().any(|axis| is_opposite(axis, normal)) {
                continue;
            }
            if !normals.iter().any(|other| is_opposite(other, normal)) {
                return None;
            }
            axes.push(normal);
        }
        let mut axes = <[Vector3; 3]>::try_from(axes).ok()?;
        if [(0, 1), (0, 2), (1, 2)].iter().any(|&(i, j)| axes[i].dot(axes[j]).abs() > 1e-3) {
            return None;
        }
        if axes[0].cross(axes[1]).dot(axes[2]) < 0.0 {
            axes[2] = -axes[2];
        }

        let centre = self.vertices.iter().fold(Vector3::ZERO, |sum, &v| sum + v) / 8.0;
        let half = axes.map(|axis| greatest(self.vertices.iter().map(|&v| (v - centre).dot(axis).abs())));
        let half = half.map(|half| half.unwrap_or_default());
        half.iter().all(|&half| half > 1e-5).then_some(OrientedBox { centre, axes, half })
    }

    /// A box around the hull, along its principal axes of inertia and at least 2 mm thick. `None` when the hull has no
    /// volume. It isn't the smallest box there is.
    pub fn fit_box(&self) -> Result<Option<OrientedBox>> {
        if self.vertices.len() < 4 {
            return Ok(None);
        }
        let solid = self.solid(1.0)?;
        if solid.volume.is_nan() || solid.volume <= 0.0 {
            return Ok(None);
        }
        let (_, rotation) = principal_axes(&solid.inertia)?;
        let (x, y) = (Vector3::UNIT_X.rotate(rotation), Vector3::UNIT_Y.rotate(rotation));
        let axes = [x, y, x.cross(y)];
        let ends = axes.map(|axis| {
            let along = || self.vertices.iter().map(|v| v.dot(axis));
            (least(along()).unwrap_or_default(), greatest(along()).unwrap_or_default())
        });
        let [x, y, z] = [0, 1, 2].map(|k| axes[k] * (ends[k].0 + ends[k].1) / 2.0);
        let half = ends.map(|(min, max)| ((max - min) / 2.0).max(0.001));
        Ok(Some(OrientedBox { centre: x + y + z, axes, half }))
    }

    /// Half the smallest angle between a face and its neighbours, as a byte where 45 degrees is 127, the most there is.
    ///
    /// The arc cosine comes from the C runtime, so an angle that is a whole number of steps (between the sides of a
    /// regular prism of six, for one) may give either byte, in C# as well.
    pub fn min_half_angle(&self, face: &Face) -> u8 {
        let mut min = FRAC_PI_2;
        for (a, b) in edges(&face.corners) {
            for other in &self.faces {
                let twin = other.corners.iter().position(|&corner| corner == b);
                let is_twin = |at: usize| other.corners[(at + 1) % other.corners.len()] == a;
                if other.normal == face.normal || !twin.is_some_and(is_twin) {
                    continue;
                }
                let half = face.normal.dot(other.normal).clamp(-1.0, 1.0).acos() / 2.0;
                if half < min || half.is_nan() {
                    min = half;
                }
            }
        }
        ((min / FRAC_PI_2 * 255.0).floor() as i32).clamp(0, 127) as u8
    }

    /// The faces as triangles, each a fan from the face's first corner.
    pub fn triangles(&self) -> impl Iterator<Item = [Vector3; 3]> + '_ {
        self.faces.iter().flat_map(|face| {
            let ends = face.corners.windows(2).skip(1);
            ends.map(|pair| [face.corners[0], pair[0], pair[1]].map(|corner| self.vertices[corner]))
        })
    }
}

impl OrientedBox {
    /// The corners: those with bit 0, 1 or 2 set in their index are on the negative side of the first, second or third
    /// axis.
    pub fn corners(&self) -> [Vector3; 8] {
        let along =
            |i: usize, axis: usize| self.axes[axis] * self.half[axis] * if i >> axis & 1 == 0 { 1.0 } else { -1.0 };
        std::array::from_fn(|i| self.centre + along(i, 0) + along(i, 1) + along(i, 2))
    }

    /// The box with its faces in the games' order: towards the first axis, away from it, and so on.
    pub fn to_hull(&self) -> Hull {
        const FACES: [[usize; 4]; 6] =
            [[2, 6, 4, 0], [1, 5, 7, 3], [1, 0, 4, 5], [7, 6, 2, 3], [3, 2, 0, 1], [7, 5, 4, 6]];
        let [a, b, c] = self.axes;
        let faces = [a, -a, b, -b, c, -c].into_iter().zip(FACES).enumerate().map(|(i, (normal, corners))| Face {
            normal,
            d: -(normal.dot(self.centre) + self.half[i / 2]),
            corners: corners.to_vec(),
        });
        Hull { vertices: self.corners().to_vec(), faces: faces.collect() }
    }
}

/// A vector in double precision.
#[derive(Clone, Copy)]
struct Double3([f64; 3]);

impl Double3 {
    const ZERO: Self = Self([0.0; 3]);

    fn add(self, other: Self) -> Self {
        Self(std::array::from_fn(|i| self.0[i] + other.0[i]))
    }

    fn sub(self, other: Self) -> Self {
        Self(std::array::from_fn(|i| self.0[i] - other.0[i]))
    }

    fn scale(self, factor: f64) -> Self {
        Self(self.0.map(|v| v * factor))
    }

    fn dot(self, other: Self) -> f64 {
        self.0[0] * other.0[0] + self.0[1] * other.0[1] + self.0[2] * other.0[2]
    }

    fn cross(self, other: Self) -> Self {
        let ([ax, ay, az], [bx, by, bz]) = (self.0, other.0);
        Self([ay * bz - az * by, az * bx - ax * bz, ax * by - ay * bx])
    }

    fn length_squared(self) -> f64 {
        self.dot(self)
    }

    fn length(self) -> f64 {
        self.length_squared().sqrt()
    }

    /// Zero stays zero.
    fn unit(self) -> Self {
        let length = self.length();
        if length > 0.0 {
            self.scale(1.0 / length)
        } else {
            self
        }
    }
}

fn build_once(all: &[Vector3]) -> Result<Option<Hull>> {
    if all.len() < 4 {
        return Ok(None);
    }
    let low = all.iter().fold(Vector3::splat(f32::MAX), |low, &p| low.min(p));
    let extent = all.iter().fold(Vector3::splat(f32::MIN), |high, &p| high.max(p)) - low;
    let size = f64::from(extent.x.max(extent.y.max(extent.z)));
    if size <= 0.0 {
        return Ok(None);
    }

    let merge = (size * 1e-4) as f32;
    let mut unique: Vec<Vector3> = Vec::new();
    for &point in all {
        if !unique.iter().any(|other| other.distance_squared(point) < merge * merge) {
            unique.push(point);
        }
    }
    if unique.len() > MAX_INPUT {
        unique = spread(&unique, MAX_INPUT)?;
    }
    if unique.len() < 4 {
        return Ok(None);
    }
    let points: Vec<_> = unique.iter().map(|p| Double3([p.x, p.y, p.z].map(f64::from))).collect();
    let Some(faces) = triangulate(&points, size) else {
        return Ok(None);
    };

    let polygons = merge_triangles(&points, &faces)?;
    let mut used: Vec<_> = polygons.iter().flat_map(|(_, ring)| ring).copied().collect();
    used.sort_unstable();
    used.dedup();
    let faces = polygons.into_iter().map(|(normal, ring)| {
        // The plane is through the outermost corner, so that every corner is on it or inside
        let outermost = ring.iter().map(|&i| normal.dot(points[i])).reduce(|max, d| if d > max { d } else { max });
        let outermost =
            outermost.ok_or_else(|| Error::invalid_operation("A face of the convex hull has no corners."))?;
        let [x, y, z] = normal.0.map(|v| v as f32);
        // `used` is sorted, and has them all
        let corners = ring.iter().map(|&i| used.partition_point(|&other| other < i)).collect();
        Ok(Face { normal: Vector3::new(x, y, z), d: -outermost as f32, corners })
    });
    Ok(Some(Hull { faces: faces.collect::<Result<_>>()?, vertices: used.iter().map(|&i| unique[i]).collect() }))
}

/// Not of unit length.
fn triangle_normal(points: &[Double3], [a, b, c]: [usize; 3]) -> Double3 {
    points[b].sub(points[a]).cross(points[c].sub(points[a]))
}

/// The hull as triangles, or `None` when the points are flat.
fn triangulate(points: &[Double3], size: f64) -> Option<Vec<[usize; 3]>> {
    let furthest = |measure: &dyn Fn(Double3) -> f64| {
        let measured = points.iter().map(|&p| measure(p)).enumerate();
        measured.reduce(|best, next| if next.1 > best.1 { next } else { best })
    };

    // Two far points, the point furthest from their line, and the one furthest from that plane
    let first = points[0];
    let (i1, _) = furthest(&|p| p.sub(first).length_squared())?;
    let line = points[i1].sub(first).unit();
    let (i2, _) = furthest(&|p| p.sub(first).cross(line).length_squared())?;
    if points[i2].sub(first).cross(line).length() < size * 1e-5 {
        return None;
    }
    let normal = points[i1].sub(first).cross(points[i2].sub(first)).unit();
    let (i3, distance) = furthest(&|p| p.sub(first).dot(normal).abs())?;
    if distance < size * 1e-5 {
        return None;
    }

    let inside = first.add(points[i1]).add(points[i2]).add(points[i3]).scale(0.25);
    let outward = |[a, b, c]: [usize; 3]| {
        if triangle_normal(points, [a, b, c]).dot(points[a].sub(inside)) >= 0.0 {
            [a, b, c]
        } else {
            [a, c, b]
        }
    };
    let mut faces = [[0, i1, i2], [0, i1, i3], [0, i2, i3], [i1, i2, i3]].map(outward).to_vec();

    let mut others: Vec<_> = (0..points.len())
        .filter(|i| ![0, i1, i2, i3].contains(i))
        .map(|i| (i, points[i].sub(inside).length_squared()))
        .collect();
    others.sort_by(|(_, a), (_, b)| b.total_cmp(a));
    let tolerance = size * 1e-9;
    for (i, _) in others {
        let height = |face| triangle_normal(points, face).unit().dot(points[i].sub(points[face[0]]));
        extend_to(&mut faces, i, |face| height(face) > tolerance);
    }
    Some(faces)
}

/// Merges neighbouring triangles with nearly equal normals: the normal and the corners of each face.
fn merge_triangles(points: &[Double3], triangles: &[[usize; 3]]) -> Result<Vec<(Double3, Vec<usize>)>> {
    let normals: Vec<_> = triangles.iter().map(|&triangle| triangle_normal(points, triangle)).collect();
    // Round-off can give two triangles the same edge. The later one counts
    let by_edge: HashMap<_, _> =
        triangles.iter().enumerate().flat_map(|(t, triangle)| edges(triangle).map(move |edge| (edge, t))).collect();
    let across = |(a, b): (usize, usize)| by_edge.get(&(b, a)).copied();

    let mut polygons = Vec::new();
    // Which triangle each one was merged with
    let mut regions = vec![None; triangles.len()];
    for seed in 0..triangles.len() {
        if regions[seed].is_some() {
            continue;
        }
        regions[seed] = Some(seed);
        let unit = normals[seed].unit();
        let mut members = vec![seed];
        let mut next = 0;
        while let Some(&member) = members.get(next) {
            next += 1;
            for other in edges(&triangles[member]).filter_map(across) {
                if regions[other].is_none() && normals[other].unit().dot(unit) > MERGE_COS {
                    regions[other] = Some(seed);
                    members.push(other);
                }
            }
        }

        let is_outer = |&edge: &(usize, usize)| across(edge).is_none_or(|twin| regions[twin] != Some(seed));
        let outer = members.iter().flat_map(|&t| edges(&triangles[t])).filter(is_outer);
        match outline(outer)? {
            Some(ring) => {
                let normal = members.iter().fold(Double3::ZERO, |sum, &t| sum.add(normals[t])).unit();
                polygons.push((normal, ring));
            }
            // A region with a hole stays triangles
            None => polygons.extend(members.iter().map(|&t| (normals[t].unit(), triangles[t].to_vec()))),
        }
    }
    Ok(polygons)
}

/// The corners along the edges around a region, or `None` when they aren't a single ring.
fn outline(edges: impl Iterator<Item = (usize, usize)>) -> Result<Option<Vec<usize>>> {
    let mut edges = edges.peekable();
    let start = edges.peek().map(|&(start, _)| start);
    let mut next = HashMap::new();
    for (a, b) in edges {
        if next.insert(a, b).is_some() {
            return Ok(None);
        }
    }
    let mut ring = Vec::new();
    // C# makes a face without corners of fewer edges, and then fails
    let Some(start) = start.filter(|_| next.len() >= 3) else {
        return Ok(Some(ring));
    };
    let mut at = start;
    loop {
        ring.push(at);
        at = *next
            .get(&at)
            .ok_or_else(|| Error::invalid_operation("The edges of a face of the convex hull are open."))?;
        if at == start || ring.len() > next.len() {
            break;
        }
    }
    Ok((at == start && ring.len() == next.len()).then_some(ring))
}

/// The principal moments of an inertia tensor, and the rotation from the principal axes to its frame, found by Jacobi
/// rotations. An error when the tensor has NaN in it, as it does for hulls so large that their volume isn't finite.
pub fn principal_axes(inertia: &[[f64; 3]; 3]) -> Result<(Vector3, Quaternion)> {
    let mut a = *inertia;
    let mut v = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    for _ in 0..50 {
        if a[0][1].abs() + a[0][2].abs() + a[1][2].abs() < 1e-15 {
            break;
        }
        for (p, q) in [(0, 1), (0, 2), (1, 2)] {
            if a[p][q].abs() < 1e-18 {
                continue;
            }
            let theta = (a[q][q] - a[p][p]) / (2.0 * a[p][q]);
            if theta.is_nan() {
                return Err(Error::invalid_operation("The shape's moments of inertia aren't numbers."));
            }
            let sign = if theta < 0.0 { -1.0 } else { 1.0 };
            let tan = sign / (theta.abs() + (theta * theta + 1.0).sqrt());
            let cos = 1.0 / (tan * tan + 1.0).sqrt();
            let sin = tan * cos;
            let turn = |x: f64, y: f64| (cos * x - sin * y, sin * x + cos * y);
            for row in &mut a {
                (row[p], row[q]) = turn(row[p], row[q]);
            }
            for k in 0..3 {
                (a[p][k], a[q][k]) = turn(a[p][k], a[q][k]);
            }
            for row in &mut v {
                (row[p], row[q]) = turn(row[p], row[q]);
            }
        }
    }

    let axis = |k: usize| Vector3::new(v[0][k] as f32, v[1][k] as f32, v[2][k] as f32);
    let (x, y) = (axis(0), axis(1));
    // The rows of a rotation are where it takes the axes
    let rows = [x.extend(0.0), y.extend(0.0), x.cross(y).extend(0.0), Vector4::UNIT_W];
    let axes = Quaternion::from_rotation_matrix(&Matrix4x4::from_rows(rows)).normalize();
    let axes = if axes.w < 0.0 { -axes } else { axes };
    Ok((Vector3::new(a[0][0] as f32, a[1][1] as f32, a[2][2] as f32), axes))
}

/// Up to `count` of the points: the first, then each time the one furthest from those already picked. There must be a
/// point.
pub fn spread(points: &[Vector3], count: usize) -> Result<Vec<Vector3>> {
    let &first = points.first().ok_or_else(|| Error::invalid_operation("There are no points to pick from."))?;
    let mut picked = vec![first];
    let mut distances: Vec<_> = points.iter().map(|point| point.distance_squared(first)).collect();
    while picked.len() < count.min(points.len()) {
        let furthest = distances.iter().enumerate().fold(0, |best, (i, &distance)| {
            if distance > distances[best] || (distances[best].is_nan() && !distance.is_nan()) {
                i
            } else {
                best
            }
        });
        let next = points[furthest];
        picked.push(next);
        for (distance, point) in distances.iter_mut().zip(points) {
            let to_next = point.distance_squared(next);
            if to_next < *distance || to_next.is_nan() {
                *distance = to_next;
            }
        }
    }
    Ok(picked)
}

/// How far a shape lets others in: a third of the radius of the largest sphere inside its planes, with the convex
/// radius.
pub fn max_allowed_penetration(vertices: &[Vector3], planes: &[Vector4], convex_radius: f32) -> f32 {
    let centre = vertices.iter().fold(Vector3::ZERO, |sum, &v| sum + v) / vertices.len().max(1) as f32;
    let low = vertices.iter().fold(Vector3::splat(f32::MAX), |low, &v| low.min(v));
    let size = vertices.iter().fold(Vector3::splat(f32::MIN), |high, &v| high.max(v)) - low;
    let mut inner = largest_inscribed_radius(planes, centre, size.length());
    if inner <= 0.0 {
        inner = least([size.x, size.y, size.z].into_iter()).unwrap_or_default() / 2.0;
    }
    (inner + convex_radius) / 3.0
}

/// The radius of the largest sphere inside the planes: from the start, steps away from the nearest planes that get
/// shorter when they don't help. `size` is the shape's diagonal.
fn largest_inscribed_radius(planes: &[Vector4], start: Vector3, size: f32) -> f32 {
    let distance = |plane: &Vector4, x: Vector3| -(plane.x * x.x + plane.y * x.y + plane.z * x.z + plane.w);
    let depth_at = |x: Vector3| least(planes.iter().map(|plane| distance(plane, x)));
    let mut x = start;
    let Some(mut depth) = depth_at(x) else {
        return 0.0;
    };
    let mut step = size * 0.1;
    for _ in 0..4000 {
        if step.is_nan() || step <= size * 1e-7 {
            break;
        }
        let near = planes.iter().filter(|plane| distance(plane, x) < depth + step * 0.05);
        let away = near.fold(Vector3::ZERO, |sum, plane| sum - plane.xyz());
        if away.length_squared() < 1e-12 {
            break;
        }
        let next = x + away.normalize() * step;
        match depth_at(next) {
            Some(next_depth) if next_depth > depth => (x, depth) = (next, next_depth),
            _ => step *= 0.7,
        }
    }
    depth
}

/// A plane scaled to a unit normal. One without a normal stays as it is.
pub fn unit_plane(plane: Vector4) -> Vector4 {
    let length = plane.xyz().length();
    if length > 1e-6 {
        plane / length
    } else {
        plane
    }
}
