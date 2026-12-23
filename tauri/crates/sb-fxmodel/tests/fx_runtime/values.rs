//! Random numbers, noise, values and shapes, exactly where C# only adds and multiplies.

use crate::snapshot::{is_close, number, Row};
use crate::{lines, EFFECTS};
use sb_fxmodel::fx_runtime::*;
use sb_io::numerics::Matrix4x4;
use sb_io::Vector3;
use serde_json::Value;
use std::collections::HashSet;
use std::sync::Arc;

struct HalfOfId;

impl FxHost for HalfOfId {
    fn external(&self, id: i32) -> f32 {
        id as f32 * 0.5
    }
}

/// The bits of a number, which are the same for each NaN.
fn hex(value: f32) -> String {
    if value.is_nan() {
        "NaN".to_owned()
    } else {
        format!("{:08X}", value.to_bits())
    }
}

fn float(value: &Value) -> f32 {
    match value.as_str().unwrap() {
        "NaN" => f32::NAN,
        bits => f32::from_bits(u32::from_str_radix(bits, 16).unwrap()),
    }
}

fn uint(value: &Value) -> u32 {
    value.as_u64().unwrap() as u32
}

#[test]
fn numbers_are_exact() {
    let lines = lines("numbers.json");
    for line in &lines {
        if line["random"].is_u64() {
            let mut random = [(); 3].map(|()| FxRandom::new(uint(&line["random"])));
            for i in 0..6 {
                assert_eq!(line["words"][i], random[0].next_u32());
                assert_eq!(line["units"][i], hex(random[1].unit()));
                assert_eq!(line["signed"][i], hex(random[2].signed()));
            }
        } else if line["hash"].is_array() {
            let [a, b, hashed] = [0, 1, 2].map(|i| uint(&line["hash"][i]));
            assert_eq!(hash(a), hashed);
            assert_eq!(line["values"][0], hex(hash_unit(a, b)), "{line}");
            assert_eq!(line["values"][1], hex(hash_signed(a, b)), "{line}");
        } else if line["noise"].is_array() {
            let [x, y, z] = [0, 1, 2].map(|i| float(&line["noise"][i]));
            assert_eq!(line["value"], hex(noise(Vector3::new(x, y, z))), "{line}");
        } else if line["force"].is_array() {
            compare_force(line);
        } else {
            let [min, max, time] = [0, 1, 2].map(|i| float(&line["wander"][i]));
            assert_eq!(line["value"], hex(wander(min, max, time, uint(&line["seed"]))), "{line}");
        }
    }
    assert!(lines.len() > 100);
}

/// A field of a wind, a force and another wind that is always there, at some places.
fn compare_force(line: &Value) {
    let numbers: Vec<_> = line["force"].as_array().unwrap().iter().map(|v| number(v) as f32).collect();
    let vector = |i: usize| Vector3::new(numbers[i], numbers[i + 1], numbers[i + 2]);
    let kinds = [FxForceKind::Wind, FxForceKind::Gravity, FxForceKind::Turbulence, FxForceKind::Cancel];
    let shape = match numbers[1] as i32 {
        0 => FxForceShape::Boundless,
        1 => FxForceShape::Sphere { radius: numbers[2] },
        2 => FxForceShape::Box { size: vector(3) },
        3 => FxForceShape::Cylinder { height: numbers[6], radius: numbers[7] },
        _ => FxForceShape::SquarePrism { height: numbers[8], apothem: numbers[9] },
    };
    let def = FxForceDef {
        kind: kinds[numbers[0] as usize],
        shape,
        force: None,
        force_multiplier: 1.0,
        random_min: 1.0,
        random_max: 1.0,
        noise_offset: [const { None }; 3],
        noise_scale: numbers[10],
        soft_radius: Some(numbers[11]).filter(|&radius| radius >= 0.0),
    };
    let [x, y, z, position] = [19, 22, 25, 28].map(vector);
    let world = Matrix4x4::from_rows([x.extend(0.0), y.extend(0.0), z.extend(0.0), position.extend(1.0)]);
    let volume = |def, strength| FxForceVolume {
        def: Arc::new(def),
        world,
        inverse: world.invert().unwrap(),
        strength,
        noise_offset: vector(13),
    };
    let other = FxForceDef { kind: FxForceKind::Wind, shape: FxForceShape::Boundless, ..def.clone() };
    let volumes = vec![volume(other, 1.0), volume(def, numbers[12])];
    // A small scale makes the errors of the position large
    let tolerance = 5e-6 / f64::from(numbers[10].clamp(1e-3, 1.0));
    let field = FxForceField { volumes, wind: vector(16), use_volumes: true };
    for place in line["places"].as_array().unwrap() {
        let [x, y, z] = [0, 1, 2].map(|i| number(&place[i]) as f32);
        let actual = Row::default().vector(field.at(Vector3::new(x, y, z))).0;
        for (i, &actual) in actual.iter().enumerate() {
            let expected = number(&place[i + 3]);
            let is_close = is_close(expected, actual.into(), 1.0, tolerance);
            assert!(is_close, "{expected} expected, but {actual}, at {place}: {line}");
        }
    }
}

