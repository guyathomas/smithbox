//! MfrBoxMath. A mirrored box stores a reflected Z axis. Its gizmo uses a
//! proper rotation, then puts the reflection back into the file on commit.
use sb_io::{Matrix4x4, Quaternion, Vector3, Vector4};
use sb_mapfiles::mfr::{Entry, EntryType, Mfr};
use sb_settings::GizmosMode;
use sb_viewport::Transform;

pub(super) fn mirrored(e: &Entry) -> bool {
    e.axis_x.cross(e.axis_y).dot(e.axis_z) < 0.
}

fn matrix(e: &Entry, z: Vector3) -> Matrix4x4 {
    let row = |v: Vector3, w| Vector4::new(v.x, v.y, v.z, w);
    Matrix4x4::from_rows([row(e.axis_x, 0.), row(e.axis_y, 0.), row(z, 0.), row(e.center, 1.)])
}

pub(super) fn rotation(e: &Entry) -> Quaternion {
    let z = if mirrored(e) { -e.axis_z } else { e.axis_z };
    Quaternion::from_rotation_matrix(&matrix(e, z)).normalize()
}

pub(super) fn rotate(e: &mut Entry, q: Quaternion, mirror: bool) {
    let m = Matrix4x4::from_quaternion(q.normalize());
    e.axis_x = Vector3::new(m.m11, m.m12, m.m13);
    e.axis_y = Vector3::new(m.m21, m.m22, m.m23);
    let z = Vector3::new(m.m31, m.m32, m.m33);
    e.axis_z = if mirror { -z } else { z };
}

pub(super) fn euler(e: &Entry) -> Vector3 {
    Transform::new(Vector3::ZERO, rotation(e), Vector3::ONE).euler_xzy() * (180. / std::f32::consts::PI)
}

pub(super) fn set_euler(e: &mut Entry, degrees: Vector3) {
    let mut t = Transform::new(Vector3::ZERO, Quaternion::IDENTITY, Vector3::ONE);
    t.set_euler_xzy(degrees * (std::f32::consts::PI / 180.));
    rotate(e, t.rotation, mirrored(e));
}

pub(super) fn from_bounds(min: Vector3, max: Vector3, kind: EntryType) -> Entry {
    Entry {
        r#type: kind,
        center: (min + max) * 0.5,
        half_extents: ((max - min) * 0.5).max(Vector3::splat(0.05)),
        ..Default::default()
    }
}

pub(super) fn draw(e: &Entry) -> Matrix4x4 {
    Matrix4x4::from_scale(e.half_extents * 2.)
        * Matrix4x4::from_translation(Vector3::new(0., -e.half_extents.y, 0.))
        * matrix(e, e.axis_z)
}

pub(super) fn hit(e: &Entry, origin: Vector3, direction: Vector3) -> Option<f32> {
    let d = origin - e.center;
    let h = e.half_extents;
    let (mut near, mut far) = (f32::NEG_INFINITY, f32::INFINITY);
    for (axis, half) in [(e.axis_x, h.x), (e.axis_y, h.y), (e.axis_z, h.z)] {
        let o = d.dot(axis);
        let v = direction.dot(axis);
        if v.abs() < 1e-9 {
            if o < -half || o > half {
                return None;
            }
            continue;
        }
        let a = (-half - o) / v;
        let b = (half - o) / v;
        near = near.max(a.min(b));
        far = far.min(a.max(b));
        if near > far {
            return None;
        }
    }
    (far >= 0.).then_some(near.max(0.))
}

pub(super) fn footprint(e: &Entry) -> (Vector3, Vector3) {
    let h = e.half_extents;
    let v = e.axis_x.abs() * h.x + e.axis_y.abs() * h.y + e.axis_z.abs() * h.z;
    (e.center - v, e.center + v)
}

pub(super) fn inside(m: &Mfr, e: &Entry) -> bool {
    let (min, max) = footprint(e);
    let (o, s) = (m.origin, m.grid_size);
    min.x >= o.x - s && max.x <= o.x + s && min.z >= o.z - s && max.z <= o.z + s
}

