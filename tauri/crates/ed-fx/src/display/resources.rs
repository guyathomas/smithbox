//! Pull the requested TPFs and FLVERs together by binder. A library owns its
//! pool so an unsaved replacement cannot change a still-drawn older frame.
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use sb_assets::tpf::{Platform, Tpf};
use sb_containers::ReadOptions;
use sb_contract::{AppError, Result, TaskContext};
use sb_io::SoulsFile;
use sb_project::locators::{textures, ResourceDescriptor};
use sb_project::project_model::{containers_game, read_options, ProjectModel};
use sb_project::vfs::VfsPath;
use sb_render::editor::Assets;
use sb_render::flver_model::{ModelData, ModelResource};
use sb_render::resources::{AccessLevel, Kind, Kinds, Load, LoadOptions, OwnedPool, Pool, Use};
use sb_render::textures::{TextureKind, TextureResource};
use sb_render::viewport_host::Stage;
use sb_settings::Settings;

use super::{
    library::Requests,
    models::{Animation, AnimationKey},
};
use crate::core::{binders::SfxReader, FxBank, ResourceKind};

pub(super) struct Resources {
    pub models: HashMap<i32, Arc<ModelResource>>,
    pub animations: HashMap<AnimationKey, Animation>,
    textures: HashMap<(i32, char), Arc<TextureResource>>,
    _holds: Vec<Use>,
    _pool: OwnedPool,
}

#[derive(Debug, Clone)]
struct Item {
    name: String,
    file: Arc<str>,
    binder: Option<VfsPath>,
    staged: Option<Arc<[u8]>>,
    kind: ResourceKind,
    normal: bool,
}

impl Item {
    fn get(bank: &FxBank, kind: ResourceKind, name: &str, normal: bool) -> Option<Self> {
        if let Some(staged) = bank.pending_resource(kind, name) {
            return Some(Self {
                name: staged.name.to_string(),
                file: staged.file_name.clone().into(),
                binder: staged.binders().next().map(|b| b.path.clone()),
                staged: Some(staged.bytes.clone()),
                kind,
                normal,
            });
        }
        let source = bank.resources(kind).get(name)?;
        let place = source.places.first()?;
        Some(Self {
            name: source.name.to_string(),
            file: place.name.clone(),
            binder: Some(place.path().clone()),
            staged: None,
            kind,
            normal,
        })
    }

    /// Old FFX games use different digit counts, including four in DES and six in DS2.
    fn resolve(bank: &FxBank, id: i32, kind: ResourceKind, channel: Option<char>) -> Option<Self> {
        let normal = channel == Some('n');
        let get = |name: &str| Self::get(bank, kind, name, normal);
        channel.and_then(|ch| get(&format!("s{id:05}_{ch}"))).or_else(|| get(&format!("s{id:05}"))).or_else(|| {
            if bank.format().is_ffx() {
                get(&bank.resources(kind).with_id(id)?.name)
            } else {
                None
            }
        })
    }

    fn upload(&self, pool: &Pool, options: &ReadOptions, data: &[u8]) -> Load {
        let (path, kind, access) = if self.kind == ResourceKind::Model {
            (format!("{}.flver", self.name), Kind::Model, AccessLevel::Full)
        } else {
            let binder = self.binder.as_ref().map_or("import.ffxbnd", |p| p.as_str());
            (format!("{binder}/{}.tpf", self.name), Kind::Texture, AccessLevel::Drawing)
        };
        let bytes = if kind == Kind::Texture && !self.normal {
            as_colour(data, options).unwrap_or_else(|| data.to_vec())
        } else {
            data.to_vec()
        };
        pool.load_data(
            &path,
            bytes,
            &LoadOptions { kinds: Kinds::of(kind), access, hidden: true, ..Default::default() },
        )
    }
}

/// Bloodborne stores colour textures with linear BC formats. Keep normal maps linear.
fn as_colour(data: &[u8], options: &ReadOptions) -> Option<Vec<u8>> {
    let (raw, _) = sb_containers::unwrap_dcx(data, options).ok()?;
    let mut tpf = Tpf::from_bytes_with(&raw, options.ignore_asserts).ok()?;
    if tpf.platform != Platform::Ps4 {
        return None;
    }
    let mut changed = false;
    for t in &mut tpf.textures {
        if let Some(header) = &mut t.header {
            // DXGI BC1, BC2, BC3 and BC7 UNORM each precede their SRGB variant.
            if matches!(header.dxgi_format, 71 | 74 | 77 | 98) {
                header.dxgi_format += 1;
                changed = true;
            }
        }
    }
    changed.then(|| tpf.to_bytes().ok()).flatten()
}

