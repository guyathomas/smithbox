//! What lights the maps of a viewport in Game mode: the light of one of them for all, and that around each place from light volumes,
//! probes and lightmaps. [`lighting`](crate::lighting) works it out.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

use parking_lot::Mutex;
use sb_containers::{unwrap_dcx, ReadOptions};
use sb_contract::{Project, ProjectType, Result};
use sb_fields::Value;
use sb_io::{Vector3, Vector4};
use sb_mapfiles::btpb::Group;
use sb_project::locators::textures;
use sb_project::project_model::ProjectModel;
use sb_project::vfs::VfsPath;
use sb_render::lighting::{LightVolumeRecord, LightVolumeTable, LightmapBinding, LightmapGlobals, LightmapTable};
use sb_render::resources::{AccessLevel, Handle, Kind, Kinds, Listener, Load, LoadOptions, Names, Pool, Use};
use sb_render::scene_pipeline::{ColorLuts, Features, LightTables, LightingProfile, LutFiles, MapLuts};
use sb_render::textures::{upload, TextureData, TextureKind, TextureResource, TextureSlot};
use sb_render::viewport_host::{Card, Surroundings};
use sb_settings::{Localization, Settings, ViewportSettings};

use super::picture::MapPicture;
use super::resources::MapResources;
use super::shown::PartLight;
use crate::dressing::gparams::StoredGparams;
use crate::entities::{Places, Role};
use crate::lighting::draw_params::{DrawParams, PartLighting, PartRows};
use crate::lighting::lightmaps::{area_of, AreaLightmaps, AtlasPlace, Lightmap, Piece, BLOODBORNE_MISSING_LIGHT};
use crate::lighting::probes::ProbeGrid;
use crate::lighting::volumes::{auto_exposure, has_volumes, BakedVolumes, Bakes, LoadedBake, VolumeBox};
use crate::lighting::{lighting_map, MapLight};
use crate::session::{EntityKind, FileKind, MapSession, OpenMap};

/// The state of a map that its probes and lightmaps are baked for
const BAKE: &str = "_0000";

/// What of a map has light around it
#[derive(Debug, Default)]
pub(super) struct LitPlaces {
    boxes: Vec<VolumeBox>,
    probes: Vec<ProbeGrid>,
    pieces: Vec<Piece>,
}

impl LitPlaces {
    /// `before` is how it was before a change
    pub fn read(project: &Project, map: &OpenMap, before: Option<&Self>) -> Result<Self> {
        let game = project.parts.get::<ProjectModel>()?.descriptor.project_type;
        let profile = LightingProfile::of(game);
        let places = Places::of(project, map);
        let mut found = Self::default();
        if has_volumes(game) {
            let regions = map.of_kind(EntityKind::Region);
            found.boxes = regions.filter_map(|(id, _)| VolumeBox::of(&places, game, id)).collect();
        }
        if profile.has_light_probes {
            for id in below_file(map, FileKind::BTPB) {
                let Some(group) = map.entity(id)?.data().downcast_ref::<Group>() else { continue };
                // They are large
                let known = before.and_then(|before| before.probes.iter().find(|grid| *grid.group == *group));
                let group = known.map_or_else(|| Arc::new(group.clone()), |known| known.group.clone());
                found.probes.extend(ProbeGrid::new(places.world_matrix(id)?, group));
            }
        }
        if profile.has_dol_lightmaps {
            let mut atlas = HashMap::new();
            for id in below_file(map, FileKind::BTAB) {
                if let Some(entry) = map.entity(id)?.data().downcast_ref::<sb_assets::BtabEntry>() {
                    // There is one for each part, with the name of one of its materials
                    atlas.entry(entry.part_name.to_ascii_lowercase()).or_insert_with(|| AtlasPlace {
                        id: entry.atlas_id,
                        scale_offset: Vector4::new(
                            entry.uv_scale.x,
                            entry.uv_scale.y,
                            entry.uv_offset.x,
                            entry.uv_offset.y,
                        ),
                    });
                }
            }
            let pieces = map.of_kind(EntityKind::Part).filter(|(_, entity)| entity.role() == Some(Role::MapPiece));
            for (id, _) in pieces {
                let model = match places.property(id, "ModelName") {
                    Some(Value::String(model)) => model,
                    _ => continue,
                };
                let name = match places.property(id, "Name") {
                    Some(Value::String(name)) => name.to_ascii_lowercase(),
                    _ => continue,
                };
                let atlas = atlas.get(&name).copied();
                found.pieces.push(Piece { object: id, model, atlas });
            }
        }
        Ok(found)
    }
}

