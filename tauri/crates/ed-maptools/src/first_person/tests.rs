use super::{
    spawn::{Player, Spawn, Validity},
    walk::Session,
    State,
};
use sb_collision::world::{CollisionSet, Kind, Mesh, TriangleTree, Triangles};
use sb_io::{Matrix4x4, Vector2, Vector3};
use sb_render::viewport_host::{CameraOrder, Walk};
use sb_settings::{keybinds::key_from_code, MapEditorSettings, ViewportSettings};
use sb_viewport::{Input, InputChange, InputFrame, Ray, ViewMode, ViewportCamera, ViewportRect};
use std::sync::Arc;

#[test]
fn bindings() {
    sb_contract::assert_bindings("ed-maptools/first-person", super::register);
}

fn floors(at: &[f32], material: u32) -> CollisionSet {
    let mut triangles = Triangles::default();
    for &y in at {
        let a = Vector3::new(-15., y, -15.);
        let b = Vector3::new(-15., y, 15.);
        let c = Vector3::new(15., y, 15.);
        let d = Vector3::new(15., y, -15.);
        triangles.add([a, b, c], material);
        triangles.add([a, c, d], material);
    }
    let mut set = CollisionSet::default();
    set.add(Mesh {
        kind: Kind::Map,
        map_id: "test".into(),
        entity: 12,
        part_name: "Floor".into(),
        source: String::new(),
        world: Matrix4x4::IDENTITY,
        tree: Arc::new(TriangleTree::new(&triangles)),
    });
    set
}

#[test]
fn disabling_collision_loading_releases_picking_even_mid_build() {
    let mut config = MapEditorSettings { MapEditor_ModelLoad_Collisions: true, ..Default::default() };
    let set = Arc::new(floors(&[0.], 2));
    let ray = Some(Ray::new(Vector3::UNIT_Y * 3., -Vector3::UNIT_Y));
    let mut state = State { picking: true, ..Default::default() };
    assert!(state.pick_frame(&config, false, Some(&set), ray, false));
    assert_eq!(state.hover.unwrap().state, Validity::Ready);
    config.MapEditor_ModelLoad_Collisions = false;
    assert!(!state.pick_frame(&config, true, None, ray, true));
    assert!(!state.picking && !state.swallow);
    assert!(state.spawn.is_none() && state.hover.is_none());
    config.MapEditor_ModelLoad_Collisions = true;
    assert!(!state.pick_frame(&config, false, Some(&set), ray, true));
    assert!(state.spawn.is_none());
}

#[test]
fn a_forced_build_ignores_the_old_floor_and_cancellation_survives_completion() {
    let config = MapEditorSettings { MapEditor_ModelLoad_Collisions: true, ..Default::default() };
    let old = Arc::new(floors(&[0.], 2));
    let fresh = Arc::new(floors(&[1.], 2));
    let ray = Some(Ray::new(Vector3::UNIT_Y * 3., -Vector3::UNIT_Y));
    let mut state = State { picking: true, ..Default::default() };
    assert!(state.pick_frame(&config, false, Some(&old), ray, false));
    assert!(state.hover.is_some());
    assert!(state.pick_frame(&config, true, Some(&old), ray, true));
    assert!(state.hover.is_none() && state.spawn.is_none());
    assert!(state.picking && state.swallow);
    assert_eq!(state.message, Some("Wait_Build"));
    state.cancel_pick();
    assert!(!state.pick_frame(&config, false, Some(&fresh), ray, true));
    assert!(!state.picking && !state.swallow && state.message.is_none());
    assert!(state.spawn.is_none());
    state.picking = true;
    assert!(state.pick_frame(&config, false, Some(&fresh), ray, true));
    assert!(!state.picking && state.swallow);
    assert!((state.spawn.unwrap().feet.y - 1.01).abs() < 0.001);
}

