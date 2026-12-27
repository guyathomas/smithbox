//! Compares the maths and the camera with C# (tauri/parity-app, RendererMathCamera.cs).
//!
//! What only adds, multiplies, divides and takes roots is compared bit for bit. Sines, tangents and arc functions come
//! from the C library, which C# calls as well, and Windows has other ones than Linux. The tolerances are for that: all
//! tests still pass when every such result is changed by its last bit at random. On Linux they pass without any.

mod sessions;
mod words;

use std::sync::Arc;

use sb_io::{Color, Matrix4x4, Quaternion, Vector2, Vector3};
use sb_msb::Shape;
use sb_settings::{Binding, KeybindId, Keybinds, MousebindId, RenderFilter, ViewportSettings};
use sb_viewport::*;
use words::Words;

/// For one call of the C library and a few operations with its result.
pub const LIBRARY: f32 = 8.0 * f32::EPSILON;

#[test]
fn transforms() {
    let mut data = Words::open("transforms");
    for case in 0..80 {
        data.case = case.to_string();
        let (position, rotation) = (data.vector3(), data.quaternion());
        let [scale, euler, offset] = [data.vector3(), data.vector3(), data.vector3()];
        let matrix = data.matrix();

        data.rotation("EulerToQuaternion", euler_to_quaternion(euler), LIBRARY);
        data.rotation("EulerToQuaternionXZY", euler_xzy_to_quaternion(euler), LIBRARY);
        data.angles("QuaternionToEuler", quaternion_to_euler(rotation));
        let transform = Transform::new(position, rotation, scale);
        data.angles("EulerRotationXZY", transform.euler_xzy());
        data.exact("RotationMatrix", transform.rotation_matrix());
        data.exact("WorldMatrix", transform.world_matrix());
        data.exact("CameraViewMatrixLH", transform.view_matrix());
        data.exact("LookRotation", look_rotation(euler, offset));

        let turned = transform + Transform::new(offset, euler_to_quaternion(euler), scale);
        for (name, sum) in [("+ Vector3", transform + offset), ("+ Transform", turned)] {
            data.exact(name, sum.position);
            // The angles of both are added first
            data.rotation(name, sum.rotation, 1e-5);
            data.exact(name, sum.scale);
        }

        let placed = Transform::from_matrix(matrix);
        data.exact("WorldMatrix of a matrix", placed.world_matrix());
        data.exact("CameraViewMatrixLH of a matrix", placed.view_matrix());
        data.exact("Position of a matrix", placed.position);
        data.exact("Rotation of a matrix", placed.rotation);
        data.exact("Scale of a matrix", placed.scale);
    }
    // Half a turn is 180 here, and -180 is wrong
    for case in 0..3 {
        data.case = format!("half a turn {case}");
        let turn = data.quaternion();
        data.close("QuaternionToEuler", quaternion_to_euler(turn), LIBRARY);
    }
    while !data.is_empty() {
        let matrix = data.matrix();
        data.case = format!("{matrix:?}");
        data.close("MatrixToEulerXZY", matrix_to_euler_xzy(&matrix), LIBRARY);
    }
    data.finish();
}

#[test]
fn boxes() {
    let mut data = Words::open("boxes");
    let frustum = Frustum::new(&orthographic(2.0, 2.0, -1.0, 1.0));
    for case in 0..200 {
        data.case = case.to_string();
        let (a, b, matrix, gap) = (data.bounds(), data.bounds(), data.matrix(), data.float());
        let points: [Vector3; 5] = std::array::from_fn(|_| data.vector3());

        data.exact("GetCenter", a.center());
        data.exact("GetVolume", a.volume());
        data.exact("GetOverlapingVolume", a.overlap(b));
        data.exact("Transform", a.transform(&matrix));
        data.exact("Combine", a.combine(b));
        let (intersects, is_near) = (data.flag(), data.flag());
        data.same("Intersects", a.intersects(b), intersects);
        data.same("BoundsIntersect", a.is_near(b, gap), is_near);
        data.exact("CreateFromVertices", BoundingBox::from_points(points).unwrap());
        let is_shown = data.flag();
        data.same("BoundingFrustum.Contains", frustum.shows(&b), is_shown);
    }
    data.finish();
    assert_eq!(BoundingBox::from_points([]), None);
}

