//! The light volumes of Elden Ring, Nightreign and Armored Core VI: which box of a map has which, and what the renderer needs to
//! light with them. C#: `IrradianceVolumeBank`.
//!
//! A volume is baked for each of seven times of day. Each bake is four textures, and a file of its average light.

use std::collections::BTreeMap;

use sb_containers::{read_file, Bnd4};
use sb_contract::{ProjectType, Result};
use sb_fields::Value;
use sb_io::{Matrix4x4, SoulsFile, Vector3, Vector4};
use sb_mapfiles::IvInfo;
use sb_project::locators::{textures::env_map_textures, ResourceDescriptor};
use sb_project::project_model::{FileKind, ProjectModel};
use sb_render::lighting::LightVolumeRecord;
use sb_render::scene_pipeline::MapLighting;
use sb_settings::ViewportSettings;

use crate::entities::Places;

/// The others have the same volumes in less detail
pub(super) const QUALITY: &str = "high";

/// The average light that a view is brought to if its map has no exposure: that of the usual surroundings of a model
pub const AMBIENT_TARGET: f64 = 0.5;

pub fn has_volumes(game: ProjectType) -> bool {
    matches!(game, ProjectType::ER | ProjectType::NR | ProjectType::AC6)
}

/// What the files of a map have
#[derive(Debug, Default)]
pub struct BakedVolumes {
    /// The average light by the number of the volume and the bake
    pub infos: BTreeMap<(i32, u32), IvInfo>,
    /// The files with the textures of each bake
    pub files: BTreeMap<u32, Vec<ResourceDescriptor>>,
}

impl BakedVolumes {
    pub fn read(project: &ProjectModel, map: &str) -> Self {
        if !has_volumes(project.descriptor.project_type) {
            return Self::default();
        }
        let name = format!("{map}_{QUALITY}");
        let volumes = project.locator.list(FileKind::IrradianceVolumes);
        let file = volumes.iter().find(|file| file.name.eq_ignore_ascii_case(&name));
        let read = || -> Result<BTreeMap<(i32, u32), IvInfo>> {
            let fs = project.files.fs();
            let Some(file) = file.filter(|file| fs.exists(&file.path)) else { return Ok(BTreeMap::new()) };
            let binder: Bnd4 = read_file(&fs.read(&file.path)?)?.0;
            let named = binder.files.iter().filter_map(|file| Some((info_name(file.name.as_deref()?)?, &file.bytes)));
            named.map(|(key, bytes)| Ok((key, IvInfo::from_bytes(bytes)?))).collect()
        };
        let infos = read().unwrap_or_else(|error| {
            tracing::error!("{name}: {error}");
            BTreeMap::new()
        });
        let mut files = BTreeMap::<u32, Vec<_>>::new();
        for file in project.locator.list(FileKind::EnvMapTextures) {
            if let Some(bake) = bake_of(map, &file.name) {
                files.entry(bake).or_default().push(env_map_textures(map, &file.name));
            }
        }
        Self { infos, files }
    }

    pub fn has(&self, volume: i32) -> bool {
        self.infos.range((volume, 0)..=(volume, u32::MAX)).next().is_some()
    }

    /// The volumes that are baked for a time of day
    pub fn of_bake(&self, bake: u32) -> impl Iterator<Item = i32> + '_ {
        self.infos.keys().filter(move |(_, of)| *of == bake).map(|(volume, _)| *volume)
    }

    /// The textures that hold the light in the directions x, y and z, and that from everywhere
    pub fn textures(map: &str, volume: i32, bake: u32) -> [String; 4] {
        ["X", "Y", "Z", "W"].map(|part| format!("{map}_GIIV{volume:04}_{bake:02}_{part}"))
    }
}

/// The volume and the bake of `..._GIIV0012_03.ivinfo`
fn info_name(path: &str) -> Option<(i32, u32)> {
    let name = path.to_ascii_lowercase();
    let numbers = name.strip_suffix(".ivinfo")?;
    let (volume, bake) = (numbers.get(numbers.len().checked_sub(7)?..)?).split_once('_')?;
    let is_right = numbers[..numbers.len() - 7].ends_with("_giiv") && volume.len() == 4;
    (is_right && is_number(volume) && is_number(bake)).then(|| Some((volume.parse().ok()?, bake.parse().ok()?)))?
}

