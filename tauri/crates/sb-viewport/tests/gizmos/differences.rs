use std::sync::Arc;

use sb_io::{Quaternion, Vector3};
use sb_settings::{GizmosMode, GizmosOrigin, GizmosSpace, KeybindId, Keybinds, ViewportSettings};
use sb_viewport::*;

use super::{is_near, User};

/// 25 in front of an object at the origin, so that an arrow is 5 long
fn user(mode: GizmosMode) -> User {
    let mut user = User::new(ViewportSettings { Viewport_Gizmo_Mode: mode, ..Default::default() });
    user.camera.transform.position = Vector3::new(0.0, 0.0, -25.0);
    user
}

/// From the camera to this point
fn at(x: f32, y: f32) -> Ray {
    let camera = Vector3::new(0.0, 0.0, -25.0);
    Ray::new(camera, (Vector3::new(x, y, 0.0) - camera).normalize())
}

const TARGET: Option<GizmoTarget<&str>> = Some(GizmoTarget {
    what: "chest",
    place: Transform::new(Vector3::ZERO, Quaternion::IDENTITY, Vector3::ONE),
    can_be_scaled: true,
});

#[test]
fn a_new_target_has_its_handles_at_once() {
    // C# looks where the handles were in the frame before
    let mut user = user(GizmosMode::Translate);
    user.hold(true, false);
    let mut gizmo = Gizmo::default();
    assert_eq!(gizmo.update(&user.frame(at(4.0, 0.0)), TARGET), None);
    assert!(gizmo.is_dragging());
    assert_eq!(gizmo.view().unwrap().hovered, Some(Axis::X));
}

#[test]
fn a_drag_belongs_to_what_it_began_with() {
    let mut user = user(GizmosMode::Translate);
    user.hold(true, false);
    let mut gizmo = Gizmo::default();
    gizmo.update(&user.frame(at(4.0, 0.0)), TARGET);
    // Another target, another mode, and none at all
    let other = Some(GizmoTarget { what: "door", ..TARGET.unwrap() });
    user.settings.Viewport_Gizmo_Mode = GizmosMode::Rotate;
    let drag = gizmo.update(&user.frame(at(6.0, 0.0)), other).unwrap();
    assert_eq!((drag.what, drag.mode, drag.is_over), ("chest", GizmosMode::Translate, false));
    assert!(is_near(drag.to.position, Vector3::new(2.0, 0.0, 0.0), 1.0), "{drag:?}");
    user.hold(false, false);
    let end = gizmo.update(&user.frame(at(9.0, 0.0)), None).unwrap();
    assert_eq!(end, Drag { is_over: true, ..drag });
    assert!(!gizmo.is_dragging());
    assert_eq!(gizmo.update(&user.frame(at(9.0, 0.0)), None), None);
    assert_eq!(gizmo.view(), None);
}

#[test]
fn a_pointer_that_says_nothing_leaves_things_where_they_are() {
    // C# gives them a place that isn't a number, or takes that of the camera
    for (mode, start, bad) in [
        (GizmosMode::Translate, at(4.0, 0.0), Ray::new(Vector3::new(-9.0, 0.0, 0.0), Vector3::UNIT_X)),
        (GizmosMode::Scale, at(5.0, 0.0), Ray::new(Vector3::new(-9.0, 0.0, 0.0), Vector3::UNIT_X)),
        (GizmosMode::Translate, at(2.6, 2.6), Ray::new(Vector3::new(0.0, 0.0, -25.0), Vector3::UNIT_X)),
        (GizmosMode::Rotate, at(2.12, 2.12), at(0.0, 0.0)),
    ] {
        let mut user = user(mode);
        user.hold(true, false);
        let mut gizmo = Gizmo::default();
        gizmo.update(&user.frame(start), TARGET);
        assert!(gizmo.is_dragging(), "{mode:?}");
        let good = gizmo.update(&user.frame(at(3.0, 4.0)), TARGET).unwrap();
        assert_ne!(good.to, good.from);
        assert_eq!(gizmo.update(&user.frame(bad), TARGET), Some(good), "{mode:?}");
    }
}

#[test]
fn keys_choose_what_the_handles_do() {
    let mut keys = Keybinds::default();
    let actions = [
        KeybindId::Cycle_Gizmo_Translation_Mode,
        KeybindId::Cycle_Gizmo_Rotation_Mode,
        KeybindId::Cycle_Gizmo_Scale_Mode,
        KeybindId::Cycle_Gizmo_Origin_Mode,
        KeybindId::Cycle_Gizmo_Space_Mode,
    ];
    for (number, action) in actions.into_iter().enumerate() {
        keys.keys.set(action, vec![sb_settings::Binding::new(90 + number as i32, false, false, false)]);
    }
    let mut input = Input::new(Arc::new(keys));
    let mut settings = ViewportSettings::default();
    let mut press = |number: i32, settings: &mut ViewportSettings| {
        let key =
            |down| InputFrame { changes: vec![InputChange::Key { key: 90 + number, down }], ..Default::default() };
        input.advance(&key(true));
        GizmoChoice::of(settings).after_keys(&input).write(settings);
        input.advance(&key(false));
        GizmoChoice::of(settings).after_keys(&input).write(settings);
        GizmoChoice::of(settings)
    };
    assert_eq!(press(1, &mut settings).mode, GizmosMode::Rotate);
    assert_eq!(press(2, &mut settings).mode, GizmosMode::Scale);
    assert_eq!(press(0, &mut settings).mode, GizmosMode::Translate);
    assert_eq!([3, 3].map(|key| press(key, &mut settings).origin), [GizmosOrigin::World, GizmosOrigin::BoundingBox]);
    assert_eq!([4, 4].map(|key| press(key, &mut settings).space), [GizmosSpace::World, GizmosSpace::Local]);
}
