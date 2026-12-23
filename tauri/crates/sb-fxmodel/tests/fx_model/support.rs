//! What the tests of every format need: random choices that are the same in the C# generator, and hashes of texts.

#![allow(dead_code)] // Not every test file uses all of it

use sb_fx::fxr3::{FxrCurve, FxrGame, FxrKeyframe, FxrPropertyFunction as Function, FxrSchema, FxrValueType};
use sb_fxmodel::fx_model::{curves, FxContent, FxEffect, ItemId, ValuePath};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

pub fn fixture(name: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fx_model").join(name);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// The words of each line.
pub fn rows(name: &str) -> Vec<Vec<String>> {
    fixture(name).lines().map(|line| line.split(' ').map(String::from).collect()).collect()
}

pub fn schema_text(name: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../src/Smithbox.Data/Assets/FXR").join(name);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

pub fn fxr_schema() -> Arc<FxrSchema> {
    static SCHEMA: OnceLock<Arc<FxrSchema>> = OnceLock::new();
    Arc::clone(SCHEMA.get_or_init(|| Arc::new(FxrSchema::parse(&schema_text("fxr_schema.json")).unwrap())))
}

/// FNV-1a.
pub fn hash(data: &[u8]) -> String {
    format!("{:08x}", data.iter().fold(2166136261u32, |hash, &b| (hash ^ u32::from(b)).wrapping_mul(16777619)))
}

/// Compares a text with the hash that C# has of it. If it isn't the same, it is written to a file, to be compared with
/// the one that the generator writes with FX_MODEL_TEXTS.
pub fn check(label: &str, expected: &str, lines: &[String]) {
    let text = lines.join("\n");
    if hash(text.as_bytes()) != expected {
        let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("{label}.txt"));
        std::fs::write(&path, text).unwrap();
        panic!("{label} differs: see {}", path.display());
    }
}

/// SplitMix64, as in the generator.
pub struct Rng(pub u64);

impl Rng {
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E3779B97F4A7C15);
        let mut z = self.0;
        z = (z ^ z >> 30).wrapping_mul(0xBF58476D1CE4E5B9);
        z = (z ^ z >> 27).wrapping_mul(0x94D049BB133111EB);
        z ^ z >> 31
    }

    pub fn below(&mut self, count: usize) -> usize {
        (self.next() >> 33) as usize % count
    }
}

pub fn float(rng: &mut Rng) -> f32 {
    match rng.below(8) {
        0 => 0.0,
        1 => 1.0,
        _ => (rng.below(20001) as i32 - 10000) as f32 / 128.0,
    }
}

pub fn floats(rng: &mut Rng, count: usize) -> Vec<f32> {
    (0..count).map(|_| float(rng)).collect()
}

fn keyframes(rng: &mut Rng, components: usize, has_tangents: bool) -> Vec<FxrKeyframe> {
    let mut position = 0.0;
    let mut keyframes = Vec::new();
    for _ in 0..rng.below(4) + 1 {
        keyframes.push(FxrKeyframe {
            position,
            value: floats(rng, components),
            r#in: has_tangents.then(|| floats(rng, components)),
            out: has_tangents.then(|| floats(rng, components)),
        });
        position += rng.below(1000) as f32 / 300.0;
    }
    keyframes
}

pub fn random_curve(rng: &mut Rng, function: Function, value_type: FxrValueType) -> FxrCurve {
    let components = value_type.components();
    let mut curve = FxrCurve { function, value_type, ..FxrCurve::default() };
    match function {
        Function::Zero => curve.constant = Some(vec![0.0; components]),
        Function::One => curve.constant = Some(vec![1.0; components]),
        Function::Constant => curve.constant = Some(floats(rng, components)),
        Function::ComponentHermite => {
            curve.r#loop = rng.below(4) == 0;
            curve.component_keyframes = Some((0..components).map(|_| keyframes(rng, 1, true)).collect());
            curve.duration = curve.sequence_duration() + rng.below(2) as f32;
        }
        _ => {
            curve.r#loop = rng.below(4) == 0;
            curve.keyframes = keyframes(rng, components, matches!(function, Function::Bezier | Function::Hermite));
        }
    }
    curve
}

pub fn value_type(number: usize) -> FxrValueType {
    FxrValueType::from_bits(number as u16)
}

/// Changes one number of a curve.
pub fn tweak(rng: &mut Rng, curve: &mut FxrCurve) {
    let keys = if let Some(components) = &mut curve.component_keyframes {
        let component = rng.below(components.len());
        &mut components[component]
    } else if let Some(constant) = &mut curve.constant {
        let component = rng.below(constant.len());
        constant[component] = float(rng);
        return curves::normalize(curve);
    } else {
        &mut curve.keyframes
    };
    if keys.is_empty() {
        return;
    }
    let index = rng.below(keys.len());
    let key = &mut keys[index];
    let list = match rng.below(4) {
        0 => None,
        1 => Some(&mut key.value),
        2 => key.r#in.as_mut(),
        _ => key.out.as_mut(),
    };
    match list {
        None => key.position += 0.25,
        Some(list) => {
            let index = rng.below(list.len());
            list[index] = float(rng);
        }
    }
}

fn number(rng: &mut Rng) -> f64 {
    match rng.below(20) {
        0 => 0.0,
        1 => 1.0,
        2 => 0.5,
        3 => 1.5,
        4 => -2.5,
        5 => 3e9,
        6 => -1e20,
        7 => f64::from_bits(0x7FF8000000000000),
        8 => -0.0,
        _ => (rng.below(2000001) as i32 - 1000000) as f64 / 1000.0,
    }
}

fn edited_curve(rng: &mut Rng, old: &FxrCurve, game: FxrGame) -> FxrCurve {
    let mut curve = old.clone();
    match rng.below(6) {
        0 => curve,
        1 | 2 => {
            tweak(rng, &mut curve);
            curve
        }
        3 => {
            if let Some(min) = &mut curve.min {
                min[0] = float(rng);
            }
            curve
        }
        _ => {
            let mut functions = vec![Function::Zero, Function::One];
            functions.extend(curves::functions(game));
            let function = functions[rng.below(functions.len())];
            let r#type = if rng.below(6) == 0 { value_type(rng.below(4)) } else { old.value_type };
            random_curve(rng, function, r#type)
        }
    }
}

/// Changes a value of an action at random. Gives a letter for what it did, or `-` if it failed.
pub fn edit(rng: &mut Rng, effect: &mut FxEffect, action: ItemId, index: usize, game: FxrGame) -> char {
    let path = ValuePath::from(index);
    let (result, letter) = match effect.value(action, path).unwrap().content {
        FxContent::Curve(old) => {
            let curve = edited_curve(rng, &old.curve, game);
            (effect.set_curve(action, path, &curve), 'c')
        }
        FxContent::List(list) => {
            let mut list = list.unwrap_or_default();
            if rng.below(4) != 0 {
                let index = rng.below(list.len() + 1);
                list.insert(index, rng.below(1000) as i32 - 1);
            }
            (effect.set_list(action, path, &list), 'l')
        }
        FxContent::Numbers(mut numbers) => {
            for value in &mut numbers {
                if rng.below(3) != 0 {
                    *value = number(rng);
                }
            }
            (effect.set_numbers(action, path, &numbers), 'n')
        }
        _ => return '-',
    };
    if result.is_ok() {
        letter
    } else {
        '-'
    }
}

/// The number of values of an action.
pub fn count(effect: &FxEffect, action: ItemId) -> usize {
    effect.values(action).unwrap().len()
}
