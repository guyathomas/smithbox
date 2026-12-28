//! The GPARAM Editor's read-only map scene, with the selected document and
//! all open overrides taking precedence over the file cache. The worker
//! builds a complete frame before replacing the one the presenter uses.
mod catalog;
mod map;
mod owner;
pub use catalog::{for_file, list};

use super::{
    environment::Environment,
    irradiance::{self, Provider},
    lighting::{self, Parameters},
    lightmaps, rendering,
};
use map::Map;
use parking_lot::{Mutex, RwLock};
use sb_contract::{AppError, DocId, Project, ProjectType, Result, TaskContext};
use sb_project::project_model::ProjectModel;
use sb_render::{
    editor::{self, Assets},
    scene_pipeline::{Features, LightingProfile},
    viewport_host::Stage,
};
use sb_scripts::Gparam;
use sb_settings::Settings;
use sb_viewport::BoundingBox;
use std::sync::Arc;

pub fn supported(game: ProjectType) -> bool {
    LightingProfile::of(game).is_supported
}

/// The input is a worker snapshot. In particular the map never owns any
/// editable editor documents or their project locks.
pub struct Request {
    pub map: Option<String>,
    pub file: Option<String>,
    pub hours: f32,
    pub versions: Vec<(DocId, u64)>,
    pub overrides: Vec<(String, Arc<Gparam>)>,
    pub params: Arc<Parameters>,
    pub revision: u64,
    pub reload: bool,
    pub capture_game: Option<bool>,
    pub settings: Arc<Settings>,
}

#[derive(PartialEq)]
struct Key {
    options: lighting::Options,
    maps: lightmaps::Key,
    bakes: irradiance::Options,
    versions: Vec<(DocId, u64)>,
    revision: u64,
}

/// A frame can also be held during a temporary offscreen capture. Its map
/// and the texture references in its environment survive until it is dropped.
#[derive(Default)]
pub struct Frame {
    key: Option<Key>,
    map: Option<Arc<Map>>,
    environment: Arc<Environment>,
    capture_game: Option<bool>,
}

impl Frame {
    pub fn name(&self) -> Option<&str> {
        self.map.as_ref().map(|map| map.name.as_str())
    }
    pub fn count(&self) -> usize {
        self.map.as_ref().map_or(0, |m| m.geometry.parts.len())
    }
    pub fn bounds(&self) -> Option<BoundingBox> {
        self.map.as_ref()?.geometry.bounds()
    }
    pub fn lit(&self) -> bool {
        self.environment.selected.is_some()
    }
    fn same_map(&self, other: &Self) -> bool {
        match (&self.map, &other.map) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        }
    }
}

#[derive(Default)]
struct Cache {
    bank: Option<(u64, lighting::Bank)>,
    bakes: irradiance::Bank,
    maps: lightmaps::Bank,
}

pub struct Renderer {
    stage: Stage,
    assets: Arc<Assets>,
    preview: Arc<rendering::Preview>,
    cache: Mutex<Cache>,
    current: RwLock<Arc<Frame>>,
}

impl Renderer {
    pub fn new(stage: &Stage, assets: &Arc<Assets>) -> Arc<Self> {
        Arc::new(Self {
            preview: rendering::Preview::new(stage, assets),
            stage: stage.clone(),
            assets: assets.clone(),
            cache: Mutex::default(),
            current: RwLock::default(),
        })
    }
    pub fn preview(&self) -> &Arc<rendering::Preview> {
        &self.preview
    }
    pub fn current(&self) -> Arc<Frame> {
        self.current.read().clone()
    }
    pub fn frame_map(&self) {
        if let Some(bounds) = self.current().bounds() {
            editor::frame(&self.stage.viewport, bounds)
        }
    }
    /// Publish only after the caller has validated the edit and selection
    /// revisions. The draw thread updates geometry bindings in advance().
    pub fn install(&self, next: Arc<Frame>, frame: bool) {
        let mut current = self.current.write();
        if Arc::ptr_eq(&current, &next) {
            return;
        }
        if frame && !next.same_map(&current) {
            if let Some(bounds) = next.bounds() {
                editor::frame(&self.stage.viewport, bounds)
            }
        }
        self.preview.publish(next.environment.clone());
        *current = next;
        drop(current);
        self.stage.viewport.changed()
    }