#[test]
fn rays() {
    let mut data = Words::open("rays");
    let mut hits = [0; 4];
    for case in 0..640 {
        data.case = case.to_string();
        let ray = Ray::new(data.vector3(), data.vector3());
        let bounds = data.bounds();
        let (target, radius, normal) = (data.vector3(), data.float(), data.vector3());
        let triangle = [data.vector3(), data.vector3(), data.vector3()];

        let is_along_side = [
            (ray.direction.x, ray.origin.x, bounds.min.x, bounds.max.x),
            (ray.direction.y, ray.origin.y, bounds.min.y, bounds.max.y),
            (ray.direction.z, ray.origin.z, bounds.min.z, bounds.max.z),
        ]
        .iter()
        .any(|(direction, origin, min, max)| *direction == 0.0 && (origin == min || origin == max));

        let tests = [
            ("RayBoxIntersection", ray.hit_box(&bounds)),
            ("RaySphereIntersection", ray.hit_sphere(target, radius)),
            ("RayPlaneIntersection", ray.hit_plane(target, normal)),
            ("Ray.Intersects(triangle)", ray.hit_triangle(triangle)),
        ];
        for (kind, (name, actual)) in tests.into_iter().enumerate() {
            let (is_hit, distance) = (data.flag(), data.float());
            if kind == 0 {
                let simple = data.flag();
                assert_eq!(simple, is_hit, "case {case}: the two box tests of C# agree");
                if is_along_side {
                    continue;
                }
            }
            hits[kind] += usize::from(is_hit);
            data.same(name, actual.map(f32::to_bits), is_hit.then_some(distance.to_bits()));
        }
    }
    data.finish();
    assert!(hits.iter().all(|hits| *hits > 25), "{hits:?}");
}

/// A ray in the plane of a side is a hit if it goes along the box. C# gets NaN, and takes it for a hit anywhere.
#[test]
fn ray_along_a_side() {
    let bounds = BoundingBox::new(Vector3::ZERO, Vector3::ONE);
    let swapped = BoundingBox::new(Vector3::ONE, Vector3::ZERO);
    let hit = |origin, direction| {
        let hit = Ray::new(origin, direction).hit_box(&bounds);
        assert_eq!(hit, Ray::new(origin, direction).hit_box(&swapped));
        hit
    };
    assert_eq!(hit(Vector3::new(0.0, 5.0, 0.5), -Vector3::UNIT_Y), Some(4.0));
    assert_eq!(hit(Vector3::new(1.0, 5.0, 0.5), -Vector3::UNIT_Y), Some(4.0));
    assert_eq!(hit(Vector3::new(0.0, 5.0, 3.0), -Vector3::UNIT_Y), None);
    let flat = BoundingBox::new(Vector3::ZERO, Vector3::new(0.0, 1.0, 1.0));
    assert_eq!(Ray::new(Vector3::new(0.0, 0.5, -2.0), Vector3::UNIT_Z).hit_box(&flat), Some(2.0));
    assert_eq!(hit(Vector3::splat(5.0), Vector3::ZERO), None);
}

#[test]
fn a_ray_hits_nothing_that_is_nan() {
    let nan = Vector3::new(f32::NAN, 0.5, 0.5);
    let bounds = BoundingBox::new(Vector3::ZERO, Vector3::ONE);
    for direction in [Vector3::UNIT_X, Vector3::UNIT_Y, Vector3::ONE] {
        let ray = Ray::new(Vector3::splat(0.5), direction);
        assert!(ray.hit_box(&bounds).is_some());
        for bounds in [BoundingBox::new(nan, Vector3::ONE), BoundingBox::new(Vector3::ZERO, nan)] {
            assert_eq!(ray.hit_box(&bounds), None);
        }
        let lost = Ray::new(nan, direction);
        assert_eq!(lost.hit_box(&bounds), None);
        assert_eq!(lost.hit_sphere(Vector3::ZERO, 1.0), None);
        assert_eq!(lost.hit_plane(Vector3::ZERO, direction), None);
        assert_eq!(lost.hit_triangle([Vector3::UNIT_X, Vector3::UNIT_Y, Vector3::UNIT_Z]), None);
    }
}