/// The objects of the file beside a map that is for the usual state of the map
fn below_file(map: &OpenMap, kind: FileKind) -> Vec<u32> {
    let mut files = map.files().iter().filter(|file| file.kind == kind && file.node.is_some());
    let first = files.clone().next();
    let usual = files.find(|file| file.path.to_string().to_ascii_lowercase().contains(BAKE));
    usual.or(first).and_then(|file| file.node).map(|node| map.below(node)).unwrap_or_default()
}

/// The light of a map that is the same everywhere
#[derive(Debug, Default, PartialEq)]
pub(super) struct SceneLight {
    map: Option<MapLight>,
    /// Those of parts in Demon's Souls
    parts: PartLighting,
}

impl SceneLight {
    pub fn read(project: &Project, view: u32, settings: &ViewportSettings, gparams: &StoredGparams) -> Result<Self> {
        let model = project.parts.get::<ProjectModel>()?;
        let session = project.parts.get::<MapSession>()?;
        let maps: Vec<&OpenMap> = session.maps().iter().filter(|map| map.view() == view).collect();
        if !settings.Viewport_Map_Lighting {
            return Ok(Self::default());
        }
        if !LightingProfile::of(model.descriptor.project_type).has_draw_param_lighting {
            let Some(map) = lighting_map(project, maps.iter().map(|map| map.name()), settings)? else {
                return Ok(Self::default());
            };
            let map = MapLight::of(project, map, settings, |name| gparams.get(model, name))?;
            return Ok(Self { map, parts: PartLighting::default() });
        }
        let mut by_name = maps.clone();
        by_name.sort_by_key(|map| map.name().to_ascii_lowercase());
        for map in by_name {
            let Some(params) = DrawParams::of(project, map.name())? else { continue };
            let rows = params.chosen(map.derived(PartRows::of).most_used, settings);
            let is_per_part = settings.Viewport_Map_DrawParam_Per_Part && settings.Viewport_Map_DrawParam_Light_Row < 0;
            let parts = match is_per_part {
                true => PartLighting::of(project, &maps, (&params.area, rows.light))?,
                false => PartLighting::default(),
            };
            return Ok(Self { map: Some(params.resolve(rows)), parts });
        }
        Ok(Self::default())
    }

    /// The names of the textures of what is around
    fn cubes(&self) -> BTreeSet<&str> {
        let all = self.map.iter().map(|map| &map.lighting).chain(&self.parts.sets);
        let names = all.flat_map(|light| light.env.specular_textures.iter().chain([&light.env.diffuse_texture]));
        names.flatten().map(String::as_str).filter(|name| !name.is_empty()).collect()
    }
}

type Told = Box<dyn FnOnce() + Send>;

/// Files that are read once on another thread
struct Files<T>(Mutex<HashMap<String, File<T>>>);

struct File<T> {
    /// How it was before stays until it has been read again
    there: Option<Arc<T>>,
    /// Those that wait for a read that has begun, and its number
    reading: Option<(u64, Vec<Told>)>,
    is_old: bool,
    reads: u64,
}

impl<T> Default for Files<T> {
    fn default() -> Self {
        Self(Mutex::default())
    }
}

impl<T: Send + Sync + 'static> Files<T> {
    /// What is there now. `then` is called when there is something else.
    fn get(
        self: &Arc<Self>,
        name: &str,
        then: impl FnOnce() + Send + 'static,
        read: impl FnOnce() -> T + Send + 'static,
    ) -> Option<Arc<T>> {
        let mut files = self.0.lock();
        let file =
            files.entry(name.to_owned()).or_insert_with(|| File { there: None, reading: None, is_old: true, reads: 0 });
        if file.is_old {
            file.is_old = false;
            file.reads += 1;
            let (number, files, name) = (file.reads, self.clone(), name.to_owned());
            let waiting = file.reading.take().map(|(_, waiting)| waiting).unwrap_or_default();
            file.reading = Some((number, waiting));
            rayon::spawn(move || {
                let read = Arc::new(read());
                let told = {
                    let mut files = files.0.lock();
                    let Some(file) = files.get_mut(&name) else { return };
                    // Another read has begun since
                    if file.reading.as_ref().is_none_or(|(current, _)| *current != number) {
                        return;
                    }
                    file.there = Some(read);
                    file.reading.take().map(|(_, told)| told).unwrap_or_default()
                };
                told.into_iter().for_each(|then| then());
            });
        }
        if let Some((_, waiting)) = &mut file.reading {
            waiting.push(Box::new(then));
        }
        file.there.clone()
    }

    fn read_again(&self) {
        self.0.lock().values_mut().for_each(|file| file.is_old = true);
    }
}

