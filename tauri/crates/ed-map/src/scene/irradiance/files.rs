//! High-quality GIIV bakes. REM reflection cubes are a separate pool.
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::Duration;

use sb_containers::{read_file_with, Bnd4, ReadOptions};
use sb_contract::{AppError, Result, TaskContext};
use sb_io::Vector4;
use sb_mapfiles::IvInfo;
use sb_project::locators::textures::env_map_textures;
use sb_project::project_model::{FileKind, ProjectModel};
use sb_render::resources::{Kind, Kinds, LoadOptions, Use};
use sb_render::textures::{TextureKind, TextureResource};

use super::Options;
use super::Provider;

fn digits(value: &str, len: usize) -> Option<i32> {
    (value.len() == len && value.bytes().all(|b| b.is_ascii_digit())).then(|| value.parse().ok())?
}

fn info_id(name: &str) -> Option<(i32, i32)> {
    let path = name.to_ascii_lowercase();
    let leaf = path.rsplit(['/', '\\']).next()?;
    let tail = leaf.strip_suffix(".ivinfo")?.rsplit_once("_giiv")?.1;
    let (id, bake) = tail.split_once('_')?;
    Some((digits(id, 4)?, digits(bake, 2)?))
}

fn bake_number(map: &str, name: &str) -> Option<i32> {
    let name = name.to_ascii_lowercase();
    let (index, channel) =
        name.strip_prefix(&map.to_ascii_lowercase())?.strip_prefix("_envmap_")?.split_once("_high_")?;
    if channel.is_empty() || channel == "rem" || !channel.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_') {
        return None;
    }
    digits(index, 2)
}

#[derive(Default)]
pub(super) struct Files {
    pub info: BTreeMap<(i32, i32), Vector4>,
    textures: BTreeMap<i32, BTreeSet<String>>,
}

impl Files {
    fn metadata(&mut self, project: &ProjectModel, map: &str, read: &ReadOptions) -> Result<()> {
        let key = format!("{map}_high");
        let Some(entry) =
            project.locator.list(FileKind::IrradianceVolumes).iter().find(|e| e.name.eq_ignore_ascii_case(&key))
        else {
            return Ok(());
        };
        let data = project.files.fs().read(&entry.path)?;
        let (binder, _) = read_file_with::<Bnd4>(&data, read)?;
        for file in binder.files {
            let Some(key) = file.name.as_deref().and_then(info_id) else {
                continue;
            };
            match read_file_with::<IvInfo>(&file.bytes, read) {
                Ok((info, _)) => {
                    self.info.insert(key, info.sh_luminance);
                }
                Err(error) => tracing::warn!("Invalid irradiance volume {map} {key:?}: {error}"),
            }
        }
        Ok(())
    }

    pub fn scan(project: &ProjectModel, map: &str, read: &ReadOptions) -> Self {
        let mut files = Self::default();
        if let Err(error) = files.metadata(project, map, read) {
            tracing::warn!("Couldn't load irradiance volumes of {map}: {error}");
        }
        for texture in project.locator.list(FileKind::EnvMapTextures) {
            if let Some(index) = bake_number(map, &texture.name) {
                files.textures.entry(index).or_default().insert(texture.name.clone());
            }
        }
        files
    }

    pub fn load(
        &self,
        cx: &TaskContext,
        scene: Provider<'_>,
        map: &str,
        options: &Options,
        reload: bool,
    ) -> Result<()> {
        let assets: Vec<_> = self
            .textures
            .iter()
            .filter(|(id, _)| options.all || **id == options.from || **id == options.to)
            .flat_map(|(_, files)| files)
            .map(|name| env_map_textures(map, name))
            .collect();
        if assets.is_empty() {
            return Ok(());
        }
        let load = LoadOptions { reload, kinds: Kinds::of(Kind::Texture), ..Default::default() };
        let pool = scene.assets.resources.default_pool();
        let loading = pool.load_assets(&assets, &load, false);
        // Leave the previous table active until its replacement is ready.
        while !loading.wait(Duration::from_millis(100)) {
            cx.check()?;
            // A model snapshot has a stage but never connects to a window.
            // Only an attached viewport can close while its textures load.
            let viewport = &scene.stage.viewport;
            if viewport.id().is_some() && !viewport.is_open() {
                return Err(AppError::not_found("The map viewport is closed"));
            }
        }
        cx.check()
    }
}

pub(super) struct Loaded {
    pub texture: Arc<TextureResource>,
    _keep: Use,
}

pub(super) struct Bake {
    pub luminance: Vector4,
    textures: [Loaded; 4],
    pub counts: sb_io::Vector3,
}

impl Bake {
    pub fn of(scene: Provider<'_>, map: &str, files: &Files, id: i32, index: i32) -> Option<Self> {
        let luminance = *files.info.get(&(id, index))?;
        let pool = scene.assets.resources.default_pool();
        let mut textures = Vec::new();
        for axis in ['X', 'Y', 'Z', 'W'] {
            let name = format!("{map}_GIIV{id:04}_{index:02}_{axis}");
            let handle = pool.find::<TextureResource>(&name);
            let keep = handle.acquire();
            let texture = handle.get()?;
            if texture.slot.kind() != TextureKind::Volume {
                return None;
            }
            textures.push(Loaded { texture, _keep: keep });
        }
        let first = textures[0].texture.slot.texture()?;
        let counts =
            sb_io::Vector3::new(first.width() as f32, first.height() as f32, first.depth_or_array_layers() as f32);
        Some(Self { luminance, counts, textures: textures.try_into().ok()? })
    }

    pub fn slots(&self) -> [u32; 4] {
        self.textures.each_ref().map(|t| u32::from(t.texture.slot.index()))
    }
}

#[test]
fn pairs_info_records_and_high_bakes_without_reflection_cubes() {
    assert_eq!(info_id(r"N:\map\m10_00_00_00_GIIV0341_02.ivInfo"), Some((341, 2)));
    assert_eq!(info_id("m10_GIIV341_02.ivinfo"), None);
    assert_eq!(bake_number("m10", "m10_envmap_04_high_00"), Some(4));
    assert_eq!(bake_number("m10", "m10_envmap_04_high_REM"), None);
    assert_eq!(bake_number("m10", "m10_envmap_04_low_00"), None);
}