/// A distance means the same point in the space of the object and in the world.
#[test]
fn a_ray_in_the_space_of_an_object() {
    let half = std::f32::consts::FRAC_1_SQRT_2;
    let turned = Quaternion::new(0.0, half, 0.0, half);
    let world = Transform::new(Vector3::new(5.0, 0.0, 2.0), turned, Vector3::splat(2.0)).world_matrix();
    let ray = Ray::new(Vector3::new(5.0, 0.5, -10.0), Vector3::new(0.0, 0.0, 3.0));
    let bounds = BoundingBox::new(Vector3::ZERO, Vector3::ONE).transform(&world);
    let in_world = ray.hit_box(&bounds).unwrap();
    let in_object = ray.transform(&world.invert().unwrap()).hit_box(&BoundingBox::new(Vector3::ZERO, Vector3::ONE));
    assert!((in_world - 10.0 / 3.0).abs() < 1e-5 && (in_object.unwrap() - in_world).abs() < 1e-5, "{in_object:?}");
}

#[test]
fn projections() {
    let mut data = Words::open("projections");
    for case in 0..60 {
        data.case = case.to_string();
        let [fov, aspect, near, far, size, orthographic_near, angle, scaling, focus] = data.floats();
        let matrix = data.matrix();
        data.close("CreatePerspective", perspective(fov, aspect, near, far), LIBRARY);
        let straight = orthographic(size * aspect, size, orthographic_near, far);
        data.exact("CreateOrthographic", straight);
        data.close("CreateOblique", oblique(&straight, angle, scaling, focus), LIBRARY * 2.0);
        let (scale, rest) = extract_scale(&matrix);
        data.exact("ExtractScale", scale);
        data.exact("ExtractScale, the rest", rest);
    }
    data.finish();
}

#[test]
fn colors() {
    let mut data = Words::open("colors");
    let color = |argb: u32| {
        let [b, g, r, a] = argb.to_le_bytes();
        Color { r, g, b, a }
    };
    for case in 0..100 {
        data.case = case.to_string();
        let (channels, bytes, alpha) = (data.vector3(), color(data.word()), data.float());
        let expected = [color(data.word()), color(data.word())];
        data.same("GetTransparencyColor", [transparent(channels, alpha), with_alpha(bytes, alpha)], expected);
    }

    data.finish();

    // C# throws for these
    assert_eq!(transparent(Vector3::new(2.0, -1.0, f32::NAN), 200.0), Color { r: 255, g: 0, b: 0, a: 255 });
}

#[test]
fn draw_groups() {
    fn groups(data: &mut Words) -> Option<Vec<u32>> {
        let count = data.int();
        (count >= 0).then(|| (0..count).map(|_| data.word()).collect())
    }

    let mut data = Words::open("draw_groups");
    let mut shown = 0;
    for case in 0..40 {
        let mask = groups(&mut data).map(|groups| DisplayMask { groups, ..DisplayMask::default() });
        let mut display = DisplayGroups { mask, ..DisplayGroups::default() };
        for map in 0..data.word() {
            let mask = DisplayMask {
                groups: groups(&mut data).unwrap(),
                character_groups: groups(&mut data),
                hides_all_when_empty: data.flag(),
            };
            data.case = format!("{case}, map {map}");
            let expected = data.flag();
            data.same("IsSwitchedOff", mask.is_switched_off(), expected);
            display.overrides.insert(map, mask);
        }
        for number in 0..24 {
            let object = DrawGroups {
                groups: groups(&mut data),
                map: u32::try_from(data.int()).ok(),
                zero_groups_hidden: data.flag(),
                is_character: data.flag(),
            };
            data.case = format!("{case}, object {number}");
            let expected = data.flag();
            shown += usize::from(expected);
            data.same("IsInDisplayGroup", display.shows(&object), expected);
        }
    }
    data.finish();
    assert!((200..800).contains(&shown), "{shown}");
}

