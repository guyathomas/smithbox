//! The Collision Editor and Light Shell build the same world-space outline.
//! Triangulate in XZ, retaining each point's own Y on a plane. A solid box
//! instead spans the lowest point to one height above the highest.
use sb_io::{Vector2, Vector3};
use sb_settings::Localization;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

pub type Mesh = (Vec<Vector3>, Vec<[i32; 3]>);
const SPACING: f32 = 0.001;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum Mode {
    Line,
    Plane,
    Box,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Problem {
    Few(usize),
    Flat,
    Outline,
    Wall,
    Bounds,
}
impl Problem {
    pub fn message(self, words: &Localization) -> String {
        match self {
            Self::Few(n) => words.format("MAP_CollisionEditor_User_Too_Few_Points", &[&n.to_string()]),
            Self::Flat => words.get("MAP_CollisionEditor_User_Box_Flat").to_owned(),
            Self::Outline => words.get("MAP_CollisionEditor_User_Outline_Invalid").to_owned(),
            Self::Wall => words.get("MAP_CollisionEditor_User_No_Wall").to_owned(),
            Self::Bounds => "Point coordinates or height exceed the available range".into(),
        }
    }
}

fn horizontal(p: Vector3) -> Vector2 {
    Vector2::new(p.x, p.z)
}
fn separated(a: Vector3, b: Vector3) -> bool {
    horizontal(a).distance(horizontal(b)) >= SPACING
}

fn outline(raw: &[Vector3], closed: bool) -> Vec<Vector3> {
    let mut points = Vec::with_capacity(raw.len());
    for &p in raw {
        if points.last().is_none_or(|&last| separated(last, p)) {
            points.push(p);
        }
    }
    if closed && points.len() > 2 && !separated(points[0], points[points.len() - 1]) {
        points.pop();
    }
    points
}

fn area(points: &[Vector3]) -> f32 {
    points.iter().zip(points.iter().cycle().skip(1)).map(|(a, b)| a.x * b.z - b.x * a.z).sum()
}

fn cross(a: Vector2, b: Vector2, c: Vector2) -> f32 {
    (b - a).cross(c - a)
}

/// Ear clipping in the same order as CollisionEditorUserDefined. A point on
/// the ear's boundary blocks that ear. Collinear vertices are removed first
/// when they are encountered, to avoid generating a zero-area triangle.
fn triangulate(points: &[Vector3]) -> Result<Vec<[usize; 3]>, Problem> {
    let signed = area(points);
    if !signed.is_finite() || signed.abs() < 1e-8 {
        return Err(Problem::Outline);
    }
    let flat: Vec<_> = points.iter().copied().map(horizontal).collect();
    let mut ring: Vec<_> = (0..points.len()).collect();
    if signed < 0. {
        ring.reverse();
    }
    let mut triangles = Vec::with_capacity(points.len() - 2);
    while ring.len() > 3 {
        let n = ring.len();
        let mut clipped = None;
        for i in 0..n {
            let corners = [ring[(i + n - 1) % n], ring[i], ring[(i + 1) % n]];
            let [a, b, c] = corners.map(|j| flat[j]);
            let turn = cross(a, b, c);
            if turn.abs() < 1e-9 {
                clipped = Some(i);
                break;
            }
            if turn < 0. {
                continue;
            }
            if ring.iter().any(|&j| {
                let p = flat[j];
                !corners.contains(&j) && cross(a, b, p) >= 0. && cross(b, c, p) >= 0. && cross(c, a, p) >= 0.
            }) {
                continue;
            }
            triangles.push(corners);
            clipped = Some(i);
            break;
        }
        ring.remove(clipped.ok_or(Problem::Outline)?);
    }
    if let [a, b, c] = *ring.as_slice() {
        if cross(flat[a], flat[b], flat[c]).abs() >= 1e-9 {
            triangles.push([a, b, c]);
        }
    }
    if triangles.is_empty() {
        Err(Problem::Outline)
    } else {
        Ok(triangles)
    }
}

fn facing(vertices: &[Vector3], corners: [usize; 3], up: bool) -> [i32; 3] {
    let [a, b, c] = corners.map(|i| vertices[i]);
    let mut result = corners.map(|v| v as i32);
    if ((b - a).cross(c - a).y > 0.) != up {
        result.swap(1, 2);
    }
    result
}

fn quad(triangles: &mut Vec<[i32; 3]>, corners: [usize; 4], flip: bool) {
    let [a, b, c, d] = corners.map(|i| i as i32);
    triangles.extend(if flip { [[a, c, b], [a, d, c]] } else { [[a, b, c], [a, c, d]] });
}

pub fn finite(p: Vector3) -> bool {
    p.x.is_finite() && p.y.is_finite() && p.z.is_finite()
}

pub fn build(points: &[Vector3], mode: Mode, height: f32, up: bool, closed: bool, flip: bool) -> Result<Mesh, Problem> {
    let minimum = if mode == Mode::Plane { 3 } else { 2 };
    if points.len() < minimum {
        return Err(Problem::Few(minimum));
    }
    if !height.is_finite() || points.len() > i32::MAX as usize / 2 || !points.iter().copied().all(finite) {
        return Err(Problem::Bounds);
    }
    let height = height.max(0.01);
    let mut outline = outline(points, mode != Mode::Line);
    if outline.len() < minimum {
        return Err(Problem::Few(minimum));
    }
    let mut triangles = vec![];
    let vertices = match mode {
        Mode::Line => {
            let close = closed && outline.len() > 2;
            if close && !separated(outline[0], outline[outline.len() - 1]) {
                outline.pop();
            }
            let n = outline.len();
            for i in 0..if close { n } else { n - 1 } {
                let j = (i + 1) % n;
                if separated(outline[i], outline[j]) {
                    quad(&mut triangles, [i * 2, j * 2, j * 2 + 1, i * 2 + 1], flip);
                }
            }
            if triangles.is_empty() {
                return Err(Problem::Wall);
            }
            outline.into_iter().flat_map(|p| [p, p + Vector3::UNIT_Y * height]).collect()
        }
        Mode::Plane => {
            for t in triangulate(&outline)? {
                triangles.push(facing(&outline, t, up));
            }
            outline
        }
        Mode::Box => {
            if let [a, b] = *outline.as_slice() {
                if (a.x - b.x).abs() < SPACING || (a.z - b.z).abs() < SPACING {
                    return Err(Problem::Flat);
                }
                outline = vec![a, Vector3::new(b.x, a.y, a.z), b, Vector3::new(a.x, b.y, b.z)];
            }
            if area(&outline) > 0. {
                outline.reverse();
            }
            let floor = points.iter().map(|p| p.y).fold(f32::INFINITY, f32::min);
            let roof = points.iter().map(|p| p.y).fold(f32::NEG_INFINITY, f32::max) + height;
            if !roof.is_finite() || roof <= floor {
                return Err(Problem::Bounds);
            }
            let n = outline.len();
            let vertices: Vec<_> = [floor, roof]
                .into_iter()
                .flat_map(|y| outline.iter().map(move |p| Vector3::new(p.x, y, p.z)))
                .collect();
            for t in triangulate(&outline)? {
                triangles.push(facing(&vertices, t, !up));
                triangles.push(facing(&vertices, t.map(|i| i + n), up));
            }
            for i in 0..n {
                let j = (i + 1) % n;
                quad(&mut triangles, [i, j, j + n, i + n], !up);
            }
            vertices
        }
    };
    if vertices.iter().copied().all(finite) {
        Ok((vertices, triangles))
    } else {
        Err(Problem::Bounds)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const A: Vector3 = Vector3::ZERO;
    const B: Vector3 = Vector3::UNIT_X;
    const C: Vector3 = Vector3::UNIT_Z;
    #[test]
    fn concave_plane_has_its_own_elevations_and_consistent_winding() {
        let points = [A, Vector3::new(3., 1., 0.), Vector3::new(3., 0., 3.), Vector3::new(1., -1., 1.), C];
        let (v, t) = build(&points, Mode::Plane, 2., true, false, false).unwrap();
        assert_eq!(v, points);
        assert_eq!(t.len(), 3);
        let total: f32 = t
            .iter()
            .map(|triangle| {
                let [a, b, c] = triangle.map(|i| v[i as usize]);
                let y = (b - a).cross(c - a).y;
                assert!(y > 0.);
                y
            })
            .sum();
        assert_eq!(total, area(&points));
        let (_, down) = build(&points, Mode::Plane, 2., false, false, false).unwrap();
        assert_eq!(down, t.iter().map(|&[a, b, c]| [a, c, b]).collect::<Vec<_>>());
    }
    #[test]
    fn closed_line_omits_the_repeated_last_corner_and_can_flip() {
        let points = [A, B, B, C, A];
        let (v, t) = build(&points, Mode::Line, 2., true, true, true).unwrap();
        assert_eq!(v.len(), 6);
        assert_eq!(t, [[0, 3, 2], [0, 1, 3], [2, 5, 4], [2, 3, 5], [4, 1, 0], [4, 5, 1]]);
    }
    #[test]
    fn invalid_rings_and_non_finite_heights_are_rejected() {
        assert_eq!(build(&[A, B, B * 2.], Mode::Plane, 1., true, false, false), Err(Problem::Outline));
        assert_eq!(build(&[A, B], Mode::Box, 1., true, false, false), Err(Problem::Flat));
        assert_eq!(build(&[A, Vector3::UNIT_Y], Mode::Line, 1., true, false, false), Err(Problem::Few(2)));
        assert_eq!(build(&[A, B, C], Mode::Box, f32::INFINITY, true, false, false), Err(Problem::Bounds));
    }
}