#[test]
fn only_drops_adjust_height_and_neither_tunnels_through_a_ceiling() {
    let mut player = Player::new(&MapEditorSettings::default());
    let floor = floors(&[0.], 2);
    let at = Vector3::new(2., 6., 1.);
    let spot = player.drop_from(&floor, at).unwrap();
    assert_eq!(spot.state, Validity::Ready);
    assert!((spot.feet.y - 0.01).abs() < 0.001);
    assert_eq!(player.check(&floor, at), Spawn { feet: at, state: Validity::NoGround });
    assert!(player.drop_from(&floor, -at).is_none());
    let low = floors(&[0., 1.], 2);
    assert_eq!(player.check(&low, spot.feet).state, Validity::Blocked);
    assert_eq!(player.settle(&low, spot.feet).state, Validity::Blocked);
    let slide = floors(&[0.], 401);
    player.settings.slide_not_standable = true;
    assert_eq!(player.drop_from(&slide, at).unwrap().state, Validity::NotWalkable);
    player.settings.slide_not_standable = false;
    assert_eq!(player.drop_from(&slide, at).unwrap().state, Validity::Ready);
}

fn camera(settings: &ViewportSettings) -> ViewportCamera {
    let mut camera = ViewportCamera::new(ViewportRect::new(0, 0, 1024, 800), settings);
    camera.transform.position = Vector3::new(12., 25., -52.);
    camera.transform.set_euler(Vector3::new(0.4, 0., 0.));
    camera
}

#[test]
fn camera_motion_pauses_on_loss_of_focus_and_the_editor_transform_is_restored() {
    let settings = ViewportSettings::default();
    let config = MapEditorSettings::default();
    let player = Player::new(&config);
    let set = floors(&[0.], 3);
    let spot = player.settle(&set, Vector3::ZERO);
    let mut camera = camera(&settings);
    camera.set_view_mode(ViewMode::Orthographic, &settings);
    let saved = camera.clone();
    let mut session = Session::new(saved.clone(), &config, &set, spot);
    session.capture(true);
    let mut input = Input::default();
    // The pointer was acquired by the tool button. No canvas key has arrived yet.
    let mut waiting = Walk { camera: &mut camera, input: &mut input, has_focus: false, settings: &settings };
    assert!(!session.frame(&mut waiting, &set, player, spot));
    assert!(session.captured);
    input.advance(&InputFrame {
        changes: vec![InputChange::Key { key: key_from_code("KeyW").unwrap(), down: true }],
        motion: Vector2::new(2., 2.),
        dt: 1. / 60.,
        ..Default::default()
    });
    let mut frame = Walk { camera: &mut camera, input: &mut input, has_focus: true, settings: &settings };
    for _ in 0..30 {
        assert!(!session.frame(&mut frame, &set, player, spot));
        frame.input.advance(&InputFrame { dt: 1. / 60., ..Default::default() });
    }
    assert_eq!(frame.camera.view_mode, ViewMode::Perspective);
    assert!(session.body.feet.z > 0.5, "{:?}", session.body.feet);
    assert_eq!(session.info().material, Some(3));
    let paused = session.body.feet;
    frame.has_focus = false;
    assert!(!session.frame(&mut frame, &set, player, spot));
    assert!(!session.captured);
    frame.has_focus = true;
    assert!(!session.frame(&mut frame, &set, player, spot));
    assert_eq!(session.body.feet, paused);
    let mut order = CameraOrder {
        camera: &mut camera,
        settings: &settings,
        change: Default::default(),
        edit: None,
        selection: &mut || None,
    };
    session.restore(&mut order, false, player.eye);
    assert_eq!(saved.transform, camera.transform);
    assert_eq!(saved.view_mode, camera.view_mode);
}

#[test]
fn fall_protection_returns_to_spawn_and_keep_camera_uses_the_eye_position() {
    let settings = ViewportSettings::default();
    let config = MapEditorSettings::default();
    let player = Player::new(&config);
    let set = floors(&[0.], 2);
    let spot = player.settle(&set, Vector3::ZERO);
    let mut camera = camera(&settings);
    let mut session = Session::new(camera.clone(), &config, &set, spot);
    session.body.reset(Vector3::new(0., -60., 0.));
    session.captured = true;
    let mut input = Input::default();
    input.dt = 1. / 30.;
    let mut frame = Walk { camera: &mut camera, input: &mut input, has_focus: true, settings: &settings };
    session.frame(&mut frame, &set, player, spot);
    assert_eq!(session.body.feet, spot.feet);
    assert_eq!(session.message, Some("Fell_Out"));
    let mut order = CameraOrder {
        camera: &mut camera,
        settings: &settings,
        change: Default::default(),
        edit: None,
        selection: &mut || None,
    };
    session.restore(&mut order, true, player.eye);
    assert_eq!(camera.transform.position, spot.feet + Vector3::UNIT_Y * player.eye);
}
