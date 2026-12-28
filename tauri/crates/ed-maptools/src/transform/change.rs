use super::*;
use sb_maps::query_core::Random;
use sb_settings::settings::GizmosOrigin;

#[derive(Deserialize, TS)]
pub(super) struct Change {
    view: u32,
    action: Operation,
}

#[derive(Deserialize, TS)]
enum Operation {
    Translate { axis: Axis, negative: bool },
    Rotate { axis: Axis, negative: bool },
    Fixed,
    Zero,
    Scramble,
    Pull,
}

#[derive(Clone, Copy, Deserialize, TS)]
enum Axis {
    X,
    Y,
    Z,
}

impl Axis {
    fn unit(self) -> Vector3 {
        match self {
            Self::X => Vector3::UNIT_X,
            Self::Y => Vector3::UNIT_Y,
            Self::Z => Vector3::UNIT_Z,
        }
    }
}

fn increment(index: i32, amounts: [f32; 5], negative: bool) -> f32 {
    let amount = amounts.get(index as usize).copied().unwrap_or(amounts[0]);
    if negative {
        -amount
    } else {
        amount
    }
}

pub(super) fn apply(p: &mut Project, request: Change) -> Result<bool> {
    p.take_back()?;
    let selection = Selection::read(p, request.view)?;
    let mut targets = selection.placed(p)?;
    let settings = p.shared.get::<Settings>();
    let cfg = &settings.map_editor;
    let name = match request.action {
        Operation::Translate { axis, negative } => {
            let step = increment(
                cfg.MapEditor_Selection_Position_IncrementType,
                [
                    cfg.MapEditor_Selection_Position_Increment_0,
                    cfg.MapEditor_Selection_Position_Increment_1,
                    cfg.MapEditor_Selection_Position_Increment_2,
                    cfg.MapEditor_Selection_Position_Increment_3,
                    cfg.MapEditor_Selection_Position_Increment_4,
                ],
                negative,
            );
            for (_, t) in &mut targets {
                t.position += axis.unit() * step;
            }
            "Translate selection"
        }
        Operation::Rotate { axis, negative } => {
            let step = increment(
                cfg.Toolbar_Rotate_IncrementType,
                [
                    cfg.Toolbar_Rotate_Increment_0,
                    cfg.Toolbar_Rotate_Increment_1,
                    cfg.Toolbar_Rotate_Increment_2,
                    cfg.Toolbar_Rotate_Increment_3,
                    cfg.Toolbar_Rotate_Increment_4,
                ],
                negative,
            );
            let delta = axis.unit() * ((std::f32::consts::PI / 180.0) * step);
            rotate(&mut targets, cfg.Toolbar_Rotate_HandleAsSingleObject, delta, None);
            "Rotate selection"
        }
        Operation::Fixed | Operation::Zero => {
            // Unlike the degree increments, C# stores and applies this value in radians.
            let fixed = cfg.Toolbar_Rotate_FixedAngle;
            let angles = if matches!(request.action, Operation::Zero) {
                Vector3::ZERO
            } else {
                Vector3::new(fixed.x, fixed.y, fixed.z)
            };
            let delta = angles - targets[0].1.euler();
            rotate(&mut targets, cfg.Toolbar_Rotate_HandleAsSingleObject, delta, Some(angles));
            "Set rotation"
        }
        Operation::Scramble => {
            let scramble = actions::Scramble::from_settings(&settings);
            let mut random = Random::new();
            for (_, t) in &mut targets {
                *t = scramble.apply(t, &mut random);
            }
            "Scramble selection"
        }
        Operation::Pull => {
            let center = settings.viewport.Viewport_Gizmo_Origin == GizmosOrigin::BoundingBox;
            let step = pull(p, request.view, &targets, center, cfg.Toolbar_Move_to_Camera_Offset)?;
            return run(p, step, "Move selection to camera");
        }
    };
    if targets.iter().any(|(_, t)| !finite(t.position) || !finite(t.euler()) || !finite(t.scale)) {
        return Err(AppError::invalid("Invalid transform"));
    }
    let step = actions::set_transforms(p, &targets, matches!(request.action, Operation::Scramble))?;
    run(p, step, name)
}

