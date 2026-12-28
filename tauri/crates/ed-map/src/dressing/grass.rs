//! What grows on a part, and where. C#: `GrassPlacement` and the reading half of `GrassBank`.

use std::collections::HashMap;
use std::f32::consts::{PI, TAU};
use std::sync::Arc;

use ed_param::bank::{ParamBanks, ParamDoc};
use sb_containers::binder::Bnd4;
use sb_containers::read_file;
use sb_contract::{Project, ProjectType, Result};
use sb_fields::Value;
use sb_io::random::Random;
use sb_io::{Matrix4x4, Quaternion, SoulsFile, Vector3};
use sb_mapfiles::grass::{Face, Grass};
use sb_params::Value as Cell;
use sb_project::locators::asset_map_id;
use sb_project::locators::models;
use sb_project::project_model::{FileKind, ProjectModel};
use sb_project::vfs::VfsPath;

use crate::entities::{Places, Role};
use crate::session::OpenMap;

/// How many plants there are on a square metre with a density of 1. The real number isn't known.
pub const PER_SQUARE_METRE: f32 = 0.5;

/// A kind of grass: a row of `GrassTypeParam`. Sizes are in percent and angles in degrees.
#[derive(Debug, Clone, PartialEq)]
pub struct GrassType {
    pub model: String,
    pub base_density: f32,
    /// How far it leans towards where the ground faces, in percent
    pub normal_influence: f32,
    pub inclination_max: f32,
    pub inclination_jitter: f32,
    /// The least and the most
    pub scale_base: [f32; 2],
    pub scale_height: [f32; 2],
    /// Below 0 it is turned in any way
    pub orientation_angle: f32,
    pub orientation_range: f32,
    /// How far apart they are at least, in metres
    pub spacing: f32,
}

/// What grows on a part, up to six kinds
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct GrassOfPart {
    /// Of the file with the mesh that it grows on
    pub file: String,
    /// Rows of `GrassTypeParam`
    pub kinds: [i32; 6],
    /// Each part has its own places
    pub seed: i32,
}

/// All plants of a kind on a part
#[derive(Debug, Clone, PartialEq)]
pub struct GrassLayer {
    pub model: String,
    /// In the part
    pub places: Arc<[Matrix4x4]>,
}

/// `None` for what has no grass, or can't have any
pub fn grass_of(places: &Places, model: &ProjectModel, map: &OpenMap, id: u32) -> Option<GrassOfPart> {
    let config = places.property(id, "GrassConfigStruct").or_else(|| places.property(id, "GrassData"))?;
    let kinds = kinds_of(&config)?;
    if kinds.iter().all(|kind| *kind <= 0) {
        return None;
    }
    let Some(Value::String(name)) = places.property(id, "ModelName") else { return None };
    let file = match map.entity(id).ok()?.role() {
        Some(Role::MapPiece) if !name.is_empty() => {
            let folder = asset_map_id(model, map.name()).unwrap_or_else(|| map.name().to_owned());
            models::map_asset_name(model, &folder, &name)?
        }
        _ => name,
    };
    let Some(Value::String(part)) = places.property(id, "Name") else { return None };
    Some(GrassOfPart { file, kinds, seed: seed(&part) })
}

/// The games call the six numbers differently, but they always are the first six
fn kinds_of(config: &Value) -> Option<[i32; 6]> {
    let Value::Object(config) = config else { return None };
    let mut numbers = Vec::new();
    for value in &config.fields {
        match value {
            Value::I32(number) => numbers.push(*number),
            Value::Array(all) => numbers.extend(all.iter().filter_map(|value| i32::try_from(value.as_integer()?).ok())),
            _ => {}
        }
    }
    numbers.get(..6)?.try_into().ok()
}

/// From the name of a part, so that it looks the same each time
fn seed(name: &str) -> i32 {
    name.encode_utf16().fold(17_i32, |hash, letter| hash.wrapping_mul(31).wrapping_add(i32::from(letter)))
}

/// The kinds of grass of a project by the rows of `GrassTypeParam`. `None` while there are no params.
pub struct GrassTypes<'a>(&'a ParamDoc);

