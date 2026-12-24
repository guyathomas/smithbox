//! What the tests of DLSE and FXR1 have in common.

#![allow(dead_code)] // Not every test file uses all of it

pub mod edit;
pub mod fields;
pub mod items;
pub mod text;
pub mod undo;

use crate::support::{hash, schema_text, Rng};
use crate::FOLDER;
use sb_fx::ffxdlse::{FfxGame, FfxSchema};
use sb_fx::fxr3::FxrCurve;
use sb_fxmodel::fx_model::{FxContent, FxEffect, ItemId, ValuePath};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

pub fn game(name: &str) -> FfxGame {
    FfxGame::from_name(name).unwrap()
}

pub fn schema() -> Arc<FfxSchema> {
    static SCHEMA: OnceLock<Arc<FfxSchema>> = OnceLock::new();
    Arc::clone(SCHEMA.get_or_init(|| Arc::new(FfxSchema::parse(&schema_text("ffx_schema.json")).unwrap())))
}

fn read(path: &Path) -> Vec<u8> {
    std::fs::read(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

pub fn fixture_bytes(name: &str) -> Vec<u8> {
    read(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(FOLDER).join(name))
}

pub fn fixture(name: &str) -> String {
    String::from_utf8(fixture_bytes(name)).unwrap()
}

/// The words of each line.
pub fn rows(name: &str) -> Vec<Vec<String>> {
    fixture(name).lines().map(|line| line.split(' ').map(String::from).collect()).collect()
}

/// Where the files of a format are in sb-fx.
pub fn sb_fx_folder(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../sb-fx/tests/fixtures").join(name)
}

pub fn sb_fx_file(folder: &str, name: &str) -> Vec<u8> {
    read(&sb_fx_folder(folder).join(format!("{name}.bin")))
}

pub fn bytes(effect: &FxEffect) -> String {
    hash(&effect.to_bytes().unwrap())
}

pub fn assert_is_fixture(lines: &[String], name: &str) {
    assert_eq!(lines.join("\n") + "\n", fixture(name), "{name}");
}

pub fn curve(effect: &FxEffect, action: ItemId, path: impl Into<ValuePath>) -> FxrCurve {
    let FxContent::Curve(content) = effect.value(action, path).unwrap().content else { panic!() };
    content.curve
}

pub fn numbers(effect: &FxEffect, action: ItemId, path: impl Into<ValuePath>) -> Vec<f64> {
    let FxContent::Numbers(numbers) = effect.value(action, path).unwrap().content else { panic!() };
    numbers
}

/// Small ones are common, since those are the numbers of the schema's actions.
pub fn int(rng: &mut Rng) -> i32 {
    match rng.below(8) {
        0 => 0,
        1 => i32::MAX,
        2 => i32::MIN,
        3 => -1,
        4 => rng.below(100000) as i32,
        _ => rng.below(100) as i32,
    }
}

/// Changes some bytes, and cuts some files.
pub fn damaged(bytes: &[u8], rng: &mut Rng) -> Vec<u8> {
    let mut bytes = bytes.to_vec();
    for _ in 0..rng.below(4) + 1 {
        let index = rng.below(bytes.len());
        bytes[index] = if rng.below(2) == 0 { rng.next() as u8 } else { [0, 1, 0x7F, 0x80, 0xFF][rng.below(5)] };
    }
    if rng.below(8) == 0 {
        bytes.truncate(rng.below(bytes.len()));
    }
    bytes
}
