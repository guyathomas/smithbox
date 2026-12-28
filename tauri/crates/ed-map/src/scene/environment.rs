//! Keep the costly file work out of the project lock and off the presenter thread.
//! Only a change in files, lighting settings, regulation references or fog IDs needs a new result.
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use sb_contract::{DocId, Project, Result, TaskContext};
use sb_render::debug_primitives::FogVolumeSettings;
use sb_render::scene_pipeline::{Features, LightingProfile, MapLighting};
use sb_render::textures::{TextureKind, TextureResource};
use sb_settings::Settings;

use super::lighting::{Bank, Options, Parameters, Resolved};
use super::snapshot::{Object, Snapshot};
use super::Scene;
use super::{draw_param, irradiance, lightmaps};

type Cubes = Box<dyn Fn(&str) -> Option<u32> + Send + Sync>;

#[derive(Default)]
pub(super) struct Environment {
    pub details: super::rendering::Details,
    pub cubes: Option<Cubes>,
    pub lightmaps: Option<Arc<lightmaps::Bindings>>,
    pub irradiance: Option<irradiance::Volumes>,
    pub selected: Option<Resolved>,
    pub part_lighting: Vec<MapLighting>,
    pub part_sets: BTreeMap<u32, u8>,
    pub points: Vec<draw_param::Point>,
    volumes: BTreeMap<(DocId, i32), Arc<FogVolumeSettings>>,
}

impl Environment {
    pub fn volume(&self, item: &Object) -> Option<&Arc<FogVolumeSettings>> {
        self.volumes.get(&(item.map, item.fog.as_ref()?.id))
    }
}

#[derive(PartialEq)]
struct Key {
    options: Options,
    maps: Vec<(DocId, BTreeSet<i32>)>,
    versions: Vec<(DocId, u64)>,
    draw: draw_param::Options,
    parts: Vec<Arc<draw_param::Parts>>,
    bakes: irradiance::Options,
    sources: Vec<Arc<irradiance::Sources>>,
    lightmaps: lightmaps::Key,
}

#[derive(Default)]
pub(super) struct Cache {
    gparam_revision: u64,
    params: Option<Parameters>,
    draw: draw_param::Banks,
    irradiance: irradiance::Bank,
    lightmaps: lightmaps::Bank,
    bank: Option<Bank>,
    cached: Option<(Key, Arc<Environment>)>,
}

impl Cache {
    pub fn snapshot(&mut self, project: &Project, view: u32) -> Result<Snapshot> {
        let mut objects = Snapshot::of(project, view)?;
        let revision = super::rendering::revision(project);
        if revision != self.gparam_revision {
            self.bank = None;
            self.cached = None;
            self.gparam_revision = revision;
        }
        if self.params.as_ref().is_none_or(|p| !p.current(project)) {
            self.params = Some(Parameters::of(project));
        }
        if let Some(params) = &self.params {
            objects.docs.extend(params.versions.iter().map(|(id, _)| *id));
        }
        self.draw.refresh(project, &objects.maps);
        objects.docs.extend(self.draw.versions.iter().map(|(id, _)| *id));
        Ok(objects)
    }

    /// A panel can inspect the lighting of another loaded map without changing what lights the view.
    pub fn inspect(&mut self, map: &str) -> Option<Environment> {
        let (key, environment) = self.cached.as_ref()?;
        let bank = self.bank.as_mut()?;
        let params = self.params.as_ref()?;
        if !environment.details.maps.iter().any(|name| name == map) {
            return None;
        }
        let area = params.area(map)?;
        Some(Environment { selected: Some(bank.resolve(&area, &key.options, params)), ..Default::default() })
    }