#[test]
fn map_boxes() {
    let mut data = Words::open("map_boxes");
    for case in 0..48 {
        data.case = case.to_string();
        let (drawn, framing, position) = (data.bounds(), data.bounds(), data.vector3());
        let kind = data.int();
        let [width, height, depth] = data.floats();
        let parent = data.matrix();
        let shape = match kind {
            0 => Some(Shape::Point {}),
            1 => Some(Shape::Circle { radius: width }),
            2 => Some(Shape::Sphere { radius: width }),
            3 => Some(Shape::Cylinder { radius: width, height }),
            4 => Some(Shape::Rectangle { width, depth }),
            5 => Some(Shape::Box { width, depth, height }),
            6 => Some(Shape::Composite { children: Default::default() }),
            _ => None,
        };
        data.exact("a region", region_box(drawn, framing, position, shape.as_ref(), &parent));
        data.exact("a light", light_box(position, width, &parent));
    }
    data.finish();
}

#[test]
fn views() {
    let mut data = Words::open("views");
    let boxes: [BoundingBox; 64] = std::array::from_fn(|_| data.bounds());
    for case in 0..60 {
        data.case = case.to_string();
        let settings = ViewportSettings {
            Viewport_Camera_FOV: data.float(),
            Viewport_Perspective_Near_Clip: data.float(),
            Viewport_Perspective_Far_Clip: data.float(),
            Viewport_Orthographic_Near_Clip: data.float(),
            Viewport_Orthographic_Far_Clip: data.float(),
            ..ViewportSettings::default()
        };
        let mut camera =
            ViewportCamera::new(ViewportRect::new(data.int(), data.int(), data.int(), data.int()), &settings);
        camera.view_mode = ViewMode::ALL[data.word() as usize];
        camera.transform.position = data.vector3();
        camera.transform.rotation = data.quaternion();
        camera.orthographic_size = data.float();
        camera.focus_distance = data.float();
        camera.slice = data.flag();
        let _ = camera.set_slice_half_depth(data.float());
        camera.oblique_angle = data.float();
        camera.oblique_scaling = data.float();
        camera.fov_override = Some(data.float()).filter(|fov| *fov != 0.0);
        camera.shake = data.matrix();

        let view = camera.view(&settings);
        let is_slicing = data.flag();
        data.same("IsSlicing", view.is_slicing, is_slicing);
        data.exact("the direction", view.forward);
        data.exact("CameraViewMatrixLH", view.view);
        data.exact("DrawnViewMatrix", view.drawn_view);
        data.close("ProjectionMatrix", view.projection, LIBRARY * 2.0);

        let frustum = view.frustum();
        let expected = [data.word(), data.word()];
        let shown =
            [0, 32].map(|from| (0..32).fold(0, |bits, bit| bits | u32::from(frustum.shows(&boxes[from + bit])) << bit));
        data.same("Frustum.Contains", shown, expected);

        for point in 0..13 {
            data.case = format!("{case}, point {point}");
            let (screen, in_front) = view.world_to_screen(data.vector3());
            // As a part of the image: a point close to a side is the difference of two large numbers
            let in_image = |p: Vector2| [p.x / camera.rect.width as f32, p.y / camera.rect.height as f32];
            let expected = data.vector2();
            data.compare("WorldToScreen", &in_image(screen), &in_image(expected), 5e-6);
            let expected = data.flag();
            data.same("WorldToScreen, in front", in_front, expected);
        }
        for number in 0..6 {
            data.case = format!("{case}, ray {number}");
            let ray = view.ray(data.vector2());
            data.close("GetRay, the origin", ray.origin, 5e-5);
            // From a point on the near plane to one on the far plane, which can be 10 cm apart
            data.close("GetRay, the direction", ray.direction, if is_slicing { 3e-4 } else { 5e-6 });
        }
        for number in 0..4 {
            data.case = format!("{case}, depth {number}");
            let point = view.point_at(data.vector2(), data.float()).unwrap();
            data.close("Unproject", point, 1e-4);
        }
        assert_eq!(view.point_at(Vector2::ZERO, 0.0), None);

        for _ in 0..4 {
            let pointer = data.vector2();
            data.case = format!("{case}, {pointer:?}");
            let expected = data.flag();
            data.same("MouseInViewport", camera.rect.has_pointer(pointer), expected);
        }

        data.case = case.to_string();
        let (bounds, offset, distance) = (data.bounds(), data.vector3(), data.float());
        let mut framed = |name: &str, camera: &ViewportCamera| {
            data.close(name, camera.transform.position, 1e-5);
            data.close(name, camera.focus_distance, 1e-5);
            data.close(name, camera.orthographic_size, 1e-5);
        };
        camera.frame_box(bounds, offset, distance, &settings);
        framed("FrameBox", &camera);
        camera.fit_box(bounds, &settings);
        framed("FitBox", &camera);
        camera.frame_position(offset, distance, &settings);
        framed("FramePosition", &camera);

        let settings = ViewportSettings { Viewport_Oblique_Snap_To_Axis: false, ..settings };
        camera.focus_distance = match case % 5 {
            0 => -distance,
            1 => 0.0,
            _ => distance,
        };
        camera.set_view_mode(ViewMode::ALL[(case + 1) % 3], &settings);
        framed("SetProjectionType", &camera);
        camera.snap_to_nearest_axis();
        framed("SnapToNearestAxis", &camera);
        data.rotation("SnapToNearestAxis", camera.transform.rotation, 0.0);

        let settings = ViewportSettings { Viewport_Oblique_Snap_To_Axis: true, ..settings };
        let slanted = data.quaternion();
        for _ in 0..2 {
            camera.transform.rotation = slanted;
            camera.set_view_mode(ViewMode::Oblique, &settings);
            data.rotation("SetProjectionType, oblique", camera.transform.rotation, 0.0);
        }
    }
    data.finish();
}