/// The files that the viewports of a project share
#[derive(Default)]
pub(super) struct LightFiles {
    volumes: Arc<Files<BakedVolumes>>,
    /// By area. They are of the game and large, so they aren't read again.
    lightmaps: Arc<Files<AreaLightmaps>>,
    luts: Arc<Files<Option<Arc<ColorLuts>>>>,
}

impl LightFiles {
    /// When files were saved, which can be some of these
    pub fn forget_saved(&self) {
        self.volumes.read_again();
        self.luts.read_again();
    }
}

fn read_luts(project: &ProjectModel) -> Option<Arc<ColorLuts>> {
    let fs = project.files.fs();
    let read = |path: &str| -> sb_io::Result<Option<Vec<u8>>> {
        let Ok(path) = VfsPath::new(path) else { return Ok(None) };
        if !fs.exists(&path) {
            return Ok(None);
        }
        let bytes = fs.read(&path).map_err(|error| sb_io::Error::InvalidData(error.to_string()))?;
        Ok(Some(unwrap_dcx(&bytes, &ReadOptions::default())?.0.into_owned()))
    };
    let failed = |path: &str, error| tracing::error!("{path}: {error}");
    let files = LightingProfile::of(project.descriptor.project_type).luts;
    ColorLuts::load(files, read, failed).map(Arc::new)
}

/// A texture that stays loaded, and tells when it is there or another one
struct Held {
    handle: Handle<TextureResource>,
    _use: Use,
    _listener: Listener,
}

impl Held {
    fn new(pool: &Pool, name: &str, again: &Again) -> Self {
        let handle = pool.find::<TextureResource>(name);
        let again = again.clone();
        Self { _use: handle.acquire(), _listener: handle.listen(AccessLevel::default(), move |_| again()), handle }
    }

    /// Its number in the table of its kind
    fn index(&self, kind: TextureKind) -> Option<u16> {
        self.texture(kind).map(|texture| texture.slot.index())
    }

    fn texture(&self, kind: TextureKind) -> Option<Arc<TextureResource>> {
        self.handle.get().filter(|texture| texture.slot.kind() == kind)
    }
}

/// Has the viewport look at the light again, on whatever thread
type Again = Arc<dyn Fn() + Send + Sync>;

/// The textures of all volumes of a map at one time of day
struct Bake {
    volumes: HashMap<i32, [Held; 4]>,
    load: Load,
}

impl Bake {
    fn load(pool: &Pool, map: &str, bake: u32, volumes: &BakedVolumes, job: String, again: &Again) -> Self {
        let held = |volume| BakedVolumes::textures(map, volume, bake).map(|name| Held::new(pool, &name, again));
        let held = volumes.of_bake(bake).map(|volume| (volume, held(volume))).collect();
        let project = pool.project();
        let files = volumes.files.get(&bake).into_iter().flatten().filter_map(|file| file.container(project));
        let options = LoadOptions { kinds: Kinds::of(Kind::Texture), job: Some(job), ..Default::default() };
        let load = pool.load_containers(files.collect::<Vec<_>>(), &options);
        let again = again.clone();
        load.when_finished(move || again());
        Self { volumes: held, load }
    }

    fn of(&self, volume: i32, bake: u32, volumes: &BakedVolumes) -> Option<LoadedBake> {
        let [x, y, z, w] = self.volumes.get(&volume)?;
        let index = |held: &Held| held.index(TextureKind::Volume).map(u32::from);
        let size = x.texture(TextureKind::Volume)?.slot.texture()?.size();
        Some(LoadedBake {
            bake,
            textures: [index(x)?, index(y)?, index(z)?, index(w)?],
            voxels: [size.width, size.height, size.depth_or_array_layers],
            sh_luminance: volumes.infos.get(&(volume, bake))?.sh_luminance,
        })
    }
}

/// The lightmap of a map piece
struct PieceLight {
    lightmap: Lightmap,
    textures: [Held; 2],
    /// With the numbers of the textures that it was made with
    binding: Option<([u16; 2], Arc<LightmapBinding>)>,
}