#[test]
fn values_are_exact() {
    let host = &HalfOfId;
    let contexts = [
        (0.0, 0.0, 0.0, 1),
        (0.1, 0.3, 0.2, 77),
        (1.0, 1.1, 0.5, u32::MAX),
        (2.0, 2.5, 5.0, 12_345_678),
        (3.0, 1e9, 6.0, 0),
        (f32::NAN, f32::NAN, f32::NAN, 5),
    ];
    let contexts = contexts.map(|(active_time, particle_age, emission_time, seed)| FxEvalContext {
        active_time,
        particle_age,
        emission_time,
        seed,
        host: Some(host),
    });
    let mut count = 0;
    for line in lines("values.json") {
        let node = Arc::clone(&EFFECTS[line["effect"].as_str().unwrap()].def.root.children[0]);
        let appearance = &node.configs[0].appearances[line["action"].as_u64().unwrap() as usize];
        let FxAppearance::Billboard(def) = &appearance.content else { panic!("{line}") };
        let value = value_of(def, line["name"].as_str().unwrap()).as_ref();
        let Some(expected) = line["bits"].as_array() else {
            assert!(value.is_none(), "{line}");
            continue;
        };
        let value = value.unwrap_or_else(|| panic!("no value: {line}"));
        assert_eq!(line["argument"], format!("{:?}", value.argument()), "{line}");
        assert_eq!(line["constant"], i32::from(value.is_constant()), "{line}");
        for (expected, context) in expected.iter().zip(&contexts) {
            let actual: Vec<_> = value.evaluate(context)[..value.components()].iter().map(|&v| hex(v)).collect();
            assert_eq!(*expected, serde_json::json!(actual), "{line}");
        }
        count += 1;
    }
    assert!(count > 100);
}

fn value_of<'a>(def: &'a FxBillboardDef, name: &str) -> &'a Option<FxValue> {
    match name {
        "width" => &def.width,
        "offsetX" => &def.offset[0],
        "color1" => &def.color1,
        "rotationX" => &def.rotation[0],
        "rotationZ" => &def.rotation[2],
        "alphaMultiplier" => &def.alpha_multiplier,
        "angularSpeedY" => &def.angular_speed[1].speed,
        "frameIndex" => &def.frame_index,
        other => panic!("{other}"),
    }
}

/// Where each particle starts and which way, for every shape, spread and direction.
#[test]
fn particles_are_emitted_in_the_same_places() {
    let lines = lines("shapes.json");
    let names: HashSet<_> = lines.iter().map(|line| line["effect"].as_str().unwrap()).collect();
    for name in names {
        let mut context = FxRuntimeContext::default();
        let mut effect = FxEffectInstance::new(Arc::clone(&EFFECTS[name].def), 9, &mut context);
        effect.update(1.0 / 30.0, &mut context, &mut ());
        let mut expected = lines.iter().filter(|line| line["effect"] == name);
        for (i, particle) in effect.nodes().flat_map(|node| node.particles()).enumerate() {
            let expected = expected.next().unwrap();
            assert_eq!(expected["seed"], particle.seed, "{name}, particle {i}");
            let actual = Row::default().vector(particle.position).vector(particle.direction).0;
            for (expected, &actual) in expected["values"].as_array().unwrap().iter().zip(&actual) {
                let (expected, actual) = (number(expected), f64::from(actual));
                let is_close = is_close(expected, actual, expected.abs(), 1e-6);
                assert!(is_close, "{name}, particle {i}: {expected} expected, but {actual}");
            }
        }
        assert!(expected.next().is_none());
    }
}

#[test]
fn particles_fade_with_the_distance() {
    let distances = FxViewDistances { min_fade: 3.0, min: 1.0, max_fade: 10.0, max: 20.0, ..Default::default() };
    let fades = [0.5, 1.0, 2.0, 3.0, 10.0, 15.0, 20.0, 30.0].map(|distance| distances.fade(distance));
    assert_eq!(fades, [0.0, 0.0, 0.5, 1.0, 1.0, 0.5, 0.0, 0.0]);
    assert_eq!(FxViewDistances::default().fade(1e9), 1.0);

    let thresholds = FxViewDistances { min_threshold: 2.0, max_threshold: 4.0, ..Default::default() };
    assert_eq!([1.9, 2.0, 4.0, 4.1].map(|distance| thresholds.fade(distance)), [0.0, 1.0, 1.0, 0.0]);
}