/// The changes of a frame, as `Snapshot.Write` has them.
fn read_changes(data: &mut Words) -> Vec<InputChange> {
    (0..data.word())
        .map(|_| match data.int() {
            key if key < 65536 => InputChange::Key { key: key / 2, down: key % 2 == 1 },
            button => InputChange::Button { button: (button - 65536) / 2, down: button % 2 == 1 },
        })
        .collect()
}

#[test]
fn input() {
    let number = |key: &str| sb_settings::keybinds::key_from_code(key).unwrap();
    let (w, a) = (number("KeyW"), number("KeyA"));
    let key = |key, ctrl, shift, alt| Binding::new(key, ctrl, shift, alt);
    let actions = [
        (KeybindId::MoveForward, vec![key(w, false, false, false)]),
        (KeybindId::MoveLeft, vec![key(a, true, false, false), key(number("ArrowLeft"), false, false, false)]),
        (KeybindId::Reset, vec![key(w, false, true, true)]),
        (KeybindId::Frame, vec![]),
        (KeybindId::Viewport_View_Top, vec![key(0, false, false, false)]),
        (
            KeybindId::Viewport_View_Bottom,
            vec![key(number("ShiftLeft"), false, false, false), key(a, false, false, false)],
        ),
    ];
    let mouse_actions = [
        (MousebindId::Viewport_Enable_Viewport_Movement, vec![key(2, false, false, false), key(0, true, false, false)]),
        (MousebindId::Viewport_Picking_Action, vec![key(99, false, false, false)]),
    ];
    let mut keybinds = Keybinds::default();
    for (action, bindings) in &actions {
        keybinds.keys.set(*action, bindings.clone());
    }
    for (action, bindings) in &mouse_actions {
        keybinds.mouse.set(*action, bindings.clone());
    }

    let mut data = Words::open("input");
    let mut input = Input::new(Arc::new(keybinds));
    for frame in 0..400 {
        data.case = frame.to_string();
        input.advance(&InputFrame { changes: read_changes(&mut data), ..InputFrame::default() });
        input.exclusive = (frame / 100 == 1).then(|| vec![actions[0].0, actions[2].0]);
        input.blocked = if frame / 100 == 2 { vec![actions[0].0, actions[5].0] } else { Vec::new() };

        let mut answers = Vec::new();
        for (action, _) in &actions {
            answers.extend([input.is_down(*action), input.is_pressed(*action), input.is_released(*action)]);
        }
        for (action, _) in &mouse_actions {
            answers.extend([
                input.is_mouse_down(*action),
                input.is_mouse_pressed(*action),
                input.is_mouse_released(*action),
            ]);
        }
        answers.extend([input.ctrl(), input.shift(), input.alt(), input.is_key_pressed(a)]);
        answers.extend([input.is_button_down(MouseButton::Middle), input.is_button_pressed(MouseButton::Middle)]);

        let bits = data.word();
        let expected: Vec<bool> = (0..answers.len()).rev().map(|bit| bits >> bit & 1 == 1).collect();
        data.same("the answers", answers, expected);
    }
    data.finish();
}