pub(super) fn fit(m: &mut Mfr) {
    if m.entries.is_empty() {
        return;
    }
    let mut min = Vector3::splat(f32::MAX);
    let mut max = -min;
    for e in &m.entries {
        let (a, b) = footprint(e);
        min = min.min(a);
        max = max.max(b);
    }
    m.origin = (min + max) * 0.5;
    let half = (max.x - min.x).max(max.z - min.z) * 0.5;
    m.grid_size = (half * 1.01).max(1.).ceil();
}

pub(super) fn gizmo(e: &Entry, root: Matrix4x4, world: bool) -> Transform {
    let q = if world { Quaternion::IDENTITY } else { Transform::from_matrix(root).rotation * rotation(e) };
    Transform::new(e.center.transform(&root), q, e.half_extents * 2.)
}

pub(super) fn moved(e: &Entry, root: Matrix4x4, from: Transform, to: Transform, mode: GizmosMode) -> Option<Entry> {
    let mut next = e.clone();
    match mode {
        GizmosMode::Translate => {
            next.center = (e.center.transform(&root) + (to.position - from.position)).transform(&root.invert()?);
        }
        GizmosMode::Rotate => {
            let base = Transform::from_matrix(root).rotation;
            let delta = to.rotation * from.rotation.inverse();
            let world = delta * base * rotation(e);
            rotate(&mut next, base.inverse() * world, mirrored(e));
        }
        GizmosMode::Scale => {
            let factor = |a: f32, b: f32| if a == 0. { 1. } else { b / a };
            let (a, b) = (from.scale, to.scale);
            let f = Vector3::new(factor(a.x, b.x), factor(a.y, b.y), factor(a.z, b.z));
            next.half_extents = (e.half_extents * f).max(Vector3::splat(0.005));
        }
        _ => return None,
    }
    Some(next)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[derive(serde::Deserialize)]
    struct Case {
        low: [f32; 3],
        high: [f32; 3],
        mirror: bool,
        q: [f32; 4],
        centre: [f32; 3],
        half: [f32; 3],
        axis: [f32; 3],
        rotated: [f32; 4],
        drawn: [f32; 3],
        start: [f32; 3],
        ray: [f32; 3],
        hit: Option<f32>,
    }
    fn v([x, y, z]: [f32; 3]) -> Vector3 {
        Vector3::new(x, y, z)
    }
    fn q([x, y, z, w]: [f32; 4]) -> Quaternion {
        Quaternion::new(x, y, z, w)
    }
    #[test]
    fn mirrored_rotations_bases_and_ray_depths_match_the_reference_editor() {
        let data: Vec<Case> = serde_json::from_str(include_str!("../../tests/fixtures/forbidden/boxes.json")).unwrap();
        assert_eq!(data.len(), 64);
        for c in data {
            let mut e = from_bounds(v(c.low), v(c.high), EntryType::MULTIPLAY_LIMIT);
            rotate(&mut e, q(c.q), c.mirror);
            assert_eq!(e.center, v(c.centre));
            assert_eq!(e.half_extents, v(c.half));
            assert_eq!(mirrored(&e), c.mirror);
            assert!(e.axis_z.distance(v(c.axis)) < 0.000002);
            assert!(rotation(&e).dot(q(c.rotated)).abs() > 0.999999);
            assert!(Vector3::new(0.5, 1., -0.5).transform(&draw(&e)).distance(v(c.drawn)) < 0.00001);
            let depth = hit(&e, v(c.start), v(c.ray));
            match (depth, c.hit) {
                (Some(a), Some(b)) => assert!((a - b).abs() < 0.0001, "{a} != {b}"),
                _ => assert_eq!(depth, c.hit),
            }
            let angles = euler(&e);
            let original = rotation(&e);
            set_euler(&mut e, angles);
            assert_eq!(mirrored(&e), c.mirror);
            assert!(rotation(&e).dot(original).abs() > 0.99999);
        }
    }
}
