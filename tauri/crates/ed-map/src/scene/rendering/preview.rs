//! Worker-owned GPARAM and irradiance caches. The drawing thread retains the
//! complete previous environment until the selected volume is ready.
use std::sync::Arc;

use parking_lot::{Mutex, RwLock};
use sb_contract::{DocId, ProjectType, Result, TaskContext};
use sb_render::editor::Assets;
use sb_render::scene_pipeline::LightTables;
use sb_render::viewport_host::{LightOptions, Stage, Surroundings};
use sb_scripts::Gparam;
use sb_settings::Settings;

use super::status::Page;
use crate::scene::environment::Environment;
use crate::scene::irradiance::{self, preview as volume, Provider};
use crate::scene::lighting::{Bank, Options, Parameters};

#[derive(PartialEq)]
struct Key {
    revision: u64,
    lighting: Options,
    map: String,
    size: f32,
    id: i32,
    bakes: irradiance::Options,
    versions: Vec<(DocId, u64)>,
    manual: bool,
}

#[derive(Default)]
struct Cache {
    bank: Option<Bank>,
    params: Option<Parameters>,
    volume: volume::Preview,
    current: Option<Key>,
}

pub struct Preview {
    pub(super) stage: Stage,
    assets: Arc<Assets>,
    cache: Mutex<Cache>,
    frame: RwLock<Arc<Environment>>,
    pub(in crate::scene) lamp_counts: Mutex<(usize, u32)>,
}

#[derive(Default)]
pub struct Frame(Arc<Environment>);

impl Frame {
    /// Called by the viewport owner in advance, on the drawing thread.
    pub fn refresh(&mut self, preview: &Preview) -> bool {
        let current = preview.frame.read();
        if Arc::ptr_eq(&current, &self.0) {
            return false;
        }
        self.0 = current.clone();
        true
    }

    pub fn surroundings(&self) -> Surroundings<'_> {
        Surroundings {
            lighting: self.0.selected.as_ref().map(|s| &s.light),
            tables: LightTables { volumes: self.0.irradiance.as_ref().map(|v| v.tables()), ..Default::default() },
            ..Default::default()
        }
    }
}

fn supported(game: ProjectType) -> bool {
    matches!(game, ProjectType::ER | ProjectType::NR | ProjectType::AC6)
}

fn resolve(chosen: &str, maps: &[String], has: impl Fn(&str) -> bool) -> Option<String> {
    [chosen, "m10_00_00_00"]
        .into_iter()
        .filter(|m| !m.is_empty())
        .find(|name| maps.iter().any(|m| m.eq_ignore_ascii_case(name)) || has(name))
        .map(str::to_ascii_lowercase)
        .or_else(|| maps.first().cloned())
}

/// Explicit GPARAM selection and unsaved documents in that editor only.
pub struct Selection {
    pub map: String,
    pub file: String,
    pub versions: Vec<(DocId, u64)>,
    pub overrides: Vec<(String, Arc<Gparam>)>,
}

impl Preview {
    pub fn lights(game: ProjectType) -> LightOptions {
        let enabled = supported(game);
        LightOptions { map: enabled, volumes: enabled }
    }

    pub fn new(stage: &Stage, assets: &Arc<Assets>) -> Arc<Self> {
        Arc::new(Self {
            stage: stage.clone(),
            assets: assets.clone(),
            cache: Mutex::default(),
            frame: RwLock::default(),
            lamp_counts: Mutex::default(),
        })
    }

    pub(in crate::scene) fn publish(&self, frame: Arc<Environment>) {
        *self.frame.write() = frame;
    }

    pub(super) fn status(&self) -> Page {
        let mut page = Page::of(&self.stage, &self.frame.read());
        (page.in_range, page.shaded) = *self.lamp_counts.lock();
        page
    }