impl<'a> GrassTypes<'a> {
    pub fn of(project: &'a Project) -> Option<Self> {
        Some(Self(project.parts.get::<ParamBanks>().ok()?.primary.get("GrassTypeParam")?))
    }

    /// `None` for a row that isn't there or names no model
    pub fn get(&self, id: i32) -> Option<GrassType> {
        let row = (id > 0).then(|| self.0.rows_with_id(id).next())??;
        let param = self.0.param();
        let value = |name: &str| param.value(row, param.column(name)?).ok();
        let number = |name, usual| value(name).and_then(|value| value.to_f32().ok()).unwrap_or(usual);
        let text = |name| match value(name)? {
            Cell::Text(text) if !text.is_empty() => Some(text),
            _ => None,
        };
        Some(GrassType {
            // Elden Ring has a second one for far away
            model: text("model0Name").or_else(|| text("modelName")).or_else(|| text("simpleModelName"))?.to_string(),
            base_density: number("baseDensity", 1.0),
            normal_influence: number("normalInfluence", 0.0),
            inclination_max: number("inclinationMax", 90.0),
            inclination_jitter: number("inclinationJitter", 0.0),
            scale_base: [number("scaleBaseMin", 100.0), number("scaleBaseMax", 100.0)],
            scale_height: [number("scaleHeightMin", 100.0), number("scaleHeightMax", 100.0)],
            orientation_angle: number("orientationAngle", -1.0),
            orientation_range: number("orientationRange", -1.0),
            spacing: number("spacing", 0.0),
        })
    }
}

/// The files that have the mesh that grass grows on, by their names in lower case
pub fn grass_files(project: &ProjectModel) -> HashMap<String, VfsPath> {
    let mut files = HashMap::new();
    let all = [FileKind::MapPieces, FileKind::Assets].into_iter().flat_map(|kind| project.locator.list(kind));
    for file in all {
        files.entry(file.name.to_ascii_lowercase()).or_insert_with(|| file.path.clone());
    }
    files
}

/// `None` for a model without grass
pub fn read_grass(project: &ProjectModel, path: &VfsPath) -> Result<Option<Grass>> {
    let binder: Bnd4 = read_file(&project.files.fs().read(path)?)?.0;
    let is_grass = |name: &String| name.to_ascii_lowercase().ends_with(".grass");
    let file = binder.files.iter().find(|file| file.name.as_ref().is_some_and(is_grass));
    Ok(file.map(|file| Grass::from_bytes(&file.bytes)).transpose()?)
}

/// Which games have grass
pub fn has_grass(game: ProjectType) -> bool {
    use ProjectType::{AC6, DB, DB_NT, ER, NR, SDT};
    matches!(game, SDT | ER | AC6 | NR | DB_NT | DB)
}

/// All that grows on a part. `density` is a setting.
pub fn layers(grass: &Grass, kinds: &[Option<GrassType>], density: f32, seed: i32) -> Vec<GrassLayer> {
    let layer = |(slot, kind): (usize, &Option<GrassType>)| {
        let kind = kind.as_ref()?;
        let places = scatter(grass, slot, kind, density, seed.wrapping_add(slot as i32));
        (!places.is_empty()).then(|| GrassLayer { model: kind.model.clone(), places: places.into() })
    };
    kinds.iter().enumerate().filter_map(layer).collect()
}

