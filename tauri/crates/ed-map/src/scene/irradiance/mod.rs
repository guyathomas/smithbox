//! Game-mode irradiance. Keep texture slots alive with the table that references
//! them. Switch tables atomically when the next pair of bakes has loaded.
mod files;
mod grid;
pub(super) mod preview;
mod sources;

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Weak};

use crate::lighting::volumes::{auto_exposure, Bakes, LoadedBake, VolumeBox};
use sb_contract::{ProjectType, Result, TaskContext};
use sb_io::Vector3;
use sb_project::project_model::{containers_game, read_options};
use sb_render::lighting::{LightVolumeRecord, LightVolumeTable};
use sb_render::scene_pipeline::{Features, LightVolumes};
use sb_settings::{Settings, ViewportSettings};

use super::failed;
#[derive(Clone, Copy)]
pub(super) struct Provider<'a> {
    pub stage: &'a sb_render::viewport_host::Stage,
    pub assets: &'a sb_render::editor::Assets,
}
use files::{Bake, Files};
use grid::Grid;
use sources::Region;
pub(super) use sources::Sources;

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Options {
    enabled: bool,
    all: bool,
    from: i32,
    to: i32,
    ratio: f32,
}

impl Options {
    pub fn of(game: ProjectType, settings: &ViewportSettings) -> Self {
        Self::for_view(game, settings, Features::new(settings, game, true))
    }

    pub fn for_view(game: ProjectType, settings: &ViewportSettings, features: Features) -> Self {
        let enabled = features.has_full_lighting() && settings.Viewport_GI_Enable;
        let bakes = Bakes::of(game, settings);
        let (to, ratio) = bakes.to.map_or((-1, 0.0), |(to, ratio)| (to as i32, ratio.clamp(0.0, 1.0)));
        let all = Bakes::follow_time(game, settings) && settings.Viewport_Map_Lighting_Load_All_Bakes;
        Self { enabled, all, from: bakes.from as i32, to, ratio }
    }
}

struct Ranked {
    record: LightVolumeRecord,
    priority: i32,
    size: f32,
}

impl Region {
    fn entry(self, options: Options, bake: &Bake, blend: Option<&Bake>) -> Option<Ranked> {
        let place = VolumeBox {
            volume: self.id,
            world: self.world,
            fade: self.fade,
            priority: self.priority,
            diffuse: self.diffuse,
            specular: self.specular,
        };
        let loaded = |bake: &Bake, number: i32| LoadedBake {
            bake: number as u32,
            textures: bake.slots(),
            voxels: [bake.counts.x, bake.counts.y, bake.counts.z].map(|n| n as u32),
            sh_luminance: bake.luminance,
        };
        let from = loaded(bake, options.from);
        let to =
            blend.filter(|_| options.ratio > 0. && options.to != options.from).map(|bake| loaded(bake, options.to));
        let record = place.record(&from, to.as_ref().map(|to| (to, options.ratio)))?;
        let (priority, size) = place.order();
        Some(Ranked { record, priority, size })
    }
}

pub(super) struct Volumes {
    table: LightVolumeTable,
    _bakes: Vec<Bake>,
    _grids: Vec<Arc<Grid>>,
}

impl Volumes {
    pub fn tables(&self) -> LightVolumes {
        self.table.volumes()
    }
}

#[derive(Default)]
pub(super) struct Bank {
    files: BTreeMap<String, Files>,
    grids: HashMap<usize, Weak<Grid>>,
}

pub(super) struct Request<'a> {
    pub sources: &'a [Arc<Sources>],
    pub settings: &'a Settings,
    pub sh: Vector3,
    pub options: Options,
    pub reload: bool,
}

