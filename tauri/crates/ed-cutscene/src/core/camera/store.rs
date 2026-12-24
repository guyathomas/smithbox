//! The file of the project with a cutscene's camera keys: `.smithbox/Cutscenes/<cutscene>.json`.

use std::sync::Arc;

use indexmap::IndexMap;
use sb_anim::ClipFormat;
use sb_contract::Result;
use sb_io::Vector3;
use sb_project::vfs::VfsPath;
use sb_settings::json::{self, Encoder};
use serde::{Deserialize, Serialize};

use super::{CameraKey, CameraKeys, CameraMode, Interpolation, KeyValues};

pub fn keys_path(cutscene: &str) -> Result<VfsPath> {
    VfsPath::new(&format!(".smithbox/Cutscenes/{cutscene}.json"))
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct StoreJson {
    version: i32,
    cameras: IndexMap<String, CameraJson>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct CameraJson {
    mode: String,
    format: String,
    keys: Vec<KeyJson>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct KeyJson {
    frame: i32,
    position: Option<Vec<f32>>,
    rotation: Option<Vec<f32>>,
    fov: f32,
    interpolation: String,
}

impl Default for StoreJson {
    fn default() -> Self {
        Self { version: 1, cameras: IndexMap::new() }
    }
}

const MODES: [(&str, CameraMode); 3] =
    [("Vanilla", CameraMode::Vanilla), ("Offset", CameraMode::Offset), ("Keyed", CameraMode::Keyed)];
const FORMATS: [(&str, ClipFormat); 3] =
    [("Auto", ClipFormat::Auto), ("Spline", ClipFormat::Spline), ("Interleaved", ClipFormat::Interleaved)];
const INTERPOLATIONS: [(&str, Interpolation); 3] =
    [("Smooth", Interpolation::Smooth), ("Linear", Interpolation::Linear), ("Hold", Interpolation::Hold)];

/// A name that isn't known is the first one.
fn value_of<T: Copy>(names: &[(&str, T); 3], name: &str) -> T {
    names.iter().find(|(known, _)| *known == name).unwrap_or(&names[0]).1
}

fn name_of<T: PartialEq>(names: &[(&str, T); 3], value: &T) -> String {
    names.iter().find(|(_, known)| known == value).unwrap_or(&names[0]).0.to_owned()
}

/// The keys in the file by the ids of the cameras.
pub fn parse(data: &[u8]) -> Result<Vec<(String, Arc<CameraKeys>)>> {
    let json: Option<StoreJson> = json::from_str(&json::decode(data))?;
    let vector = |numbers: Option<Vec<f32>>| match numbers.as_deref() {
        Some([x, y, z, ..]) => Vector3::new(*x, *y, *z),
        _ => Vector3::ZERO,
    };
    let key = |key: KeyJson| CameraKey {
        frame: key.frame,
        values: KeyValues { position: vector(key.position), rotation: vector(key.rotation), fov: key.fov },
        interpolation: value_of(&INTERPOLATIONS, &key.interpolation),
    };
    let camera = |camera: CameraJson| {
        let keys = camera.keys.into_iter().map(key).collect();
        CameraKeys::new(value_of(&MODES, &camera.mode), value_of(&FORMATS, &camera.format), keys)
    };
    let cameras = json.unwrap_or_default().cameras;
    Ok(cameras.into_iter().map(|(id, keys)| (id, Arc::new(camera(keys)))).collect())
}

/// Without the cameras that aren't used.
pub fn to_json<'a>(cameras: impl IntoIterator<Item = (&'a str, &'a Arc<CameraKeys>)>) -> Result<String> {
    let list = |vector: Vector3| Some(vec![vector.x, vector.y, vector.z]);
    let key = |key: &CameraKey| KeyJson {
        frame: key.frame,
        position: list(key.values.position),
        rotation: list(key.values.rotation),
        fov: key.values.fov,
        interpolation: name_of(&INTERPOLATIONS, &key.interpolation),
    };
    let camera = |camera: &CameraKeys| CameraJson {
        mode: name_of(&MODES, &camera.mode),
        format: name_of(&FORMATS, &camera.format),
        keys: camera.keys().iter().map(key).collect(),
    };
    let used = cameras.into_iter().filter(|(_, keys)| keys.is_used());
    let cameras: IndexMap<_, _> = used.map(|(id, keys)| (id.to_owned(), camera(keys))).collect();
    json::to_string(&StoreJson { cameras, ..StoreJson::default() }, Encoder::Default)
}