/// The bake of `m10_00_00_00_envmap_03_high_00`
fn bake_of(map: &str, name: &str) -> Option<u32> {
    let name = name.to_ascii_lowercase();
    let rest = name.strip_prefix(&map.to_ascii_lowercase())?.strip_prefix("_envmap_")?;
    let (bake, rest) = rest.split_once('_')?;
    let part = rest.strip_prefix(QUALITY)?.strip_prefix('_')?;
    // Armored Core VI has the reflections beside the volumes
    let is_volume =
        part != "rem" && !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'_');
    (is_volume && bake.len() == 2 && is_number(bake)).then(|| bake.parse().ok())?
}

fn is_number(text: &str) -> bool {
    text.bytes().all(|byte| byte.is_ascii_digit())
}

/// How the game finds the volume of a box
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Link {
    /// By the last three letters of its name
    Name,
    /// By its own number
    Property,
}

/// The number of the volume that a region shows. `None` for one without any, and for what isn't such a box.
pub fn volume_of(places: &Places, game: ProjectType, id: u32) -> Option<(i32, Link)> {
    let number = |field: &str| places.property(id, field).and_then(|value| i32::try_from(value.as_integer()?).ok());
    let own = number("EnvMapNumber")?;
    if game == ProjectType::AC6 {
        if number("UseIrradianceVolume") == Some(0) {
            return None;
        }
        let fixed = number("FixedEnvMapNumber").filter(|number| *number >= 0);
        return fixed.or(Some(own).filter(|number| *number >= 0)).map(|number| (number, Link::Property));
    }
    let name: Vec<u16> = text(places, id, "Name")?.encode_utf16().collect();
    if !is_box(places, id) || name.len() != 10 {
        return None;
    }
    if own >= 0 {
        return Some((own, Link::Property));
    }
    // As the game counts, which doesn't look whether they are digits
    let digit = |at: usize| i32::from(name[at]) - i32::from(b'0');
    let number = digit(7) * 100 + digit(8) * 10 + digit(9);
    (0..=i32::from(i16::MAX)).contains(&number).then_some((number, Link::Name))
}

fn text(places: &Places, id: u32, field: &str) -> Option<String> {
    match places.property(id, field)? {
        Value::String(text) => Some(text),
        _ => None,
    }
}

fn is_box(places: &Places, id: u32) -> bool {
    let shape = places.property(id, "Shape");
    matches!(shape, Some(Value::Object(shape)) if shape.ty.name.ends_with("+Box"))
}

/// A box of a map that a volume lights
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VolumeBox {
    pub volume: i32,
    pub world: Matrix4x4,
    /// In metres
    pub fade: f32,
    pub priority: i32,
    pub diffuse: f32,
    pub specular: f32,
}

impl VolumeBox {
    pub fn of(places: &Places, game: ProjectType, id: u32) -> Option<Self> {
        let (volume, _) = volume_of(places, game, id)?;
        if !is_box(places, id) {
            return None;
        }
        let number = |field: &str| match places.property(id, field)? {
            Value::F32(number) => Some(number),
            value => Some(value.as_integer()? as f32),
        };
        // Its factors for light aren't used yet
        let (fade, diffuse, specular) = match game {
            ProjectType::AC6 => ("TransitionDist", 1.0, 1.0),
            _ => ("FadeDistance", number("AmbientDiffuseIntensity")?, number("AmbientSpecularIntensity")?),
        };
        Some(Self {
            volume,
            world: places.world_matrix(id).ok()?,
            fade: number(fade)?,
            priority: number("Priority")? as i32,
            diffuse,
            specular,
        })
    }

    fn scale(&self) -> Vector3 {
        self.world.decompose().scale
    }

    /// Those that are lower down are drawn first, and of those the larger
    pub fn order(&self) -> (i32, f32) {
        let Vector3 { x, y, z } = self.scale();
        (self.priority, (x * y * z).abs())
    }

