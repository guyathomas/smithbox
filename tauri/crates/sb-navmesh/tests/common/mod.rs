//! The maps that NavWorld.cs made, and what the tests of all packages need to compare with the C# library.

use std::path::PathBuf;

use sb_havok::{profile, HavokDocument, HavokProfile};
use sb_io::{Matrix4x4, Vector3};
use sb_navmesh::nav_model::{self, NavigationMap};
use serde_json::{json, Value};

pub fn path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name)
}

pub fn text(name: &str) -> String {
    let path = path(name);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

pub fn havok_profile(game: &str) -> &'static HavokProfile {
    let profiles =
        [&profile::ER, &profile::NR, &profile::DB_NT, &profile::AC6, &profile::DS3, &profile::BB, &profile::SDT];
    profiles.into_iter().find(|profile| profile.game == game).unwrap()
}

/// Reads a map of a world from its folder.
pub fn read_map(world: &str, game: &str, map_id: &str, nvcs: &[String]) -> NavigationMap {
    let root = path("maps").join(world);
    let read = |name: &str| {
        let path = root.join(name.trim_start_matches('/'));
        Ok(path.exists().then(|| std::fs::read(path).unwrap()))
    };
    nav_model::read(map_id, havok_profile(game), &Default::default(), nvcs, &read).unwrap().unwrap()
}

/// FNV-1a over little-endian values.
pub struct Hash(u64);

impl Hash {
    pub fn new() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }

    pub fn of(bytes: &[u8]) -> String {
        Self::new().bytes(bytes).to_string()
    }

    pub fn bytes(mut self, bytes: &[u8]) -> Self {
        for &byte in bytes {
            self.0 = (self.0 ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3);
        }
        self
    }

    pub fn point(self, v: Vector3) -> Self {
        // The NaN of 0 / 0 is negative on x86, where the fixtures were made, and positive on ARM
        let is_arm = cfg!(target_arch = "aarch64");
        let bytes = |x: f32| if is_arm && x.is_nan() { 0xffc0_0000_u32.to_le_bytes() } else { x.to_le_bytes() };
        self.bytes(&bytes(v.x)).bytes(&bytes(v.y)).bytes(&bytes(v.z))
    }
}

impl std::fmt::Display for Hash {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{:016x}", self.0)
    }
}

pub fn document_hash(document: &HavokDocument) -> String {
    Hash::of(&document.write().unwrap())
}

pub fn bits(v: Vector3) -> Value {
    json!([v.x, v.y, v.z].map(|x| x.to_bits() as i32))
}

pub fn point(value: &Value) -> Vector3 {
    let at = |i: usize| value[i].as_f64().unwrap() as f32;
    Vector3::new(at(0), at(1), at(2))
}

pub fn point_of_bits(value: &Value) -> Vector3 {
    let at = |i: usize| f32::from_bits(value[i].as_i64().unwrap() as i32 as u32);
    Vector3::new(at(0), at(1), at(2))
}

pub fn matrix_bits(m: &Matrix4x4) -> Value {
    json!(m.rows().map(|row| [row.x, row.y, row.z, row.w].map(|x| x.to_bits() as i32)).concat())
}