impl PieceLight {
    fn update(&mut self, table: &LightmapTable) {
        let [color, direction] = &self.textures;
        let indexes = color.index(TextureKind::D2).zip(direction.index(TextureKind::D2)).map(|(a, b)| [a, b]);
        if self.binding.as_ref().map(|(of, _)| *of) != indexes {
            let entry = indexes.and_then(|indexes| Some((indexes, table.add(&self.lightmap.record(indexes))?)));
            self.binding = entry.map(|(indexes, entry)| (indexes, Arc::new(LightmapBinding::One(entry))));
        }
    }
}

type FindCube = Box<dyn Fn(&str) -> Option<u32> + Send + Sync>;

/// The light in a viewport
pub(super) struct Light {
    card: Arc<Card>,
    game: ProjectType,
    pool: Pool,
    texts: Arc<Localization>,
    files: Arc<LightFiles>,
    again: Again,
    scene: SceneLight,
    luts: Option<Arc<ColorLuts>>,
    /// The textures of what is around, and what finds them by their names
    cubes: HashMap<String, Held>,
    find_cube: FindCube,
    volumes: Option<LightVolumeTable>,
    has_volumes: bool,
    bakes: BTreeMap<(String, u32), Bake>,
    /// The times of day that are shown
    shown: Option<Bakes>,
    probes: Vec<(Arc<Group>, [TextureSlot; 4])>,
    lightmaps: Option<LightmapTable>,
    pieces: HashMap<u32, PieceLight>,
}

impl Light {
    pub fn new(resources: &MapResources, again: Again) -> Self {
        let pool = resources.resources.default_pool();
        Self {
            card: resources.card.clone(),
            game: pool.project().descriptor.project_type,
            pool: pool.clone(),
            texts: resources.texts.clone(),
            files: resources.light.clone(),
            again,
            scene: SceneLight::default(),
            luts: None,
            cubes: HashMap::new(),
            find_cube: Box::new(|_| None),
            volumes: None,
            has_volumes: false,
            bakes: BTreeMap::new(),
            shown: None,
            probes: Vec::new(),
            lightmaps: None,
            pieces: HashMap::new(),
        }
    }