/// 0 is no key and 99 no button: what the page sends for ones that it doesn't know must not set off a binding to nothing.
#[test]
fn a_binding_to_nothing_does_nothing() {
    let mut keybinds = Keybinds::default();
    keybinds.keys.set(KeybindId::Reset, vec![Binding::new(0, false, false, false)]);
    keybinds.mouse.set(MousebindId::Viewport_Picking_Action, vec![Binding::new(99, false, false, false)]);
    let mut input = Input::new(Arc::new(keybinds));
    for down in [true, false] {
        let changes = vec![InputChange::Key { key: 0, down }, InputChange::Button { button: 99, down }];
        input.advance(&InputFrame { changes, ..InputFrame::default() });
        let (key, button) = (KeybindId::Reset, MousebindId::Viewport_Picking_Action);
        assert!(!input.is_down(key) && !input.is_pressed(key) && !input.is_released(key));
        assert!(!input.is_mouse_down(button) && !input.is_mouse_pressed(button));
    }
}

#[test]
fn a_key_that_goes_down_and_up_in_one_frame_is_lost() {
    let w = sb_settings::keybinds::key_from_code("KeyW").unwrap();
    let mut input = Input::new(Arc::default());
    let changes = [true, false].map(|down| InputChange::Key { key: w, down }).to_vec();
    input.advance(&InputFrame { changes, ..InputFrame::default() });
    assert!(!input.is_key_pressed(w) && !input.is_down(KeybindId::MoveForward));
    input.advance(&InputFrame::default());
    assert!(!input.is_released(KeybindId::MoveForward));
}

/// The page loses the focus while the camera turns and moves.
#[test]
fn letting_everything_go_frees_the_pointer() {
    let w = sb_settings::keybinds::key_from_code("KeyW").unwrap();
    let settings = ViewportSettings::default();
    let mut camera = ViewportCamera::new(ViewportRect::new(0, 0, 200, 100), &settings);
    let mut input = Input::new(Arc::default());
    let pointer = Vector2::new(20.0, 30.0);
    let changes = vec![
        InputChange::Key { key: w, down: true },
        InputChange::Button { button: MouseButton::Right as i32, down: true },
    ];
    input.advance(&InputFrame { dt: 0.1, pointer, changes, ..InputFrame::default() });
    let update = camera.update(&input, &settings);
    assert!(update.is_busy && camera.is_turning());
    assert_eq!(update.capture, Some(pointer));
    let position = camera.transform.position;
    assert!(position.z > 0.0);

    input.release_all();
    assert!(input.is_released(KeybindId::MoveForward) && !input.is_down(KeybindId::MoveForward));
    assert_eq!(camera.update(&input, &settings), CameraUpdate::default());
    assert!(!camera.is_turning());

    input.advance(&InputFrame { dt: 0.1, pointer, ..InputFrame::default() });
    assert!(!input.is_released(KeybindId::MoveForward));
    assert_eq!(camera.update(&input, &settings), CameraUpdate::default());
    assert_eq!(camera.transform.position, position);
}