fn rotate(items: &mut [(u32, Transform)], together: bool, delta: Vector3, fixed: Option<Vector3>) {
    let sum = items.iter().fold(Vector3::ZERO, |v, (_, t)| v + t.position);
    let center = sum / items.len() as f32;
    for (_, t) in items {
        if together {
            for (axis, angle) in [(Axis::X, delta.x), (Axis::Y, delta.y), (Axis::Z, delta.z)] {
                if angle != 0.0 {
                    t.position = turn(t.position, center, axis.unit(), angle);
                }
            }
        }
        t.rotation = Transform::new(t.position, fixed.unwrap_or_else(|| t.euler() + delta)).rotation;
    }
}

// Keep Utils.RotateVectorAboutPoint's order of operations, including Math.Sin/Cos.
fn turn(point: Vector3, center: Vector3, axis: Vector3, angle: f32) -> Vector3 {
    let d = point - center;
    let tangent = axis.cross(d);
    let (sin, cos) = f64::from(angle).sin_cos();
    center + (d + tangent * sin as f32 + axis.cross(tangent) * (1.0 - cos as f32))
}

fn pull(p: &Project, view: u32, targets: &[(u32, Transform)], bounds: bool, offset: f32) -> Result<Option<MapStep>> {
    let camera = scene::stage(p, view)?.viewport.camera().transform;
    let world = camera.view_matrix().invert().ok_or_else(|| AppError::invalid("Invalid camera"))?;
    let point = camera.position + Vector3::new(world.m31, world.m32, world.m33).normalize() * offset;
    if !finite(point) {
        return Err(AppError::invalid("Invalid camera offset"));
    }
    let ids: Vec<_> = targets.iter().map(|t| t.0).collect();
    let center = if bounds {
        let maps = p.parts.get::<MapSession>()?;
        let drawn: std::collections::HashMap<_, _> = scene::object_models(p, view, &ids)?
            .into_iter()
            .filter_map(|m| m.bounds.map(|b| (m.object, b.center())))
            .collect();
        let mut total = Vector3::ZERO;
        for &id in &ids {
            total += match drawn.get(&id) {
                Some(&v) => v,
                None => Places::of(p, maps.map_of(id)?).root_local_transform(id)?.position,
            };
        }
        Some(total / ids.len() as f32)
    } else {
        None
    };
    actions::move_to_point(p, &ids, center, point)
}

#[test]
fn a_single_pivot_and_sequential_world_axes_match_csharp() {
    let fixture: serde_json::Value =
        serde_json::from_str(include_str!("../../tests/fixtures/transform/geometry.json")).unwrap();
    let vector = |v: &serde_json::Value| {
        let [x, y, z]: [f32; 3] = serde_json::from_value(v.clone()).unwrap();
        Vector3::new(x, y, z)
    };
    for turn in fixture["turns"].as_array().unwrap() {
        let delta = vector(&turn["angles"]);
        let a = Transform::new(Vector3::new(15., 0., 1.), Vector3::ZERO);
        let b = Transform::new(Vector3::new(1.5, -22., -12.), Vector3::new(0., 0.5, 0.));
        for fixed in [None, Some(delta)] {
            let mut items = [(7, a), (8, b)];
            rotate(&mut items, true, delta, fixed);
            for (i, (_, t)) in items.iter().enumerate() {
                let expected = vector(&turn["moved"][i]);
                assert!((t.position - expected).length() < 0.00001, "{:?} != {expected:?}", t.position);
            }
            assert_eq!(items[0].1.rotation == items[1].1.rotation, fixed.is_some());
            rotate(&mut items, false, -delta, None);
            assert!((items[0].1.position - vector(&turn["moved"][0])).length() < 0.00001);
        }
    }
}