impl Bank {
    pub fn prepare(&mut self, cx: &TaskContext, scene: Provider<'_>, request: Request<'_>) -> Result<Option<Volumes>> {
        let Request { sources, settings, sh, options, reload } = request;
        if reload {
            *self = Self::default();
        }
        self.files.retain(|name, _| sources.iter().any(|source| source.name == *name));
        self.grids.retain(|_, grid| grid.strong_count() != 0);
        if !options.enabled || sources.is_empty() {
            return Ok(None);
        }
        let provider = scene;
        let resources = &scene.stage.card.resources;
        let project = scene.assets.resources.default_pool().project();
        let read = read_options(containers_game(scene.stage.options.game)?, settings);
        let mut entries = Vec::new();
        let mut bakes = Vec::new();
        let mut grids = Vec::new();
        let mut luminances = Vec::new();
        for source in sources {
            cx.check()?;
            if !source.regions.is_empty() {
                let map = &source.name;
                let files = self.files.entry(map.clone()).or_insert_with(|| Files::scan(project, map, &read));
                files.load(cx, provider, map, &options, reload)?;
                for &region in &source.regions {
                    let Some(first) = Bake::of(provider, map, files, region.id, options.from) else {
                        continue;
                    };
                    let second = if options.to >= 0 && options.ratio > 0. && options.from != options.to {
                        Bake::of(provider, map, files, region.id, options.to)
                    } else {
                        None
                    };
                    if let Some(entry) = region.entry(options, &first, second.as_ref()) {
                        luminances.push(first.luminance.w);
                        entries.push(entry);
                        bakes.push(first);
                        bakes.extend(second);
                    }
                }
            }
            for (world, group) in &source.grids {
                cx.check()?;
                let key = Arc::as_ptr(group) as usize;
                let grid = if let Some(grid) = self.grids.get(&key).and_then(Weak::upgrade) {
                    grid
                } else {
                    let Some(grid) = Grid::load(&resources.textures, group.clone()).map(Arc::new) else {
                        continue;
                    };
                    self.grids.insert(key, Arc::downgrade(&grid));
                    grid
                };
                if let Some(entry) = grid.entry(world, entries.len(), sh) {
                    entries.push(entry);
                    grids.push(grid);
                }
            }
        }
        if entries.is_empty() {
            return Ok(None);
        }
        // Lower priority and larger boxes are accumulated first. Fine, nested
        // volumes then contribute over the coarse light at the same point.
        entries.sort_by(|a, b| a.priority.cmp(&b.priority).then_with(|| b.size.total_cmp(&a.size)));
        let data: Vec<_> = entries.into_iter().take(LightVolumeTable::CAPACITY).map(|e| e.record).collect();
        let exposure = auto_exposure(luminances.into_iter());
        let table = LightVolumeTable::new(resources, data.len()).map_err(failed)?;
        table.write(&data, exposure);
        Ok(Some(Volumes { table, _bakes: bakes, _grids: grids }))
    }
}

#[test]
fn bakes_wrap_to_midnight_and_allow_a_manual_pair() {
    let at = |hours| {
        let settings = ViewportSettings {
            Viewport_Map_Lighting: true,
            Viewport_Map_Lighting_Follow_Bakes: true,
            Viewport_Map_Lighting_Hours: hours,
            ..Default::default()
        };
        let bake = Options::of(ProjectType::ER, &settings);
        (bake.from, bake.to, bake.ratio)
    };
    assert_eq!(at(-0.75), (6, 0, 0.5));
    assert_eq!(at(27.0), (0, 1, 0.75));
    assert_eq!(at(18.0), (4, 5, 0.5));
    let s = ViewportSettings {
        Viewport_Map_Lighting: true,
        Viewport_Map_Lighting_Follow_Bakes: true,
        Viewport_Map_Lighting_Hours: 8.,
        Viewport_GI_Bake: 3,
        Viewport_GI_Bake_Blend: true,
        Viewport_GI_Blend_Bake: 4,
        ..Default::default()
    };
    let er = Options::of(ProjectType::ER, &s);
    assert_eq!((er.from, er.to), (2, -1));
    let ac6 = Options::of(ProjectType::AC6, &s);
    assert_eq!((ac6.from, ac6.to), (3, 4));
}
