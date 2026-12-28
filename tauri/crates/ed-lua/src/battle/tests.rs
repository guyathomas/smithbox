use super::{
    geometry::{angle, facing, Pose, Scene},
    locomotion::Locomotion,
    player::{ClipTurn, Frame, Motion, Player},
    walking::parse_ids,
    world::Role,
};
use crate::sim::{LuaActStep, LuaScene, LuaSimulation, LuaStepKind};
use sb_io::{Matrix4x4, Vector3};
use serde_json::Value;

pub(super) fn fixture() -> Value {
    serde_json::from_str(include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/battle/viewer.json")))
        .unwrap()
}
fn close(left: f64, right: f64) {
    assert!((left - right).abs() < 0.0002, "{left} != {right}");
}
fn xyz(expected: &Value, point: Vector3) {
    for (name, value) in [("X", point.x), ("Y", point.y), ("Z", point.z)] {
        close(f64::from(value), expected[name].as_f64().unwrap());
    }
}

#[test]
fn placements_and_scene_answers_match_lua_viewer() {
    let fixture = fixture();
    let mut scene = Scene::default();
    scene.placement.distance = 6.5;
    scene.placement.bearing = 42.;
    let own = -Vector3::UNIT_Z;
    let other = Vector3::UNIT_X;
    for case in fixture["Poses"].as_array().unwrap() {
        match case["Name"].as_str().unwrap() {
            "empty" => {}
            "without target" => scene.character = Some(Pose::of(Matrix4x4::IDENTITY, own)),
            "placed" => scene.target = Some(Pose::of(scene.placement.place(scene.character.unwrap(), other), other)),
            "moved" => {
                scene.character = Some(Pose::of(facing(Vector3::new(3., 5., -7.), Vector3::new(-2., 0., 5.), own), own))
            }
            "dragged" => {
                scene.target = Some(Pose::of(
                    scene.placement.drag(scene.character.unwrap(), other, Vector3::new(-2., 4., -10.)),
                    other,
                ))
            }
            step @ ("walking" | "coincident") => {
                let (at, front) = if step == "walking" {
                    (Vector3::new(3., 1.3, -8.), other)
                } else {
                    (Vector3::new(3., 2., -7.), Vector3::UNIT_Z)
                };
                let world = scene.placement.walk(scene.character.unwrap(), Some(other), at, front);
                scene.target = world.map(|world| Pose::of(world, other));
            }
            "unseen" => {
                scene.target = None;
                scene.placement.walk(scene.character.unwrap(), None, Vector3::new(-1., 2., 3.), Vector3::UNIT_Z);
                // The C# fixture sets the target pose without entering first person.
                scene.placement.walking_front = None;
            }
            name => panic!("Unknown pose {name}"),
        }
        xyz(&case["Point"], scene.point());
        if let Some(target) = scene.target {
            xyz(&case["Front"], target.front);
        }
        let player = scene.character.map_or(0., |a| angle(a.feet, a.front, scene.point(), 1e-6));
        for (field, value) in [
            ("TargetDistance", f64::from(scene.placement.distance)),
            ("TargetBearing", f64::from(scene.placement.bearing)),
            ("Distance", scene.distance()),
            ("TargetAngleFromSelf", scene.target_angle_from_self()),
            ("SelfAngleFromTarget", scene.self_angle_from_target()),
            ("PlayerAngle", f64::from(player)),
        ] {
            close(value, case[field].as_f64().unwrap());
        }
    }
}

#[test]
fn first_person_effect_ids_and_animation_names_match_the_viewer() {
    let data = fixture();
    for item in data["Ids"].as_array().unwrap() {
        let parsed = parse_ids(item["Text"].as_str().unwrap()).collect::<Vec<_>>();
        assert_eq!(item["Values"], serde_json::json!(parsed));
    }
    for item in data["Animations"].as_array().unwrap() {
        assert_eq!(super::time::animation_name(item["Id"].as_i64().unwrap()), item["Name"]);
    }
}

#[test]
fn team_role_uses_scene_time_and_handles_zero_length_cycles() {
    let mut cfg = sb_settings::Settings::default().lua_editor;
    assert_eq!(Role::at(&cfg, 12.).id, Some(0));
    cfg.LuaEditor_Team_Role_Mode = 1;
    assert_eq!(Role::at(&cfg, 7.5).changes_in, Some(0.5));
    assert_eq!(Role::at(&cfg, 8.).id, Some(1));
    assert_eq!(Role::at(&cfg, 14.).id, Some(0));
    cfg.LuaEditor_Team_Attack_Time = -2.;
    cfg.LuaEditor_Team_Surround_Time = 0.;
    assert_eq!(Role::at(&cfg, 14.).changes_in, None);
    cfg.LuaEditor_Team_Role_Mode = 2;
    assert_eq!(Role::at(&cfg, 14.).id, None);
}

#[derive(Default)]
struct TestActor {
    pose: Pose,
    played: Vec<(i64, bool)>,
    ended: bool,
    turn: f32,
}
impl Motion for TestActor {
    fn pose(&self) -> Pose {
        self.pose
    }
    fn locomotion(&self) -> Locomotion {
        Locomotion::new(&Default::default(), "c1000", |id| id < 1000)
    }
    fn carry(&mut self) {}
    fn face(&mut self, point: Vector3) {
        self.pose.front = (point - self.pose.feet).normalize();
    }
    fn turn(&mut self, radians: f32) {
        self.turn += radians;
        self.pose.front = self.pose.front.transform_normal(&Matrix4x4::from_rotation_y(radians));
    }
    fn play(&mut self, clip: i64, looping: bool) -> bool {
        self.ended = false;
        self.played.push((clip, looping));
        clip != 9999 && !(602..=605).contains(&clip)
    }
    fn ended(&self) -> bool {
        self.ended
    }
}

fn frame<'a>(actor: &'a mut TestActor, sim: &'a mut LuaSimulation, point: Vector3) -> Frame<'a> {
    Frame { actor, simulation: sim, point, velocity: Some(60.) }
}

#[test]
fn plays_approach_and_attack_without_losing_unsupported_steps_or_holding_finished_waits() {
    use LuaStepKind::*;
    let mut actor = TestActor::default();
    let mut sim = LuaSimulation::default();
    let mut player = Player::default();
    let point = Vector3::UNIT_Z * 3.;
    let steps = vec![
        LuaActStep { kind: Other, ..Default::default() },
        LuaActStep { kind: Approach, walk: true, distance: 1., life: 5., ..Default::default() },
        LuaActStep { kind: Clip, goal: "missing".into(), animation: 9999, ..Default::default() },
        LuaActStep { kind: Clip, animation: 3015, ..Default::default() },
        LuaActStep { kind: Wait, life: 0.25, ..Default::default() },
    ];
    player.play(&mut frame(&mut actor, &mut sim, point), steps);
    assert_eq!(actor.played, [(200, false)]);
    actor.pose.feet = Vector3::UNIT_Z * 2.;
    player.update(&mut frame(&mut actor, &mut sim, point), ClipTurn::Pending, 0.1);
    assert_eq!(player.skipped, [("missing".to_owned(), 9999)]);
    assert_eq!(actor.played.last(), Some(&(3015, false)));
    actor.ended = true;
    player.update(&mut frame(&mut actor, &mut sim, point), ClipTurn::Pending, 0.1);
    assert_eq!(player.current().unwrap().kind, Wait);
    player.update(&mut frame(&mut actor, &mut sim, point), ClipTurn::Pending, 0.5);
    assert_eq!(player.current().unwrap().kind, Wait);
    player.update(&mut frame(&mut actor, &mut sim, point), ClipTurn::Pending, 0.1);
    assert!(player.current().is_none());
    assert_eq!(actor.played.last(), Some(&(0, true)));
}

#[test]
fn clip_turn_obeys_window_speed_and_the_negative_npc_marker() {
    let mut actor = TestActor::default();
    let mut sim = LuaSimulation::default();
    let mut player = Player::default();
    let p = Vector3::UNIT_X;
    player.play(&mut frame(&mut actor, &mut sim, p), vec![LuaActStep { animation: 3000, ..Default::default() }]);
    for (rule, degrees) in [
        (ClipTurn::Pending, 0.),
        (ClipTurn::Events(None), 0.),
        (ClipTurn::Events(Some(30.)), 15.),
        (ClipTurn::Events(Some(-1.)), 45.),
        (ClipTurn::Events(Some(0.)), 45.),
    ] {
        player.update(&mut frame(&mut actor, &mut sim, p), rule, 0.5);
        close(f64::from(actor.turn.to_degrees()), degrees);
    }
}

#[test]
fn absent_turn_clip_rotates_in_place_until_aligned_without_a_snap() {
    let mut actor = TestActor::default();
    let mut sim = LuaSimulation::default();
    let mut player = Player::default();
    let p = Vector3::UNIT_X;
    player.play(
        &mut frame(&mut actor, &mut sim, p),
        vec![LuaActStep { kind: LuaStepKind::Turn, life: 3., angle: 0., ..Default::default() }],
    );
    assert_eq!(actor.played, [(602, false), (0, true)]);
    for expected in [30., 60., 90.] {
        player.update(&mut frame(&mut actor, &mut sim, p), ClipTurn::Pending, 0.5);
        close(f64::from(actor.turn.to_degrees()), expected);
    }
    assert!(player.current().is_none());
}