#[test]
fn names() {
    let path = format!("{}/tests/fixtures/math_camera/names.json", env!("CARGO_MANIFEST_DIR"));
    let names: serde_json::Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    let entry =
        |value: i32, name: String, title: &str| serde_json::json!({ "Name": name, "Value": value, "Title": title });

    let modes: Vec<_> = ViewMode::ALL.iter().map(|m| entry(*m as i32, format!("{m:?}"), m.title())).collect();
    assert_eq!(names["ViewModes"], serde_json::Value::from(modes));
    let views: Vec<_> = PresetView::ALL.iter().map(|v| entry(*v as i32, format!("{v:?}"), v.title())).collect();
    assert_eq!(names["PresetViews"], serde_json::Value::from(views));
    let filters: Vec<_> = RENDER_FILTERS
        .iter()
        .map(|(filter, title)| {
            let name = title.trim_start_matches("VIEWPORT_ENUM_RenderFilter_");
            entry(filter.0, name.to_owned(), title)
        })
        .collect();
    assert_eq!(names["RenderFilters"], serde_json::Value::from(filters));

    let presets = [ObliquePreset::Cabinet, ObliquePreset::Cavalier, ObliquePreset::Plan].map(|p| format!("{p:?}"));
    assert_eq!(names["ObliquePresets"], serde_json::json!(presets));
    let markers = [ModelMarker::Enemy, ModelMarker::Object, ModelMarker::Player, ModelMarker::Other, ModelMarker::None];
    assert_eq!(names["ModelMarkers"], serde_json::json!(markers.map(|m| format!("{m:?}"))));
    let types = [
        ("Flver", ResourceType::FLVER),
        ("Texture", ResourceType::TEXTURE),
        ("CollisionHKX", ResourceType::COLLISION_HKX),
        ("Navmesh", ResourceType::NAVMESH),
        ("NavmeshHKX", ResourceType::NAVMESH_HKX),
        ("All", ResourceType::ALL),
    ];
    let types: Vec<_> = types.map(|(name, kind)| serde_json::json!({ "Name": name, "Value": kind.0 })).into();
    assert_eq!(names["ResourceTypes"], serde_json::Value::from(types));

    let quad: Vec<f32> =
        names["FullScreenQuad"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap() as f32).collect();
    assert_eq!(quad, FULL_SCREEN_QUAD.as_flattened());
}

#[test]
fn flags() {
    let characters = RenderFilter(RenderFilter::Character.0 | RenderFilter::Region.0);
    assert!(filters_overlap(characters, RenderFilter(RenderFilter::Region.0 | RenderFilter::Light.0)));
    assert!(!filters_overlap(RenderFilter::Region, RenderFilter::Light));
    let kinds = ResourceType::FLVER | ResourceType::TEXTURE;
    assert!(kinds.has(ResourceType::TEXTURE) && !kinds.has(ResourceType::NAVMESH));
    assert!(!kinds.has(ResourceType::TEXTURE | ResourceType::NAVMESH));
}

