//! What only the older formats have, in definitions made by hand as their builder makes them.

use crate::lines;
use crate::play::Player;
use indexmap::IndexMap;
use sb_fxmodel::fx_runtime::*;
use sb_io::{Vector3, Vector4};
use std::sync::Arc;

pub fn value(value: f32) -> Option<FxValue> {
    Some(FxValue::constant(&[value]))
}

pub fn appearance(name: &str, content: FxAppearance) -> FxAppearanceDef {
    FxAppearanceDef { source: None, name: name.to_owned(), is_particle: true, content }
}

pub fn particles(interval: f32, duration: f32) -> FxConfigDef {
    let sprite = FxBillboardDef { kind: FxBillboardKind::PointSprite, size: value(2.0), ..Default::default() };
    FxConfigDef {
        emitter: FxEmitterKind::Periodic,
        interval: value(interval),
        particle_duration: value(duration),
        appearances: vec![appearance("Sprite", FxAppearance::Billboard(Box::new(sprite)))],
        ..Default::default()
    }
}

pub fn basic(config: FxConfigDef) -> FxNodeDef {
    FxNodeDef { kind: FxNodeKind::Basic, configs: vec![config], ..Default::default() }
}

pub fn effect(id: i32, states: FxStateLogic, children: Vec<FxNodeDef>) -> Arc<FxEffectDef> {
    let children = children.into_iter().map(Arc::new).collect();
    let root = Arc::new(FxNodeDef { kind: FxNodeKind::Root, children, ..Default::default() });
    Arc::new(FxEffectDef { id, states, root, untyped_actions: 0, unmapped: IndexMap::new() })
}

fn compare(comparison: FxComparison, left: FxCondition, right: f64) -> FxCondition {
    FxCondition::Compare(comparison, Box::new([left, FxCondition::Constant(right)]))
}

fn exit(target_state: i32, condition: FxCondition) -> FxStateExit {
    FxStateExit { target_state, condition }
}

/// An effect with others in it. It ends after them.
fn parts() -> Arc<FxEffectDef> {
    let part = |emission_time, end| {
        let config = FxConfigDef { emission_time: value(emission_time), duration: value(2.0), ..particles(0.1, 0.25) };
        let has_ended = compare(FxComparison::GreaterOrEqual, FxCondition::StateTime, end);
        let states = vec![FxStateExits { ends: false, exits: vec![exit(-1, has_ended)] }];
        let part = effect(7, FxStateLogic::Exits(states), vec![basic(config)]);
        FxNodeDef { kind: FxNodeKind::Proxy, proxy: Some(FxProxyTarget::Inline(part)), ..Default::default() }
    };
    let timed = basic(FxConfigDef { duration: value(0.5), ..particles(0.2, 0.3) });
    effect(6, FxStateLogic::UntilChildrenEnd, vec![part(0.35, 0.6f32.into()), part(-1.0, 0.9f32.into()), timed])
}

fn states() -> Arc<FxEffectDef> {
    let first = [
        compare(FxComparison::Greater, FxCondition::StateTime, 0.25),
        compare(FxComparison::Less, FxCondition::EffectTime, 100.0),
        compare(FxComparison::GreaterOrEqual, FxCondition::External(3), 2.0),
    ];
    let [is_late, is_early, is_set] = first;
    let is_next = FxCondition::And(Box::new([is_late, FxCondition::And(Box::new([is_early, is_set]))]));
    let is_far = compare(FxComparison::Greater, FxCondition::DistanceFromCamera, 50.0);
    let states = vec![
        FxStateExits { ends: false, exits: vec![exit(1, is_next), exit(0, FxCondition::Constant(1.0))] },
        FxStateExits { ends: false, exits: vec![exit(-1, FxCondition::EmittersStopped), exit(2, is_far)] },
        FxStateExits { ends: true, exits: Vec::new() },
    ];
    let last = FxConfigDef { total_emissions: value(5.0), offset: Vector3::new(0.0, 1.0, 0.0), ..particles(0.1, 0.2) };
    let node = FxNodeDef {
        kind: FxNodeKind::Basic,
        configs: vec![particles(0.3, 0.2), last],
        state_map: Some(vec![0, 1]),
        ..Default::default()
    };
    effect(5, FxStateLogic::Exits(states), vec![node])
}