    /// `None` for a box without a size
    pub fn record(&self, from: &LoadedBake, to: Option<(&LoadedBake, f32)>) -> Option<LightVolumeRecord> {
        let to = to.map(|(to, amount)| (to, amount.clamp(0.0, 1.0)));
        let (blended, amount) = to.unwrap_or((from, 0.0));
        // A box goes from -0.5 to 0.5, and from 0 to 1 upwards. The volumes go from -1 to 1.
        let world_to_local = self.world.invert()?
            * Matrix4x4::from_scale(Vector3::splat(2.0))
            * Matrix4x4::from_translation(-Vector3::UNIT_Y);
        let (bounds_min, bounds_max) =
            world_bounds(Vector3::new(-0.5, 0.0, -0.5), Vector3::new(0.5, 1.0, 0.5), &self.world);
        let [x, y, z] = from.voxels.map(|count| count as f32);
        Some(LightVolumeRecord {
            bounds_min,
            bounds_max,
            world_to_local,
            extents_fade: (self.scale() * 0.5).extend(if self.fade > 0.0 { 1.0 / self.fade } else { 1e4 }),
            voxel_counts_scale: Vector4::new(x, y, z, self.diffuse),
            bake0: from.textures,
            bake1: blended.textures,
            sh_luminance0: from.sh_luminance,
            sh_luminance1: blended.sh_luminance,
            info: Vector4::new(self.volume as f32, from.bake as f32, blended.bake as f32, amount),
            params: Vector4::new(self.specular, 0.0, 0.0, 0.0),
            ..LightVolumeRecord::EMPTY
        })
    }
}

/// A volume at one time of day whose textures are on the graphics card
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LoadedBake {
    pub bake: u32,
    /// By their numbers in the table of volumes
    pub textures: [u32; 4],
    pub voxels: [u32; 3],
    pub sh_luminance: Vector4,
}

/// The factor that brings the average light of volumes to [`AMBIENT_TARGET`]
pub fn auto_exposure(luminances: impl Iterator<Item = f32>) -> f32 {
    let lit = luminances.filter(|luminance| *luminance > 0.0);
    let (sum, count) = lit.fold((0.0, 0_u32), |(sum, count), luminance| (sum + f64::from(luminance), count + 1));
    if count > 0 {
        (AMBIENT_TARGET / (sum / f64::from(count))) as f32
    } else {
        1.0
    }
}

/// Around a box that is somewhere in the world
pub(super) fn world_bounds(min: Vector3, max: Vector3, world: &Matrix4x4) -> (Vector4, Vector4) {
    let corners = (0..8).map(|corner| {
        let of = |bit: u8, min: f32, max: f32| if corner & bit == 0 { min } else { max };
        Vector3::new(of(1, min.x, max.x), of(2, min.y, max.y), of(4, min.z, max.z)).transform(world)
    });
    let nothing = (Vector3::splat(f32::MAX), Vector3::splat(f32::MIN));
    let (min, max) = corners.fold(nothing, |(min, max), corner| (min.min(corner), max.max(corner)));
    (min.extend(0.0), max.extend(0.0))
}

/// The times of day that the volumes are lit for: one, or two and how far it is from the first to the second
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bakes {
    pub from: u32,
    pub to: Option<(u32, f32)>,
}

impl Bakes {
    /// Whether the volumes follow the time of day of the map's light. Only the bakes of Elden Ring are known to be in that order.
    pub fn follow_time(game: ProjectType, settings: &ViewportSettings) -> bool {
        game == ProjectType::ER && settings.Viewport_Map_Lighting && settings.Viewport_Map_Lighting_Follow_Bakes
    }

    pub fn of(game: ProjectType, settings: &ViewportSettings) -> Self {
        if Self::follow_time(game, settings) {
            let (from, to, amount) = MapLighting::timezones_at(settings.Viewport_Map_Lighting_Hours);
            // At the very time of a bake the next one isn't needed
            return Self { from: from as u32, to: (amount > 0.0).then_some((to as u32, amount)) };
        }
        let number = |bake: i32| u32::try_from(bake).ok();
        let from = number(settings.Viewport_GI_Bake).unwrap_or_default();
        let to = number(settings.Viewport_GI_Blend_Bake).filter(|to| settings.Viewport_GI_Bake_Blend && *to != from);
        let amount = settings.Viewport_GI_Blend_Ratio;
        Self { from, to: to.filter(|_| amount > 0.0).map(|to| (to, amount)) }
    }

    pub fn numbers(self) -> impl Iterator<Item = u32> {
        std::iter::once(self.from).chain(self.to.map(|(to, _)| to))
    }

    /// The same but for how far it is
    pub fn is_same_pair(self, other: Self) -> bool {
        (self.from, self.to.map(|(to, _)| to)) == (other.from, other.to.map(|(to, _)| to))
    }
}