/// Puts the plants of one of the six kinds on a mesh. The same seed always gives the same.
pub fn scatter(grass: &Grass, slot: usize, kind: &GrassType, density: f32, seed: i32) -> Vec<Matrix4x4> {
    let mut random = Random::new(seed);
    let mut places = Vec::new();
    let mut taken = Taken { cells: HashMap::new(), spacing: kind.spacing };
    for face in &grass.faces {
        let Some((points, densities)) = corners(grass, face, slot) else { continue };
        let [a, b, c] = points;
        let most = densities[0].max(densities[1].max(densities[2]));
        let cross = (b - a).cross(c - a);
        let area = cross.length() * 0.5;
        if !(most > 0.0 && area > 0.0) {
            continue;
        }
        // The normals of the file aren't always as long as they should be. They only say which side is up.
        let normal = cross.normalize();
        let normal = if normal.dot(face.normal) < 0.0 { -normal } else { normal };

        let expected = area * most * kind.base_density * density * PER_SQUARE_METRE;
        let mut count = expected as i32;
        if random.next_f32() < expected - count as f32 {
            count += 1;
        }
        for _ in 0..count {
            // Anywhere on the triangle
            let root = random.next_f32().sqrt();
            let weight = random.next_f32();
            let [u, v, w] = [1.0 - root, root * (1.0 - weight), root * weight];
            // As many as the densest corner has are tried, so that it thins out towards the others
            let here = u * densities[0] + v * densities[1] + w * densities[2];
            if random.next_f32() * most > here {
                continue;
            }
            let position = a * u + b * v + c * w;
            if kind.spacing <= 0.0 || taken.take(position) {
                places.push(place(position, normal, kind, &mut random));
            }
        }
    }
    places
}

fn corners(grass: &Grass, face: &Face, slot: usize) -> Option<([Vector3; 3], [f32; 3])> {
    let vertex = |index: i32| grass.vertices.get(usize::try_from(index).ok()?);
    let of = [vertex(face.vertex_index_a)?, vertex(face.vertex_index_b)?, vertex(face.vertex_index_c)?];
    let [a, b, c] = of.map(|vertex| vertex.grass_densities.get(slot).copied());
    Some((of.map(|vertex| vertex.position), [a?, b?, c?]))
}

/// Keeps plants apart. A cell is as wide as they have to be apart, so only those around it have to be looked at.
struct Taken {
    cells: HashMap<[i32; 3], Vec<Vector3>>,
    spacing: f32,
}

impl Taken {
    /// `false` if another one is too close
    fn take(&mut self, position: Vector3) -> bool {
        let cell = |value: f32| (value / self.spacing).floor() as i32;
        let [x, y, z] = [cell(position.x), cell(position.y), cell(position.z)];
        let around = |center: i32| center.saturating_sub(1)..=center.saturating_add(1);
        for x in around(x) {
            for y in around(y) {
                for z in around(z) {
                    let others = self.cells.get(&[x, y, z]).into_iter().flatten();
                    let is_close = |other: &Vector3| position.distance_squared(*other) < self.spacing * self.spacing;
                    if others.into_iter().any(is_close) {
                        return false;
                    }
                }
            }
        }
        self.cells.entry([x, y, z]).or_default().push(position);
        true
    }
}

fn place(position: Vector3, normal: Vector3, kind: &GrassType, random: &mut Random) -> Matrix4x4 {
    let radians = |degrees: f32| degrees * PI / 180.0;
    let mut between = |[least, most]: [f32; 2]| least + (most - least) * random.next_f32();
    let width = between(kind.scale_base) / 100.0;
    let height = between(kind.scale_height) / 100.0;
    let turn = random.next_f32();
    let yaw = match kind.orientation_angle < 0.0 {
        true => turn * TAU,
        false => radians(kind.orientation_angle + kind.orientation_range.max(0.0) * (turn * 2.0 - 1.0)),
    };
    let axis = random.next_f32() * TAU;
    let angle = radians(kind.inclination_jitter * random.next_f32());
    let jitter = Quaternion::from_axis_angle(Vector3::new(axis.cos(), 0.0, axis.sin()), angle);
    Matrix4x4::from_scale(Vector3::new(width, height, width))
        * Matrix4x4::from_rotation_y(yaw)
        * Matrix4x4::from_quaternion(jitter * tilt(normal, kind))
        * Matrix4x4::from_translation(position)
}

/// Leans it with the ground
fn tilt(normal: Vector3, kind: &GrassType) -> Quaternion {
    let leaned = Vector3::UNIT_Y.lerp(normal, kind.normal_influence / 100.0);
    let axis = Vector3::UNIT_Y.cross(leaned);
    if axis.length_squared() < 1e-8 {
        return Quaternion::IDENTITY;
    }
    let angle = axis.length().atan2(Vector3::UNIT_Y.dot(leaned));
    Quaternion::from_axis_angle(axis.normalize(), angle.min(kind.inclination_max * PI / 180.0))
}