/// GPU particles that start with any rotation in a range, as in BB, and models.
fn models() -> Arc<FxEffectDef> {
    let gpu = FxGpuParticleDef {
        per_emission: 2,
        interval_min: 0.1,
        interval_max: 0.2,
        duration: 0.6,
        rotation: FxGpuRotation::Range { rotation: (-20.0, 90.0), speed: (5.0, 50.0) },
        speed: Vector3::new(1.0, 2.0, 3.0),
        emitter_size: Vector3::new(1.0, 1.0, 2.0),
        gravity: value(2.0),
        ..Default::default()
    };
    let model = |i| FxModelDef {
        kind: FxModelKind::Older,
        model: 3,
        orientation: if i == 3 { 7 } else { i },
        size: [None, value(2.0), None],
        scale_variation: [1.0, 1.0, 0.5],
        ..Default::default()
    };
    let models = (0..6).map(|i| appearance("Model", FxAppearance::Model(Box::new(model(i)))));
    let gpu = appearance("Gpu", FxAppearance::GpuParticles(Arc::new(gpu)));
    let config = FxConfigDef {
        appearances: std::iter::once(gpu).chain(models).collect(),
        particle_move: FxMoveKind::Speed,
        particle_move_speed: value(2.0),
        ..particles(0.2, 0.5)
    };
    effect(4, FxStateLogic::Exits(Vec::new()), vec![basic(config)])
}

/// Nodes whose values are missing: in the first six nearly all, in the others those that change another.
fn missing() -> Arc<FxEffectDef> {
    effect(3, FxStateLogic::Exits(Vec::new()), (0..12).map(|i| basic(missing_values(i))).collect())
}

fn missing_values(i: usize) -> FxConfigDef {
    let of = |x| value(x).filter(|_| i >= 6);
    let spin = || {
        let speeds = [(of(50.0), None), (None, value(2.0)), (of(-20.0), None)];
        speeds.map(|(speed, multiplier)| FxAxisSpeed { speed, multiplier })
    };
    let even_spin = || if i.is_multiple_of(2) { spin() } else { Default::default() };
    let emitters = [FxEmitterKind::OneTime, FxEmitterKind::Periodic, FxEmitterKind::EqualDistance];
    let shapes = [
        FxShapeKind::Point,
        FxShapeKind::Disk,
        FxShapeKind::Rectangle,
        FxShapeKind::Sphere,
        FxShapeKind::Box,
        FxShapeKind::Cylinder,
    ];
    let spreads = [FxSpreadKind::None, FxSpreadKind::Circular, FxSpreadKind::Elliptical, FxSpreadKind::Rectangular];
    let moves = [FxMoveKind::None, FxMoveKind::Speed, FxMoveKind::Acceleration];
    let terminations = [FxTerminationKind::Simulate, FxTerminationKind::Fade, FxTerminationKind::Instant];
    FxConfigDef {
        emitter: emitters[i % 3],
        shape: shapes[i % 6],
        spread: spreads[i % 4],
        node_move: moves[i % 3],
        node_spin: even_spin(),
        particle_move: moves[(i + 1) % 3],
        node_force_move: moves[i / 2 % 3],
        particle_force_move: moves[i / 2 % 3],
        termination: terminations[i / 3 % 3],
        particle_attachment: (i % 2) as i32,
        node_speed_z: of(1.5),
        node_acceleration_z: of(2.0),
        particle_speed: of(1.0),
        particle_move_speed: of(3.0),
        particle_acceleration: of(2.0),
        node_force_value: of(1.5),
        particle_force_value: of(0.7),
        shape_radius: of(2.0),
        shape_size_x: of(1.0),
        shape_size_y: of(3.0),
        offset: Vector3::new(i as f32, 0.0, 0.0),
        appearances: missing_looks(i, spin(), even_spin()),
        ..Default::default()
    }
}

fn missing_looks(i: usize, spin: [FxAxisSpeed; 3], even_spin: [FxAxisSpeed; 3]) -> Vec<FxAppearanceDef> {
    let of = |x| value(x).filter(|_| i >= 6);
    let is_second = i >= 6;
    let kinds = [
        FxBillboardKind::PointSprite,
        FxBillboardKind::BillboardEx,
        FxBillboardKind::MultiTexture,
        FxBillboardKind::Distortion,
        FxBillboardKind::RadialBlur,
    ];
    let billboard = FxBillboardDef { kind: kinds[i % 5], angular_speed: even_spin, ..Default::default() };
    let mut looks = vec![FxAppearance::Billboard(billboard.into())];
    looks.extend(match i % 6 {
        0 => vec![FxAppearance::Tracer(Box::default())],
        1 => vec![FxAppearance::Line(FxLineDef { is_quad: is_second, ..Default::default() }.into())],
        2 => {
            let (speed_u, speed_v) = (of(1.0), of(2.0));
            let kind = FxModelKind::Older;
            vec![FxAppearance::Model(
                FxModelDef { kind, angular_speed: spin, speed_u, speed_v, ..Default::default() }.into(),
            )]
        }
        3 => vec![FxAppearance::Light(FxLightDef { is_spot: is_second, ..Default::default() }.into())],
        4 => {
            let layer = FxLensFlareLayer {
                texture: 1,
                count: 1,
                width: None,
                height: None,
                color: None,
                color_multiplier: Vector4::ONE,
                uniform_scale: false,
                scale_variation_x: 1.0,
                scale_variation_y: 1.0,
                reflection: 0,
                offset: 0.0,
                offset_variation: 1.0,
                attenuation_radius: -1.0,
            };
            let flare = FxLensFlareDef { layers: [None, Some(layer), None, None], ..Default::default() };
            vec![FxAppearance::LensFlare(flare.into()), FxAppearance::LightShaft(Box::default())]
        }
        _ => {
            let gpu = FxGpuParticleDef { is_spark: is_second, random_turns: is_second, ..Default::default() };
            vec![FxAppearance::GpuParticles(gpu.into())]
        }
    });
    let forces = [FxForceKind::Wind, FxForceKind::Gravity, FxForceKind::Turbulence];
    looks.extend(forces.get(i).map(|&kind| FxAppearance::Force(FxForceDef { kind, ..Default::default() }.into())));
    looks.into_iter().map(|look| appearance("", look)).collect()
}

