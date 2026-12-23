//! Which objects a box touches.

use sb_io::Vector3;
use sb_settings::ViewportSettings;
use sb_viewport::*;

use crate::user::{User, ALT};
use crate::{camera_view, fixture};

/// `IsObjectInSelectionBox` for 36 cameras, 32 objects and 40 boxes. Only the projections come from the C library, and
/// they are in the file, so there is no tolerance.
#[test]
fn boxes_touch_the_same_objects() {
    let data = std::fs::read(fixture("boxes.bin")).unwrap();
    let mut words = data.as_chunks::<4>().0.iter().map(|word| u32::from_le_bytes(*word));
    let mut word = || words.next().expect("the file is too short");
    let [views, objects, areas] = std::array::from_fn(|_| word());
    let (mut found_any, mut wrong) = (0, Vec::new());
    for number in 0..views {
        let (mode, is_slicing) = (word() as usize, word() != 0);
        let rect = ViewportRect::new(0, 0, word() as i32, word() as i32);
        let [view, projection] = std::array::from_fn(|_| std::array::from_fn(|_| f32::from_bits(word())));
        let camera = camera_view(mode, is_slicing, rect, view, projection);
        let mut point = || {
            let [x, y, z] = std::array::from_fn(|_| f32::from_bits(word()));
            Vector3::new(x, y, z)
        };
        let bounds: Vec<_> =
            (0..objects).map(|id| (id, BoundingBox::new(point(), point()), ObjectKind::Other)).collect();
        for area in 0..areas {
            let [left, top, right, bottom] = std::array::from_fn(|_| f32::from_bits(word()));
            let expected = word();
            let found = drawn(rect, (left, top), (right, bottom));
            let found = found.find(&camera, &ViewportSettings::default(), bounds.iter().copied());
            let found = found.fold(0_u32, |found, id| found | 1 << id);
            found_any += found.count_ones();
            if found != expected {
                wrong.push(format!("view {number}, box {area}: {expected:032b} in C#, {found:032b} here"));
            }
        }
    }
    assert!(words.next().is_none(), "the file has more than the test reads");
    assert!(wrong.is_empty(), "{} differences:\n{wrong:#?}", wrong.len());
    assert!(found_any > 1000, "{found_any}");
}

/// A box between these corners, which may lie outside the viewport.
fn drawn(rect: ViewportRect, from: (f32, f32), to: (f32, f32)) -> FinishedBox {
    let mut user = User::new("map", ViewportRect::new(-10_000, -10_000, 20_000, 20_000));
    let path = [from, (from.0 + 100.0, from.1), to];
    // The corners count from the viewport's own corner when the button is let go
    user.frame(from, &[crate::user::hold(ALT), crate::user::PRESS]);
    user.frame(path[1], &[]);
    user.frame(to, &[]);
    user.rect = rect;
    user.frame(to, &[crate::user::RELEASE]).0.expect("a box")
}

/// Which kinds a box selects, by the settings.
#[test]
fn settings_and_kinds() {
    const ALL: [ObjectKind; 9] = [
        ObjectKind::MapPiece,
        ObjectKind::Asset,
        ObjectKind::Enemy,
        ObjectKind::Player,
        ObjectKind::Collision,
        ObjectKind::Region,
        ObjectKind::Light,
        ObjectKind::Mesh,
        ObjectKind::Other,
    ];
    let rect = ViewportRect::new(0, 0, 100, 100);
    let one = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];
    let camera = camera_view(1, false, rect, one, one);
    let bounds = BoundingBox::around(Vector3::new(0.0, 0.0, 0.5), Vector3::splat(0.1));
    let kinds = |found: FinishedBox, settings: &ViewportSettings| -> Vec<ObjectKind> {
        let objects = ALL.iter().enumerate().map(|(id, kind)| (id as u32, bounds, *kind));
        found.find(&camera, settings, objects).map(|id| ALL[id as usize]).collect()
    };
    let mut settings = ViewportSettings::default();
    let scene = drawn(rect, (0.0, 0.0), (100.0, 100.0));
    assert_eq!(scene.targets, BoxTargets::Scene);
    assert_eq!(kinds(scene, &settings), ALL, "all are on by default");
    settings.Viewport_Enable_Box_Selection_MapPiece = false;
    settings.Viewport_Enable_Box_Selection_Asset = false;
    settings.Viewport_Enable_Box_Selection_Enemy = false;
    settings.Viewport_Enable_Box_Selection_Player = false;
    settings.Viewport_Enable_Box_Selection_Collision = false;
    settings.Viewport_Enable_Box_Selection_Region = false;
    settings.Viewport_Enable_Box_Selection_Light = false;
    assert_eq!(kinds(scene, &settings), [ObjectKind::Mesh, ObjectKind::Other]);
    let mut overlays = scene;
    overlays.targets = BoxTargets::Overlays;
    let without_meshes: Vec<_> = ALL.into_iter().filter(|kind| *kind != ObjectKind::Mesh).collect();
    assert_eq!(kinds(overlays, &settings), without_meshes);
}

/// Broken input neither panics nor selects.
#[test]
fn nothing_to_go_by() {
    let rect = ViewportRect::default();
    let mut user = User::new("map", rect);
    assert_eq!(user.drag(ALT, &[(0.0, 0.0), (50.0, 50.0)]), None, "a viewport without a size has no pointer");
    assert_eq!(user.boxes.outline(&rect), None);

    let found = drawn(ViewportRect::new(i32::MIN, i32::MIN, -5, i32::MAX), (f32::MIN / 1e35, 0.0), (9.0, 9.0));
    let camera = camera_view(0, false, rect, [f32::NAN; 16], [f32::INFINITY; 16]);
    let objects = [(1, BoundingBox::new(Vector3::ZERO, Vector3::ONE), ObjectKind::Other)];
    assert_eq!(found.find(&camera, &ViewportSettings::default(), objects).count(), 0);
}