    fn then(&self) -> impl FnOnce() + Send + 'static {
        let again = self.again.clone();
        move || again()
    }

    /// Call it before the models of maps are loaded: those files have the textures of what is around in Demon's Souls, and only what
    /// something has asked for is loaded of them. True if there are others of these than before.
    pub fn set_scene(&mut self, scene: SceneLight) -> bool {
        let names = scene.cubes();
        self.cubes.retain(|name, _| names.contains(name.as_str()));
        let new: Vec<&str> = names.into_iter().filter(|name| !self.cubes.contains_key(*name)).collect();
        let has_new = !new.is_empty();
        self.cubes.extend(new.into_iter().map(|name| (name.to_owned(), Held::new(&self.pool, name, &self.again))));
        let handles: HashMap<_, _> =
            self.cubes.iter().map(|(name, held)| (name.clone(), held.handle.clone())).collect();
        self.find_cube = Box::new(move |name| {
            let texture = handles.get(name)?.get()?;
            (texture.slot.kind() == TextureKind::Cube).then(|| texture.slot.index().into())
        });
        self.scene = scene;
        has_new
    }

    /// Makes the light around as the maps and settings are, as far as its files are there. Returns that of parts, for which `lights`
    /// says whose.
    pub fn update(&mut self, maps: &[MapPicture], settings: &Settings) -> HashMap<u32, PartLight> {
        let settings = &settings.viewport;
        let features = Features::new(settings, self.game, true);
        if self.scene.map.is_some() && self.has_luts() {
            let project = self.pool.project().clone();
            let read = self.files.luts.get("", self.then(), move || read_luts(&project));
            self.luts = read.and_then(|luts| (*luts).clone());
        }
        let is_drawn = settings.Viewport_Enable_Rendering;
        self.show_volumes(if is_drawn && features.has_full_lighting() { maps } else { &[] }, settings);
        self.show_lightmaps(if is_drawn && !features.map_lights_only { maps } else { &[] }, settings);
        let mut parts: HashMap<u32, PartLight> = HashMap::new();
        for (part, set) in &self.scene.parts.of_parts {
            parts.entry(*part).or_default().set = *set;
        }
        for (part, light) in &self.pieces {
            if let Some((_, binding)) = &light.binding {
                parts.entry(*part).or_default().lightmaps = Some(binding.clone());
            }
        }
        parts
    }

    fn has_luts(&self) -> bool {
        LightingProfile::of(self.game).luts != LutFiles::None
    }

    fn show_volumes(&mut self, maps: &[MapPicture], settings: &ViewportSettings) {
        let mut read = Vec::new();
        for map in maps.iter().filter(|map| !map.lit.boxes.is_empty()) {
            let (project, name) = (self.pool.project().clone(), map.name.clone());
            let volumes = self.files.volumes.get(&map.name, self.then(), move || BakedVolumes::read(&project, &name));
            read.extend(volumes.map(|volumes| (map, volumes)));
        }
        let wanted = Bakes::of(self.game, settings);
        let all = settings.Viewport_Map_Lighting_Load_All_Bakes && Bakes::follow_time(self.game, settings);
        let mut needed = BTreeSet::new();
        for (map, volumes) in &read {
            for bake in volumes.files.keys().copied().filter(|bake| all || wanted.numbers().any(|of| of == *bake)) {
                let key = (map.name.clone(), bake);
                if !self.bakes.contains_key(&key) {
                    let job = self.texts.format("MAP_GI_Load_Bake", &[&map.name, &bake]);
                    let load = Bake::load(&self.pool, &map.name, bake, volumes, job, &self.again);
                    self.bakes.insert(key.clone(), load);
                }
                needed.insert(key);
            }
        }
        // The one before stays until all of the next one is there
        let is_there = needed
            .iter()
            .filter(|(_, bake)| wanted.numbers().any(|of| of == *bake))
            .all(|key| self.bakes[key].load.is_finished());
        let shown = match self.shown {
            Some(shown) if !is_there && !shown.is_same_pair(wanted) => shown,
            _ => wanted,
        };
        self.shown = (!read.is_empty()).then_some(shown);
        let maps_there: BTreeSet<&str> = read.iter().map(|(map, _)| map.name.as_str()).collect();
        self.bakes.retain(|key, _| {
            needed.contains(key) || maps_there.contains(key.0.as_str()) && shown.numbers().any(|of| of == key.1)
        });

        let mut found = Vec::new();
        let mut luminances = Vec::new();
        for (map, volumes) in &read {
            let bake = |volume, bake| self.bakes.get(&(map.name.clone(), bake))?.of(volume, bake, volumes);
            for lit in &map.lit.boxes {
                let Some(from) = bake(lit.volume, shown.from) else { continue };
                let to = shown.to.and_then(|(to, amount)| Some((bake(lit.volume, to)?, amount)));
                if let Some(record) = lit.record(&from, to.as_ref().map(|(to, amount)| (to, *amount))) {
                    found.push((lit.order(), record));
                    luminances.push(from.sh_luminance.w);
                }
            }
        }
        self.add_probes(maps, &mut found);
        found.sort_by(|((a, large), _), ((b, larger), _)| a.cmp(b).then(larger.total_cmp(large)));
        self.has_volumes = !found.is_empty();
        if self.has_volumes && self.volumes.is_none() {
            match LightVolumeTable::new(&self.card.resources, LightVolumeTable::CAPACITY) {
                Ok(table) => self.volumes = Some(table),
                Err(error) => tracing::error!("light volumes: {error}"),
            }
        }
        if let Some(table) = &self.volumes {
            let records: Vec<_> = found.into_iter().map(|(_, record)| record).collect();
            table.write(&records, auto_exposure(luminances.into_iter()));
        }
    }

    fn add_probes(&mut self, maps: &[MapPicture], found: &mut Vec<((i32, f32), LightVolumeRecord)>) {
        let grids: Vec<&ProbeGrid> = maps.iter().flat_map(|map| &map.lit.probes).collect();
        self.probes.retain(|(group, _)| grids.iter().any(|grid| Arc::ptr_eq(&grid.group, group)));
        let color = self.scene.map.as_ref().map_or(Vector3::ONE, |map| map.lighting.sh_color);
        for (number, grid) in grids.into_iter().enumerate() {
            let known = self.probes.iter().position(|(group, _)| Arc::ptr_eq(&grid.group, group));
            let at = known.or_else(|| {
                self.probes.push((grid.group.clone(), self.probe_textures(grid)?));
                Some(self.probes.len() - 1)
            });
            let Some(at) = at else { continue };
            let textures = self.probes[at].1.each_ref().map(|slot| slot.index().into());
            found.extend(grid.record(number, textures, color).map(|record| (grid.order(), record)));
        }
    }

    fn probe_textures(&self, grid: &ProbeGrid) -> Option<[TextureSlot; 4]> {
        let make = |data: &TextureData| {
            let slot = self.card.resources.textures.reserve(TextureKind::Volume)?;
            let made = upload(&self.card.gpu, "light probes", data).map_err(|error| error.to_string());
            match made.and_then(|texture| slot.fill(texture).map_err(|error| error.to_string())) {
                Ok(()) => Some(slot),
                Err(error) => {
                    tracing::error!("light probes: {error}");
                    None
                }
            }
        };
        let slots: Vec<TextureSlot> = grid.textures().iter().map_while(make).collect();
        slots.try_into().ok()
    }

    fn show_lightmaps(&mut self, maps: &[MapPicture], settings: &ViewportSettings) {
        let profile = LightingProfile::of(self.game);
        let is_on = settings.Viewport_Map_Lightmaps && profile.has_dol_lightmaps;
        let mut there = HashMap::new();
        for map in maps.iter().filter(|map| is_on && !map.lit.pieces.is_empty()) {
            let Some(name) = area_of(&map.name) else { continue };
            let (project, area) = (self.pool.project().clone(), name.to_owned());
            let read = move || AreaLightmaps::read(&project, &area);
            let Some(area) = self.files.lightmaps.get(name, self.then(), read) else { continue };
            let mut new = BTreeSet::new();
            for piece in &map.lit.pieces {
                let Some(lightmap) = Lightmap::of(&area, &map.name, piece) else { continue };
                let known = self.pieces.remove(&piece.object).filter(|known| known.lightmap == lightmap);
                let light = known.unwrap_or_else(|| {
                    new.extend(lightmap.textures.iter().cloned());
                    let textures = lightmap.textures.each_ref().map(|name| Held::new(&self.pool, name, &self.again));
                    PieceLight { lightmap, textures, binding: None }
                });
                there.insert(piece.object, light);
            }
            if new.is_empty() {
                continue;
            }
            let file = textures::dol_lightmaps(&map.name).and_then(|file| file.container(self.pool.project()));
            let options = LoadOptions {
                kinds: Kinds::of(Kind::Texture),
                only: Some(Names::from_iter(new)),
                job: Some(self.texts.get("MAP_ResourceManager_Map_Textures").to_owned()),
                ..Default::default()
            };
            self.pool.load_containers(file.into_iter().collect::<Vec<_>>(), &options);
        }
        self.pieces = there;
        if !is_on {
            return;
        }
        if self.lightmaps.is_none() {
            match LightmapTable::new(&self.card.resources) {
                Ok(table) => self.lightmaps = Some(table),
                Err(error) => tracing::error!("lightmaps: {error}"),
            }
        }
        let Some(table) = &self.lightmaps else { return };
        let of_map = self.scene.map.as_ref().map(|map| &map.lighting);
        let intensity = profile.lightmap_scale * settings.Viewport_Map_Lightmap_Intensity.max(0.0);
        table.set_globals(LightmapGlobals {
            sharpness_offset: of_map.map_or(0.0, |light| light.dominant_sharpness_offset),
            color: of_map.map_or(Vector3::ONE, |light| light.dominant_color) * intensity,
            missing_light: if self.game == ProjectType::BB { BLOODBORNE_MISSING_LIGHT } else { 0.0 },
        });
        self.pieces.values_mut().for_each(|piece| piece.update(table));
    }

    pub fn surroundings(&self) -> Surroundings<'_> {
        let map = self.scene.map.as_ref();
        Surroundings {
            lighting: map.map(|map| &map.lighting),
            part_lighting: &self.scene.parts.sets,
            luts: self.luts.as_ref().zip(map).map(|(luts, map)| MapLuts { luts, area: &map.lut_area }),
            tables: LightTables {
                volumes: self.volumes.as_ref().filter(|_| self.has_volumes).map(LightVolumeTable::volumes),
                lights: None,
                lightmaps: self.lightmaps.as_ref().map_or(0, LightmapTable::start),
            },
            cube_texture: &self.find_cube,
            ..Default::default()
        }
    }
}

#[cfg(test)]
impl Light {
    /// The times of day that are loaded
    pub fn bakes(&self) -> Vec<u32> {
        let loaded = self.bakes.iter().filter(|(_, bake)| bake.load.is_finished());
        loaded.map(|((_, bake), _)| *bake).collect()
    }
}