    pub fn prepare(
        &mut self,
        cx: &TaskContext,
        scene: &Scene,
        snapshot: &Snapshot,
        settings: &Settings,
        reload: bool,
    ) -> Result<Arc<Environment>> {
        let params = self.params.as_ref().expect("parameters captured with snapshot");
        let options = Options::from(&settings.viewport);
        let key = Key {
            lightmaps: lightmaps::Key::of(
                Features::new(&settings.viewport, scene.stage.options.game, true),
                &settings.viewport,
                snapshot.maps.iter().filter_map(|map| map.lightmaps.clone()),
            ),
            bakes: irradiance::Options::of(scene.stage.options.game, &settings.viewport),
            sources: snapshot.maps.iter().filter_map(|m| m.irradiance.clone()).collect(),
            maps: snapshot.maps.iter().map(|map| (map.id, map.fog_ids.clone())).collect(),
            versions: params.versions.iter().chain(&self.draw.versions).copied().collect(),
            draw: draw_param::Options::from(&settings.viewport),
            parts: snapshot.maps.iter().filter_map(|m| m.draw.clone()).collect(),
            options: options.clone(),
        };
        if reload {
            self.bank = None;
            self.cached = None;
        } else if let Some((previous, environment)) = &self.cached {
            if previous == &key {
                return Ok(environment.clone());
            }
        }

        let mut environment = Environment::default();
        environment.details.maps = snapshot.maps.iter().map(|map| map.name.clone()).collect();
        let profile = LightingProfile::of(scene.stage.options.game);
        if profile.has_draw_param_lighting {
            self.draw.apply(&key.parts, &key.draw, options.enabled, &mut environment);
        } else if !snapshot.maps.is_empty() && profile.is_supported {
            if self.bank.is_none() {
                self.bank = Some(cx.read(|project| {
                    Bank::new(project.parts.get::<sb_project::project_model::ProjectModel>()?, settings)
                })?);
            }
            let bank = self.bank.as_mut().unwrap();
            environment.details.catalog(
                bank,
                params,
                &options,
                snapshot.maps.iter().map(|m| (Some(m.id), m.name.as_str())),
            );
            if options.enabled {
                let maps = snapshot.maps.iter().map(|m| m.name.as_str());
                if let Some((name, area)) = bank.area_for_view(params, maps, &options) {
                    environment.details.map = Some(name);
                    environment.selected = Some(bank.resolve(&area, &options, params));
                }
            }
            for map in &snapshot.maps {
                cx.check()?;
                if map.fog_ids.is_empty() {
                    continue;
                }
                let Some(area) = params.area(&map.name) else { continue };
                let volumes = bank.fog(&area, &map.fog_ids, &options);
                for (id, settings) in volumes {
                    environment.volumes.insert((map.id, id), Arc::new(settings));
                }
            }
        }
        if let Some(scene_light) = &environment.selected {
            let pool = scene.assets.resources.default_pool();
            let mut cubes = BTreeMap::new();
            for light in std::iter::once(&scene_light.light).chain(&environment.part_lighting) {
                let env = &light.env;
                for name in std::iter::once(&env.diffuse_texture).chain(&env.specular_textures).flatten() {
                    cubes.entry(name.clone()).or_insert_with(|| {
                        let handle = pool.find::<TextureResource>(name);
                        (handle.acquire(), handle)
                    });
                }
            }
            if !cubes.is_empty() {
                environment.cubes = Some(Box::new(move |name| {
                    let texture = cubes.get(name)?.1.get()?;
                    (texture.slot.kind() == TextureKind::Cube).then(|| texture.slot.index().into())
                }));
            }
        }
        let provider = irradiance::Provider { stage: &scene.stage, assets: &scene.assets };
        environment.irradiance = self.irradiance.prepare(
            cx,
            provider,
            irradiance::Request {
                sources: &key.sources,
                settings,
                sh: environment.selected.as_ref().map_or(sb_io::Vector3::ONE, |l| l.light.sh_color),
                options: key.bakes,
                reload,
            },
        )?;
        environment.lightmaps = self.lightmaps.load(cx, provider, &key.lightmaps, reload)?;
        let result = Arc::new(environment);
        self.cached = Some((key, result.clone()));
        Ok(result)
    }
}