    /// Refresh from the selected environment. Return the additional project documents
    /// the caller should listen to while the viewport is mounted.
    pub fn sync(&self, cx: &TaskContext, reload: bool, selection: Option<Selection>) -> Result<Vec<DocId>> {
        let game = self.stage.options.game;
        if selection.is_none() && !supported(game) {
            return Ok(vec![]);
        }
        let cache = &mut *self.cache.lock();
        cx.check()?;
        let revision = cx.read(|project| {
            if cache.params.as_ref().is_none_or(|p| !p.current(project)) {
                cache.params = Some(Parameters::of(project));
            }
            Ok(super::revision(project))
        })?;
        let settings = cx.shared().get::<Settings>();
        let v = &settings.viewport;
        let params = cache.params.as_ref().expect("parameters captured with snapshot");
        let mut lighting = Options::from(v);
        let mut versions = params.versions.clone();
        let manual = selection.is_some();
        let map = if let Some(selection) = &selection {
            lighting.file.clone_from(&selection.file);
            versions.extend_from_slice(&selection.versions);
            selection.map.clone()
        } else {
            lighting.file.clone_from(&v.Viewport_Environment_Lighting_File);
            v.Viewport_Environment_Map.clone()
        };
        let key = Key {
            revision,
            lighting,
            map,
            manual,
            versions,
            size: v.Viewport_Environment_Volume_Size,
            id: v.Viewport_Environment_Volume,
            bakes: irradiance::Options::of(game, v),
        };
        let docs = key.versions.iter().map(|(doc, _)| *doc).collect();
        if !reload && cache.current.as_ref() == Some(&key) {
            return Ok(docs);
        }
        let _load = self.stage.changes.start_load();
        let project = self.assets.resources.default_pool().project();
        if reload || cache.bank.is_none() || cache.current.as_ref().is_some_and(|old| old.revision != revision) {
            cache.bank = Some(cx.read(|project| {
                Bank::new(project.parts.get::<sb_project::project_model::ProjectModel>()?, &settings)
            })?);
        }
        let bank = cache.bank.as_mut().unwrap();
        bank.set_overrides(selection.map(|s| s.overrides).unwrap_or_default());
        let mut frame = Environment::default();
        let maps = volume::maps(project);
        let selected = if manual {
            (!key.map.is_empty()).then(|| key.map.clone()).or_else(|| key.lighting.file.get(..6).map(str::to_owned))
        } else {
            resolve(&key.map, &maps, |m| params.area(m).is_some_and(|a| bank.has(&format!("{a}_0000"))))
        };
        frame.details.maps = maps;
        frame.details.map = selected.clone();
        frame.details.catalog(bank, params, &key.lighting, selected.as_deref().into_iter().map(|m| (None, m)));
        if let Some(map) = selected {
            if let Some(area) = params.area(&map).filter(|_| manual || key.lighting.enabled) {
                frame.selected = Some(if manual && !key.lighting.file.is_empty() {
                    bank.resolve_file(&area, key.lighting.file.clone(), &key.lighting, params)
                } else {
                    bank.resolve(&area, &key.lighting, params)
                });
            }
            if supported(game) {
                let provider = Provider { stage: &self.stage, assets: &self.assets };
                let changed = cache.current.as_ref().is_none_or(|old| old.lighting.file != key.lighting.file);
                let (choice, volumes) = cache.volume.prepare(cx, provider, &map, &settings, reload || changed)?;
                frame.irradiance = volumes;
                frame.details.set_choice(choice);
            }
        }
        cx.check()?;
        *self.frame.write() = Arc::new(frame);
        cache.current = Some(key);
        self.stage.viewport.changed();
        Ok(docs)
    }
}

#[test]
fn environment_resolves_configured_map_then_default_then_first_volume() {
    let maps = vec!["m12_00_00_00".into(), "m15_00_00_00".into()];
    assert_eq!(resolve("M15_00_00_00", &maps, |_| false).as_deref(), Some("m15_00_00_00"));
    assert_eq!(resolve("missing", &maps, |m| m.starts_with("m10")).as_deref(), Some("m10_00_00_00"));
    assert_eq!(resolve("", &maps, |_| false).as_deref(), Some("m12_00_00_00"));
    assert_eq!(resolve("", &[], |_| false), None);
}