struct Loading<'a> {
    cx: &'a TaskContext,
    stage: &'a Stage,
    options: ReadOptions,
    pool: &'a Pool,
    model: ProjectModel,
}

impl Loading<'_> {
    fn check(&self) -> Result<()> {
        self.cx.check()?;
        if !self.stage.viewport.is_open() {
            return Err(AppError::not_found("The effect viewport was closed."));
        }
        Ok(())
    }

    fn wait(&self, load: Load) -> Result<()> {
        while !load.wait(Duration::from_millis(80)) {
            self.check()?;
        }
        self.check()
    }

    fn fetch<'a>(&self, items: impl Iterator<Item = &'a Item>) -> Result<()> {
        let mut by_binder = BTreeMap::<String, Vec<&Item>>::new();
        let mut requested = HashSet::new();
        let mut loads = Vec::new();
        for item in items {
            if !requested.insert((item.kind, &item.name)) {
                continue;
            }
            if let Some(bytes) = &item.staged {
                loads.push(item.upload(self.pool, &self.options, bytes));
            } else if let Some(path) = &item.binder {
                by_binder.entry(path.key().to_string()).or_default().push(item);
            }
        }
        for group in by_binder.into_values() {
            self.check()?;
            let Some(path) = group.first().and_then(|i| i.binder.as_ref()) else { continue };
            let Ok(data) = self.model.files.fs().read(path) else { continue };
            let Ok(reader) = SfxReader::open(data.to_vec(), true, &self.options) else { continue };
            drop(data);
            let files: HashMap<_, _> = reader.files().iter().filter_map(|f| Some((f.name.as_deref()?, f))).collect();
            for item in group {
                self.check()?;
                let Some(file) = files.get(&*item.file) else { continue };
                if let Ok(bytes) = reader.read(file) {
                    loads.push(item.upload(self.pool, &self.options, &bytes));
                }
            }
        }
        self.wait(Load::all(loads))
    }
}

impl Resources {
    pub fn texture(&self, id: i32, kind: char) -> u32 {
        self.textures.get(&(id, kind)).map_or(0, |t| u32::from(t.slot.index()))
    }