    pub fn prepare(&self, cx: &TaskContext, request: Request) -> Result<Arc<Frame>> {
        let mut cache = self.cache.lock();
        cx.check()?;
        let previous = self.current();
        let game = self.stage.options.game;
        let settings = request.settings;
        let mut view = settings.viewport.clone();
        view.Viewport_Map_Lighting_Hours = request.hours;
        if let Some(is_game) = request.capture_game {
            view.Viewport_Render_Mode = i32::from(is_game);
        }
        let mut options = lighting::Options::from(&view);
        options.file = request.file.unwrap_or_default();
        let name = request.map.as_deref();
        let map = match name {
            Some(name) if request.reload || Some(name) != previous.name() => {
                let _loading = self.stage.changes.start_load();
                Some(Map::load(cx, self, &settings, name, request.reload)?)
            }
            Some(_) => previous.map.clone(),
            None => None,
        };
        // Only the Map Editor uses DS3's reduced map-lights-only mode.
        let features = Features::new(&view, game, false);
        let maps = lightmaps::Key::of(features, &view, map.iter().filter_map(|m| m.lightmaps.clone()));
        let mut versions = request.versions;
        let params = &request.params;
        versions.extend_from_slice(&params.versions);
        let key = Key {
            bakes: irradiance::Options::for_view(game, &view, features),
            options,
            maps,
            versions,
            revision: request.revision,
        };
        if !request.reload
            && previous.name() == name
            && previous.key.as_ref() == Some(&key)
            && request.capture_game == previous.capture_game
        {
            return Ok(previous);
        }

        let mut env = Environment::default();
        env.details.map = request.map.clone();
        env.details.maps.extend(request.map.clone());
        if request.reload {
            cache.bank = None
        }
        if supported(game) && (name.is_some() || !key.options.file.is_empty()) {
            if cache.bank.as_ref().is_none_or(|(version, _)| *version != request.revision) {
                let fresh = cx.read(|p| lighting::Bank::new(p.parts.get::<ProjectModel>()?, &settings))?;
                cache.bank = Some((request.revision, fresh));
            }
            let (_, bank) = cache.bank.as_mut().expect("lighting bank initialized");
            bank.set_overrides(request.overrides);
            env.details.catalog(bank, params, &key.options, name.into_iter().map(|n| (None, n)));
            let area = name.and_then(|map| params.area(map)).unwrap_or_default();
            // A picked document is already a specific weather file. Apply
            // weather overlays but don't replace it with another variant.
            let file = if key.options.file.is_empty() && !area.is_empty() {
                format!("{area}_0000")
            } else {
                key.options.file.clone()
            };
            env.selected = Some(bank.resolve_file(&area, file, &key.options, params));
        } else if let Some((_, bank)) = &mut cache.bank {
            bank.set_overrides([]);
        }
        let provider = Provider { stage: &self.stage, assets: &self.assets };
        let sources = map.as_ref().and_then(|m| m.sources.as_ref());
        env.irradiance = cache.bakes.prepare(
            cx,
            provider,
            irradiance::Request {
                sources: sources.map_or(&[], std::slice::from_ref),
                settings: &settings,
                sh: env.selected.as_ref().map_or(sb_io::Vector3::ONE, |l| l.light.sh_color),
                options: key.bakes,
                reload: request.reload,
            },
        )?;
        env.lightmaps = cache.maps.load(cx, provider, &key.maps, request.reload)?;
        cx.check()?;
        if !self.stage.viewport.is_open() {
            return Err(AppError::cancelled());
        }
        Ok(Arc::new(Frame { key: Some(key), map, environment: Arc::new(env), capture_game: request.capture_game }))
    }
}

pub fn params_current(params: &Parameters, p: &Project) -> bool {
    params.current(p)
}