#[test]
fn definitions_of_the_older_formats_run_the_same() {
    for run in lines("older.json") {
        let name = run["effect"].as_str().unwrap();
        let def = match name {
            "parts" => parts(),
            "states" => states(),
            "missing" => missing(),
            _ => models(),
        };
        let mut player = Player::of_def(def, run["seed"].as_u64().unwrap() as u32);
        let differences = player.play(&run["operations"]);
        assert!(differences.is_empty(), "{name}:\n{}", differences.join("\n"));
    }
}

/// The state after some seconds, or None if it has ended.
fn state_after(states: Vec<FxStateExits>, seconds: f32, host: &mut dyn FxHost) -> Option<i32> {
    let mut context = FxRuntimeContext::default();
    context.camera_position = Vector3::new(3.0, 4.0, 0.0);
    let children = vec![basic(FxConfigDef { duration: value(0.5), ..particles(0.1, 0.1) })];
    let mut instance = FxEffectInstance::new(effect(1, FxStateLogic::Exits(states), children), 1, &mut context);
    for _ in 0..(seconds * 10.0) as i32 {
        instance.update(0.1, &mut context, host);
    }
    (!instance.is_terminated()).then_some(instance.state())
}

#[test]
fn conditions_hold_when_they_should() {
    use FxCondition::*;
    struct SameAsId;
    impl FxHost for SameAsId {
        fn external(&self, id: i32) -> f32 {
            id as f32
        }
    }
    let holds = |condition: FxCondition, seconds: f32| {
        let states = vec![FxStateExits { ends: false, exits: vec![exit(1, condition)] }, FxStateExits::default()];
        state_after(states, seconds, &mut SameAsId) == Some(1)
    };
    let both = |a: f64, b: f64| Box::new([Constant(a), Constant(b)]);
    for (condition, expected) in [
        (Constant(0.0), false),
        (Constant(-0.5), true),
        (Constant(f64::NAN), true),
        (External(0), false),
        (External(-7), true),
        (Not(Box::new(Constant(2.0))), false),
        (Not(Box::new(Constant(0.0))), true),
        (And(both(1.0, 0.0)), false),
        (And(both(1.0, 2.0)), true),
        (Or(both(1.0, 0.0)), true),
        (Or(both(0.0, 0.0)), false),
        (compare(FxComparison::Equal, DistanceFromCamera, 5.0), true),
        (compare(FxComparison::NotEqual, DistanceFromCamera, 5.0), false),
        (compare(FxComparison::LessOrEqual, DistanceFromCamera, 5.0), true),
        (compare(FxComparison::Less, DistanceFromCamera, 5.0), false),
        (compare(FxComparison::NotEqual, Constant(f64::NAN), f64::NAN), true),
        (compare(FxComparison::GreaterOrEqual, Constant(f64::NAN), f64::NAN), false),
    ] {
        assert_eq!(holds(condition.clone(), 0.2), expected, "{condition:?}");
    }
    // The child is there before it is made, and for half a second
    let no_child = Not(Box::new(ChildExists));
    assert!(holds(ChildExists, 0.1) && !holds(EmittersStopped, 0.1));
    assert!(!holds(EmittersStopped, 0.4) && holds(EmittersStopped, 1.0));
    assert!(!holds(no_child.clone(), 0.4) && holds(no_child, 1.0));

    let symbols = ["==", "!=", "<", "<=", ">", ">=", "=", ""].map(FxComparison::from_symbol);
    assert_eq!(symbols.iter().flatten().count(), 6);
    assert_eq!(symbols[3], Some(FxComparison::LessOrEqual));
}

#[test]
fn an_exit_to_a_state_that_is_not_there_stays_in_it() {
    let exits = |target| vec![FxStateExits { ends: false, exits: vec![exit(target, FxCondition::Constant(1.0))] }];
    assert_eq!(state_after(exits(70), 1.0, &mut ()), Some(70));
    assert_eq!(state_after(exits(i32::MIN), 1.0, &mut ()), None);
    assert_eq!(state_after(Vec::new(), 1.0, &mut ()), Some(0));
}