    pub(super) fn load(
        cx: &TaskContext,
        stage: &Stage,
        assets: &Assets,
        requests: &Requests,
        failed: &mut Vec<String>,
    ) -> Result<Self> {
        let pool = assets.resources.new_pool("FX preview", false);
        let (model, models, textures) = cx.read(|project| {
            let bank = project.parts.get::<FxBank>()?;
            let models = requests
                .models
                .iter()
                .filter_map(|&id| Some((id, Item::resolve(bank, id, ResourceKind::Model, None)?)))
                .collect::<BTreeMap<_, _>>();
            let textures = requests
                .textures
                .iter()
                .filter_map(|&(id, kind)| {
                    Some(((id, kind), Item::resolve(bank, id, ResourceKind::Texture, Some(kind))?))
                })
                .collect::<BTreeMap<_, _>>();
            Ok((project.parts.get::<ProjectModel>()?.clone(), models, textures))
        })?;
        let options = read_options(containers_game(model.descriptor.project_type)?, &cx.shared().get::<Settings>());
        let loading = Loading { cx, stage, options, pool: &pool, model };
        let mut holds: Vec<_> = models.values().map(|item| pool.find::<ModelResource>(&item.name).acquire()).collect();
        holds.extend(textures.values().map(|item| pool.find::<TextureResource>(&item.name).acquire()));
        // A single file used as both a normal and a colour must stay linear.
        loading.fetch(
            models
                .values()
                .chain(textures.values().filter(|i| i.normal))
                .chain(textures.values().filter(|i| !i.normal)),
        )?;
        let mut binders = HashMap::new();
        let mut loaded = HashMap::new();
        let mut referenced = HashSet::new();
        for id in &requests.models {
            let source = models.get(id);
            let Some(model) = source.and_then(|i| pool.find::<ModelResource>(&i.name).get()) else {
                failed.push(format!("s{id:05}.flver"));
                continue;
            };
            if let Some(binder) = source.and_then(|s| s.binder.clone()) {
                binders.insert(*id, binder);
            }
            referenced.extend(paths(&model));
            loaded.insert(*id, model);
        }
        let mut assets2d = HashMap::new();
        for &(id, channel) in &requests.textures {
            if let Some(image) = textures
                .get(&(id, channel))
                .and_then(|i| pool.find::<TextureResource>(&i.name).get())
                .filter(|t| t.slot.kind() == TextureKind::D2)
            {
                assets2d.insert((id, channel), image);
            } else {
                failed.push(format!("s{id:05}_{channel}.tpf"));
            }
        }
        if !referenced.is_empty() {
            let (items, containers) = cx.read(|p| {
                let bank = p.parts.get::<FxBank>()?;
                let mut items = Vec::new();
                let mut containers = HashSet::new();
                for path in &referenced {
                    let name = stem(path);
                    if let Some(item) = Item::get(bank, ResourceKind::Texture, name, false) {
                        items.push(item);
                    } else if let Some(source) = outside(&loading.model, path) {
                        containers.insert(source);
                    }
                }
                Ok((items, containers))
            })?;
            holds.extend(items.iter().map(|i| pool.find::<TextureResource>(&i.name).acquire()));
            let options = LoadOptions { kinds: Kinds::of(Kind::Texture), hidden: true, ..Default::default() };
            let external = pool.load_assets(&containers, &options, false);
            loading.fetch(items.iter())?;
            loading.wait(external)?;
        }
        let mut animations = HashMap::new();
        for &key in &requests.animations {
            loading.check()?;
            let Some(model) = loaded.get(&key.0) else { continue };
            let source = cx.read(|p| {
                let bank = p.parts.get::<FxBank>()?;
                Ok(Item::resolve(bank, key.1, ResourceKind::Model, None).and_then(|i| i.binder))
            })?;
            if let Some(a) = source
                .as_ref()
                .or_else(|| binders.get(&key.0))
                .and_then(|b| Animation::load(key, model, b, &loading.model, &loading.options))
            {
                animations.insert(key, a);
            } else {
                failed.push(format!("s{:05}.anibnd", key.1));
            }
        }
        Ok(Self { models: loaded, animations, textures: assets2d, _holds: holds, _pool: pool })
    }
}

fn stem(path: &str) -> &str {
    let file = path.rsplit(['/', '\\']).next().unwrap_or_default();
    file.rsplit_once('.').map_or(file, |(stem, _)| stem)
}

fn paths(model: &ModelResource) -> HashSet<String> {
    let mut paths = HashSet::new();
    if let Some(ModelData::Flver2(data)) = &model.data {
        for (i, m) in data.materials.iter().enumerate() {
            let mut missing = false;
            for t in &m.textures {
                if t.path.is_empty() {
                    missing = true;
                } else {
                    paths.insert(t.path.clone());
                }
            }
            if missing {
                if let Some(d) = model.materials.get(i).and_then(|v| v.material().definition.as_ref()) {
                    paths.extend(d.samplers.iter().map(|s| s.path.clone()).filter(|p| !p.is_empty()));
                }
            }
        }
    }
    paths
}

fn outside(project: &ProjectModel, path: &str) -> Option<ResourceDescriptor> {
    let normalized = path.to_ascii_lowercase();
    let parts: Vec<_> = normalized.split(['/', '\\']).filter(|p| !p.is_empty()).collect();
    let index = |name| parts.iter().rposition(|&part| part == name);
    if let Some(tex) = index("tex") {
        if let Some(i) = index("parts").filter(|&i| i < tex) {
            return Some(if tex == i + 1 {
                textures::common_textures("common_body")
            } else {
                textures::part_textures(parts[tex - 1])
            });
        }
        if index("chr").is_some_and(|i| tex == i + 2) {
            return Some(textures::character_textures(project, parts[tex - 1]));
        }
    }
    let key = stem(&normalized).get(..10)?;
    key.starts_with("aet").then(|| textures::asset_textures(key))
}