/// Values that a user or a file can bring about, where C# throws or loses the camera.
#[test]
fn odd_values_do_no_harm() {
    let nan = f32::NAN;
    for mode in ViewMode::ALL {
        for settings in [
            ViewportSettings::default(),
            ViewportSettings { Viewport_Camera_FOV: 0.0, Viewport_Orthographic_Far_Clip: 0.0, ..Default::default() },
            ViewportSettings { Viewport_Camera_FOV: nan, Viewport_DefaultOrthographicSize: nan, ..Default::default() },
        ] {
            let mut camera = ViewportCamera::new(ViewportRect::new(0, 0, 0, 0), &settings);
            camera.set_view_mode(mode, &settings);
            let before = camera.clone();
            camera.frame_box(BoundingBox::new(Vector3::ZERO, Vector3::splat(nan)), Vector3::ONE, 5.0, &settings);
            camera.frame_box(BoundingBox::default(), Vector3::splat(nan), 5.0, &settings);
            camera.fit_box(BoundingBox::new(Vector3::ZERO, Vector3::splat(f32::INFINITY)), &settings);
            camera.frame_position(Vector3::ZERO, nan, &settings);
            assert_eq!(format!("{before:?}"), format!("{camera:?}"));

            let view = camera.view(&settings);
            assert_eq!(view.point_at(Vector2::new(5.0, 5.0), 0.5), None);
            let _ = view.world_to_screen(Vector3::splat(nan));
            let ray = view.ray(Vector2::new(5.0, nan));
            assert!(ray.direction.length() > 0.9, "{mode:?}: {ray:?}");
        }
    }
    let settings = ViewportSettings::default();
    for rect in [ViewportRect::new(0, 0, 100, 0), ViewportRect::new(0, 0, 0, 100)] {
        let projection = ViewportCamera::new(rect, &settings).view(&settings).projection;
        assert!(projection.m11.is_normal() && projection.m22.is_normal(), "{projection:?}");
    }

    let mut input = Input::default();
    let pointer = Vector2::new(3.0, 4.0);
    input.advance(&InputFrame { dt: 0.1, pointer, ..InputFrame::default() });
    let lost = Vector2::new(5.0, nan);
    input.advance(&InputFrame { dt: nan, pointer: lost, motion: lost, wheel: f32::INFINITY, changes: Vec::new() });
    assert_eq!((input.dt, input.pointer, input.motion, input.wheel), (0.0, pointer, Vector2::new(5.0, 0.0), 0.0));

    assert!(!ViewportRect::new(i32::MAX, i32::MAX, i32::MAX, i32::MAX).has_pointer(Vector2::new(nan, 1e30)));
    assert_eq!(Transform::from_matrix(Matrix4x4::IDENTITY), Transform::default());
}

#[test]
fn a_camera_looks_at_a_place_and_goes_around_it() {
    let settings = ViewportSettings::default();
    let mut camera = ViewportCamera::new(ViewportRect::new(0, 0, 200, 100), &settings);
    let forward = |camera: &ViewportCamera| Vector3::UNIT_Z.transform(&camera.transform.rotation_matrix());
    let target = Vector3::new(4.0, 5.0, 6.0);
    for way in [[1.0, 2.0, 3.0], [-3.0, -1.0, 2.0], [2.0, 1.0, -5.0], [0.0, 4.0, 0.0], [0.0, -4.0, 0.0]] {
        let position = target - Vector3::new(way[0], way[1], way[2]);
        camera.look_at(position, target, &settings);
        let distance = target.distance(position);
        assert!(camera.transform.position.distance(position) < 1e-3, "{way:?}");
        assert!(forward(&camera).distance((target - position) / distance) < 1e-3, "{way:?}");
        assert!((camera.focus_distance - distance).abs() < 1e-3);
    }
    let before = camera.transform;
    camera.look_at(target, target, &settings);
    assert_eq!(camera.transform, before);

    camera.orbit(90.0, 0.0, None, &settings);
    assert!(camera.transform.position.distance(target - Vector3::UNIT_X * 4.0) < 1e-3);
    camera.orbit(0.0, 90.0, Some(7.0), &settings);
    assert!(camera.transform.position.distance(target + Vector3::UNIT_Y * 7.0) < 1e-3);
    assert_eq!(camera.focus_distance, 7.0);
}
