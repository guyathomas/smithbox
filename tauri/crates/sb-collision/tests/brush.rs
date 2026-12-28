//! Use the real welded body, including its local transform, for picking and painting.
use sb_collision::brush::{self, Hit, Paint, Placement};
use sb_collision::mesh::CollisionBody;
use sb_havok::{profile, HavokDocument};
use sb_hkgeom::collision::bodies;
use sb_io::{Matrix4x4, Vector3};

fn body() -> CollisionBody {
    let d = HavokDocument::read(include_bytes!("fixtures/shapes/er.hkx"), &profile::ER, None).unwrap();
    CollisionBody::decode(&d.objects, &bodies(&d.objects).unwrap()[0]).unwrap().unwrap()
}

fn placed(body: &CollisionBody) -> Placement {
    let world = Matrix4x4::from_scale(Vector3::new(-2., 1., 3.))
        * Matrix4x4::from_axis_angle(Vector3::UNIT_Y, 0.23)
        * Matrix4x4::from_translation(Vector3::new(33., 6.5, -12.));
    Placement::new(body, &world).unwrap()
}
fn pick(p: Placement, body: &CollisionBody) -> Hit {
    for i in 0..body.triangles().len() {
        let [a, b, c] = body.triangle(i).unwrap().map(|v| v.transform(p.world()));
        let centre = (a + b + c) / 3.;
        let normal = p.normal(body, i).unwrap();
        if let Some(hit) = p.ray_cast(body, centre + normal * 0.2, -normal) {
            if hit.triangle != i {
                continue;
            }
            assert!((hit.distance - 0.2).abs() < 0.001);
            assert!(hit.point.distance(centre) < 0.001);
            return hit;
        }
    }
    panic!("no face could be reached")
}

#[test]
fn transformed_brush_moves_only_the_nearest_vertex_and_keeps_the_drag_falloff() {
    let mut b = body();
    let p = placed(&b);
    let hit = pick(p, &b);
    assert!(p.moves(&b, hit.point, 0.00001, None).is_none());
    let m = p.moves(&b, hit.point, 0.00001, Some(hit.vertex)).unwrap();
    assert_eq!(m.falloff(), &[(hit.vertex, 1.)]);
    let before = b.vertices().to_vec();
    let delta = Vector3::new(1., 0.25, -0.5);
    for _ in 0..2 {
        m.translate(&mut b, delta).unwrap();
    }
    for (i, &v) in before.iter().enumerate() {
        if i == hit.vertex {
            let expected = v.transform(p.world()) + delta * 2.;
            assert!(b.vertices()[i].transform(p.world()).distance(expected) < 0.001)
        } else {
            assert_eq!(v, b.vertices()[i])
        }
    }
    assert!(b.is_geometry_edited());
    b.reset();
    assert_eq!(b.vertices(), before);
}
#[test]
fn paint_has_no_radius_fallback_on_other_bodies_and_skips_the_wrong_facing() {
    let mut b = body();
    let p = placed(&b);
    let hit = pick(p, &b);
    let material = b.materials()[hit.triangle].wrapping_add(1);
    let one = Paint::new(hit, material, 0., 180.).unwrap();
    assert_eq!(p.paint(&mut b, one, None), 0);
    assert!(!b.is_edited());
    assert_eq!(p.paint(&mut b, one, Some(hit.triangle)), 1);
    assert_eq!(b.repainted_count(), 1);
    assert!(!one.moved(hit.point + Vector3::UNIT_X));
    b.reset();
    let paint = Paint::new(hit, material, 10000., 45.).unwrap();
    let original = b.materials().to_vec();
    let changed = p.paint(&mut b, paint, Some(hit.triangle));
    let mut count = 0;
    for (i, &from) in original.iter().enumerate() {
        let dot = p.normal(&b, i).unwrap().dot(hit.normal);
        let target = if dot >= 45f32.to_radians().cos() { material } else { from };
        count += usize::from(target != from);
        assert_eq!(b.materials()[i], target);
    }
    assert_eq!(changed, count);
    assert_eq!(changed, b.repainted_count());
}
#[test]
fn linked_layer_smooths_against_a_shared_plane_and_rejects_invalid_motion() {
    let mut b = body();
    let p = placed(&b);
    let v = b.vertices()[0].transform(p.world());
    let linked = p.linked(&b, v, 10000., 0.5).unwrap();
    assert_eq!(linked.falloff().first(), Some(&(0, 1.)));
    let plane = brush::fit([(&b, &linked)]).unwrap();
    let distance = |(p, n): (Vector3, Vector3)| (p - plane.center).dot(n).abs();
    let before = distance((v, plane.normal));
    linked.smooth(&mut b, plane, 0.5).unwrap();
    assert!((distance((b.vertices()[0].transform(p.world()), plane.normal)) - before * 0.5).abs() < 0.001);
    let stable = b.clone();
    assert!(linked.translate(&mut b, Vector3::splat(f32::INFINITY)).is_err());
    assert!(linked.smooth(&mut b, plane, f32::NAN).is_err());
    assert!(Placement::new(&b, &Matrix4x4::from_scale(Vector3::ZERO)).is_none());
    assert!(Placement::new(&b, &Matrix4x4::from_translation(Vector3::splat(f32::NAN))).is_none());
    assert_eq!(b, stable);
}
