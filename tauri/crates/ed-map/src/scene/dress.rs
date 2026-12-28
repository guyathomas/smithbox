//! What the objects show beside themselves: grass, the walls and ledges of Sekiro, and the fog in boxes. C#: the display halves of
//! `GrassBank`, `WallBank`, `EdgeBank` and `FogVolumeBank`, and the `Apply…` methods of `MsbEntity`.
//!
//! [`Wanted`] is read with the project. What isn't there yet is [asked](Asked) for and worked out on other threads by [`DressFiles`],
//! and an object [wears](Worn) it when it is [made](Made). Until then it keeps what it had.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::Arc;

use parking_lot::Mutex;
use rayon::prelude::*;
use sb_contract::{DocId, Project, ProjectType, Result, TaskContext};
use sb_havok::HavokDocument;
use sb_io::Vector3;
use sb_mapfiles::grass::Grass;
use sb_mapfiles::{Edge, NoJumpWall, Wall};
use sb_project::locators::{models, ResourceDescriptor};
use sb_project::project_model::ProjectModel;
use sb_project::vfs::VfsPath;
use sb_render::debug_primitives::{Marker, Markers, Primitive, PrimitiveLook, PrimitiveProxy, Shape};
use sb_render::flver_model::ModelResource;
use sb_render::fog::{FogBox, FogBoxLook, FogBoxSettings};
use sb_render::mesh_proxies::{MeshLook, MeshProxy, MeshScene, MeshSource};
use sb_render::resources::Resources;
use sb_render::scene_core::{DrawOrder, SceneResources, SelectableId};
use sb_render::textures::TextureResource;
use sb_settings::{RenderFilter, Settings};

use super::picture::MapPicture;
use super::shown::Seen;
use crate::companion_banks::CompanionFiles;
use crate::dressing::edges::{edge_markers, read_object_edges};
use crate::dressing::fog::{FogOfBox, MapFog};
use crate::dressing::gparams::StoredGparams;
use crate::dressing::grass::{grass_files, layers, read_grass, GrassLayer, GrassOfPart, GrassType, GrassTypes};
use crate::dressing::walls::{wall_cells, WallCells, WallGeometry};
use crate::havok_banks::{read_files, HavokFiles};
use crate::session::FileKind;

/// A buffer for more triangles than this is hard to find room for
const MOST_TRIANGLES: usize = 10_000;

/// What the objects should show beside themselves, as far as the filters show it
#[derive(Default)]
pub(super) struct Wanted {
    pub grass: HashMap<u32, GrassWanted>,
    pub walls: HashMap<u32, WallsWanted>,
    pub edges: HashMap<u32, EdgesWanted>,
    pub fog: HashMap<u32, FogBoxSettings>,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct GrassWanted {
    part: GrassOfPart,
    kinds: Vec<Option<GrassType>>,
    density: f32,
}

#[derive(Debug, Clone)]
pub(super) struct WallsWanted {
    map: DocId,
    /// `l10_00_00_00_000100.hkx.dcx`: the marks are those of the low collision
    file: String,
    /// Only an edited one. Others are read when they are needed.
    document: Option<Arc<HavokDocument>>,
    wall: Option<Arc<Wall>>,
    no_jump: Option<Arc<NoJumpWall>>,
    colors: WallColors,
}

/// Of the walls, those of other collisions, what is none, and where nobody can jump. `None` for what isn't shown.
type WallColors = [Option<[u8; 4]>; 4];

#[derive(Debug, Clone)]
pub(super) struct EdgesWanted {
    of: EdgesOf,
    /// Their colours and sizes
    settings: Arc<Settings>,
}

#[derive(Debug, Clone)]
enum EdgesOf {
    Collision(Arc<Edge>),
    Object(String),
}

fn is_same<T>(a: Option<&Arc<T>>, b: Option<&Arc<T>>) -> bool {
    a.map(Arc::as_ptr) == b.map(Arc::as_ptr)
}

impl PartialEq for WallsWanted {
    fn eq(&self, other: &Self) -> bool {
        (self.map, &self.file, self.colors) == (other.map, &other.file, other.colors)
            && is_same(self.document.as_ref(), other.document.as_ref())
            && is_same(self.wall.as_ref(), other.wall.as_ref())
            && is_same(self.no_jump.as_ref(), other.no_jump.as_ref())
    }
}

impl PartialEq for EdgesWanted {
    fn eq(&self, other: &Self) -> bool {
        let of = match (&self.of, &other.of) {
            (EdgesOf::Collision(a), EdgesOf::Collision(b)) => Arc::ptr_eq(a, b),
            (EdgesOf::Object(a), EdgesOf::Object(b)) => a == b,
            _ => false,
        };
        let look = |wanted: &Self| {
            let v = &wanted.settings.viewport;
            let sizes = (v.Viewport_Edge_Point_Size, v.Viewport_Edge_Segment_Radius);
            let colors = [
                v.Viewport_Edge_Grapple_Color,
                v.Viewport_Edge_Hang_Color,
                v.Viewport_Edge_Hug_Color,
                v.Viewport_Edge_Pull_Color,
            ];
            (sizes, colors)
        };
        of && (Arc::ptr_eq(&self.settings, &other.settings) || look(self) == look(other))
    }
}

impl Wanted {
    pub fn read(project: &Project, maps: &[MapPicture], settings: &Arc<Settings>, files: &DressFiles) -> Result<Self> {
        let shown = &settings.map_editor;
        let is_sekiro = project.parts.get::<ProjectModel>()?.descriptor.project_type == ProjectType::SDT;
        let mut wanted = Self::default();
        for map in maps {
            if shown.MapEditor_BasicFilter_Grass {
                wanted.read_grass(project, map, settings);
            }
            if shown.MapEditor_BasicFilter_EdgePoint && is_sekiro {
                wanted.read_edges(project, map, settings)?;
            }
            if shown.MapEditor_BasicFilter_Wall && is_sekiro {
                wanted.read_walls(project, map, settings)?;
            }
            if shown.MapEditor_BasicFilter_FogVolume {
                wanted.read_fog(project, map, settings, files)?;
            }
        }
        Ok(wanted)
    }

    fn read_grass(&mut self, project: &Project, map: &MapPicture, settings: &Settings) {
        // It comes when the params are loaded
        let Some(types) = GrassTypes::of(project) else { return };
        let mut known: HashMap<i32, Option<GrassType>> = HashMap::new();
        for (id, drawn) in &map.objects {
            let Some(part) = &drawn.dress.grass else { continue };
            let kinds = part.kinds.map(|kind| known.entry(kind).or_insert_with(|| types.get(kind)).clone());
            if kinds.iter().any(Option::is_some) {
                let density = settings.map_editor.MapEditor_Grass_Density;
                self.grass.insert(*id, GrassWanted { part: part.clone(), kinds: kinds.into(), density });
            }
        }
    }

    fn read_edges(&mut self, project: &Project, map: &MapPicture, settings: &Arc<Settings>) -> Result<()> {
        let files = project.parts.get::<CompanionFiles>()?.edges(map.map);
        for (id, drawn) in &map.objects {
            let Some(model) = drawn.dress.model.as_ref().filter(|model| model.len() > 1) else { continue };
            let of = match drawn.filter {
                RenderFilter::Collision => {
                    files.and_then(|files| files.find(&map.name, model)).cloned().map(EdgesOf::Collision)
                }
                _ => Some(EdgesOf::Object(model.to_ascii_lowercase())),
            };
            self.edges.extend(of.map(|of| (*id, EdgesWanted { of, settings: settings.clone() })));
        }
        Ok(())
    }

    fn read_walls(&mut self, project: &Project, map: &MapPicture, settings: &Settings) -> Result<()> {
        let Some(files) = project.parts.get::<CompanionFiles>()?.walls(map.map) else { return Ok(()) };
        let collision = project.parts.get::<HavokFiles>()?;
        let colors = wall_colors(settings);
        for (id, drawn) in map.objects.iter().filter(|(_, drawn)| drawn.filter == RenderFilter::Collision) {
            let Some(model) = &drawn.dress.model else { continue };
            let (Some(number), Some(map_number)) = (model.get(1..), map.name.get(1..)) else { continue };
            let (wall, no_jump) = (files.wall(model).cloned(), files.no_jump_wall(model).cloned());
            if number.is_empty() || (wall.is_none() && no_jump.is_none()) {
                continue;
            }
            let file = format!("l{map_number}_{number}.hkx.dcx");
            let edited = collision.find(map.map, FileKind::Collision, &file).filter(|file| file.is_added_or_changed());
            let document = edited.and_then(|file| file.document()).cloned();
            self.walls.insert(*id, WallsWanted { map: map.map, file, document, wall, no_jump, colors });
        }
        Ok(())
    }

    fn read_fog(&mut self, project: &Project, map: &MapPicture, settings: &Settings, files: &DressFiles) -> Result<()> {
        let boxes: Vec<(u32, i32)> =
            map.objects.iter().filter_map(|(id, drawn)| Some((*id, drawn.dress.fog.as_ref()?.id))).collect();
        if boxes.is_empty() {
            return Ok(());
        }
        let Some(fog) = MapFog::of(project, &files.gparams, &map.name, &settings.viewport)? else { return Ok(()) };
        let mut known: HashMap<i32, FogBoxSettings> = HashMap::new();
        for (id, row) in boxes {
            self.fog.insert(id, known.entry(row).or_insert_with(|| fog.settings(row)).clone());
        }
        Ok(())
    }
}

fn wall_colors(settings: &Settings) -> WallColors {
    let v = &settings.viewport;
    let opacity = (255.0 * (v.Viewport_Wall_Alpha / 100.0)) as u8;
    let color = |color: sb_settings::Vector3, is_shown: bool| {
        is_shown.then(|| {
            let [r, g, b] = [color.x, color.y, color.z].map(|part| part as u8);
            [r, g, b, opacity]
        })
    };
    let (cells, no_jump) =
        (settings.map_editor.MapEditor_Wall_Display_Cells, settings.map_editor.MapEditor_Wall_Display_NoJump);
    [
        color(v.Viewport_Wall_Fill_Color, cells),
        color(v.Viewport_Wall_Other_Collision_Color, cells),
        color(v.Viewport_Wall_None_Color, cells),
        color(v.Viewport_Wall_NoJump_Color, no_jump),
    ]
}

/// Something that has to be worked out for an object
pub(super) struct Asked {
    object: u32,
    /// Of this question. An answer to another one comes too late.
    number: u64,
    what: What,
}

enum What {
    Grass(GrassWanted),
    Walls(WallsWanted),
    Edges(EdgesWanted),
}

/// The answer
pub(super) struct Made {
    pub object: u32,
    number: u64,
    what: MadeOf,
}

enum MadeOf {
    Grass(Vec<GrassLayer>),
    Walls(WallCells),
    Edges(Option<Arc<Edge>>),
}

/// What it is made with, which the viewports of a project share
#[derive(Default)]
pub(super) struct DressFiles {
    pub gparams: Arc<StoredGparams>,
    /// Where the meshes for grass and the edges of objects are, by their names
    paths: Mutex<Option<Arc<HashMap<String, VfsPath>>>>,
    grass: Kept<String, Grass>,
    objects: Kept<String, Edge>,
    /// The collision that a file had when it was read. By the document, an edited one is another.
    geometry: Mutex<HashMap<(DocId, String), Geometry>>,
}

type Geometry = (Arc<HavokDocument>, Option<Arc<WallGeometry>>);

/// What was read once. `None` for what isn't there or can't be read.
struct Kept<K, T>(Mutex<HashMap<K, Arc<Once<T>>>>);

type Once<T> = std::sync::OnceLock<Option<Arc<T>>>;

impl<K, T> Default for Kept<K, T> {
    fn default() -> Self {
        Self(Mutex::default())
    }
}

impl<T> Kept<String, T> {
    fn get(&self, name: &str, read: impl FnOnce() -> Result<Option<T>>) -> Option<Arc<T>> {
        let place = self.0.lock().entry(name.to_owned()).or_default().clone();
        let read = || match read() {
            Ok(read) => read.map(Arc::new),
            Err(error) => {
                tracing::error!("{name}: {error}");
                None
            }
        };
        place.get_or_init(read).clone()
    }
}

impl DressFiles {
    pub fn new(gparams: Arc<StoredGparams>) -> Self {
        Self { gparams, ..Self::default() }
    }

    /// When a map was closed
    pub fn clear(&self) {
        self.grass.0.lock().clear();
        self.objects.0.lock().clear();
        self.geometry.lock().clear();
    }

    /// When files were saved, which can be some of these
    pub fn forget_saved(&self) {
        self.gparams.clear();
        *self.paths.lock() = None;
    }

    fn path(&self, project: &ProjectModel, name: &str) -> Option<VfsPath> {
        let paths = self.paths.lock().get_or_insert_with(|| Arc::new(grass_files(project))).clone();
        paths.get(&name.to_ascii_lowercase()).cloned()
    }

    /// On other threads. `then` is called on them for each answer.
    pub fn make(self: &Arc<Self>, cx: TaskContext, asked: Vec<Asked>, then: impl Fn(Made) + Send + Sync + 'static) {
        let files = self.clone();
        rayon::spawn(move || {
            let Ok(project) = cx.read(|project| project.parts.get::<ProjectModel>().cloned()) else { return };
            let (walls, others): (Vec<_>, Vec<_>) =
                asked.into_iter().partition(|asked| matches!(asked.what, What::Walls(_)));
            files.read_collision(&cx, &walls);
            let answer = |asked: Asked| {
                let what = match &asked.what {
                    What::Grass(wanted) => MadeOf::Grass(files.grass(&project, wanted)),
                    What::Edges(wanted) => MadeOf::Edges(files.edges(&project, wanted)),
                    What::Walls(wanted) => MadeOf::Walls(files.walls(wanted)),
                };
                then(Made { object: asked.object, number: asked.number, what });
            };
            walls.into_par_iter().chain(others).for_each(answer);
        });
    }

    fn grass(&self, project: &ProjectModel, wanted: &GrassWanted) -> Vec<GrassLayer> {
        let Some(path) = self.path(project, &wanted.part.file) else { return Vec::new() };
        let grass = self.grass.get(&wanted.part.file, || read_grass(project, &path));
        grass.map(|grass| layers(&grass, &wanted.kinds, wanted.density, wanted.part.seed)).unwrap_or_default()
    }

    fn edges(&self, project: &ProjectModel, wanted: &EdgesWanted) -> Option<Arc<Edge>> {
        match &wanted.of {
            EdgesOf::Collision(edge) => Some(edge.clone()),
            EdgesOf::Object(model) => {
                let path = self.path(project, model)?;
                self.objects.get(model, || read_object_edges(project, &path))
            }
        }
    }

    /// The editor doesn't read collision before it is needed
    fn read_collision(&self, cx: &TaskContext, walls: &[Asked]) {
        let mut missing: HashMap<DocId, Vec<String>> = HashMap::new();
        for asked in walls {
            let What::Walls(wanted) = &asked.what else { continue };
            match &wanted.document {
                Some(document) => self.add_geometry(wanted.map, &wanted.file, document),
                None => missing.entry(wanted.map).or_default().push(wanted.file.clone()),
            }
        }
        for (map, names) in missing {
            match read_files(cx, map, FileKind::Collision, Some(&names)) {
                Ok(found) => found.iter().for_each(|(name, document)| self.add_geometry(map, name, document)),
                Err(error) => tracing::error!("{error}"),
            }
        }
    }

    fn add_geometry(&self, map: DocId, name: &str, document: &Arc<HavokDocument>) {
        let key = (map, name.to_ascii_lowercase());
        if self.geometry.lock().get(&key).is_some_and(|(of, _)| Arc::ptr_eq(of, document)) {
            return;
        }
        let read = WallGeometry::read(document).unwrap_or_else(|error| {
            tracing::error!("{name}: {error}");
            None
        });
        self.geometry.lock().insert(key, (document.clone(), read.map(Arc::new)));
    }

    fn walls(&self, wanted: &WallsWanted) -> WallCells {
        let key = (wanted.map, wanted.file.to_ascii_lowercase());
        let geometry = self.geometry.lock().get(&key).and_then(|(_, geometry)| geometry.clone());
        let Some(geometry) = geometry else { return WallCells::default() };
        wall_cells(wanted.wall.as_deref(), wanted.no_jump.as_deref(), &geometry)
    }
}

/// What an object shows beside itself
#[derive(Default)]
pub(super) struct Worn {
    grass: Dressing<GrassWanted, MeshProxy>,
    walls: Dressing<WallsWanted, PrimitiveProxy>,
    edges: Dressing<EdgesWanted, PrimitiveProxy>,
    fog: Option<FogBox>,
}

struct Dressing<W, P> {
    /// What was asked for last, with the number of the question
    asked: Option<(W, u64)>,
    proxies: Vec<P>,
}

impl<W, P> Default for Dressing<W, P> {
    fn default() -> Self {
        Self { asked: None, proxies: Vec::new() }
    }
}

impl<W: Clone + PartialEq, P> Dressing<W, P> {
    fn ask(&mut self, object: u32, wanted: Option<&W>, what: impl FnOnce(W) -> What) -> Option<Asked> {
        static LAST: AtomicU64 = AtomicU64::new(0);
        let Some(wanted) = wanted else {
            *self = Self::default();
            return None;
        };
        if self.asked.as_ref().is_some_and(|(asked, _)| asked == wanted) {
            return None;
        }
        let number = LAST.fetch_add(1, Relaxed);
        self.asked = Some((wanted.clone(), number));
        Some(Asked { object, number, what: what(wanted.clone()) })
    }

    /// `None` if something else was asked for since
    fn answer(&self, number: u64) -> Option<&W> {
        self.asked.as_ref().filter(|(_, asked)| *asked == number).map(|(wanted, _)| wanted)
    }
}

pub(super) struct Maker<'a> {
    pub card: &'a SceneResources,
    pub scene: &'a Arc<MeshScene>,
    pub markers: &'a Markers,
    pub settings: &'a Settings,
    pub resources: &'a Resources,
}

impl Worn {
    pub fn ask(&mut self, object: u32, wanted: &Wanted) -> Vec<Asked> {
        if let (Some(fog), Some(settings)) = (&self.fog, wanted.fog.get(&object)) {
            if fog.look().settings != *settings {
                fog.change(|look| look.settings.clone_from(settings));
            }
        }
        let grass = self.grass.ask(object, wanted.grass.get(&object), What::Grass);
        let walls = self.walls.ask(object, wanted.walls.get(&object), What::Walls);
        let edges = self.edges.ask(object, wanted.edges.get(&object), What::Edges);
        grass.into_iter().chain(walls).chain(edges).collect()
    }

    /// `models` gets those of grass, which have to be loaded
    pub fn put(&mut self, made: Made, maker: &Maker, models: &mut Vec<ResourceDescriptor>) {
        match made.what {
            MadeOf::Grass(layers) if self.grass.answer(made.number).is_some() => {
                self.grass.proxies = layers.into_iter().map(|layer| maker.grass(made.object, layer, models)).collect();
            }
            MadeOf::Walls(cells) => {
                if let Some(wanted) = self.walls.answer(made.number) {
                    self.walls.proxies = maker.walls(&cells, &wanted.colors);
                }
            }
            MadeOf::Edges(edge) if self.edges.answer(made.number).is_some() => {
                self.edges.proxies = edge.map(|edge| maker.edges(&edge)).unwrap_or_default();
            }
            _ => {}
        }
    }

    pub fn add_fog(&mut self, object: u32, scene: &Arc<MeshScene>, shape: &Arc<Primitive>, seen: &Seen) {
        let look = FogBoxLook {
            world: seen.world,
            visible: seen.is_visible,
            filter: RenderFilter::FogVolume,
            groups: seen.groups.clone(),
            selects: Some(SelectableId(u64::from(object))),
            ..Default::default()
        };
        self.fog = Some(FogBox::new(scene, shape, look));
    }

    /// Its textures are asked for with this, so that they are loaded with those of the map
    pub fn set_fog(&mut self, of: Option<&FogOfBox>, resources: &Resources) {
        let texture = |name: Option<&String>| Some(resources.default_pool().find::<TextureResource>(name?));
        if let Some(fog) = &self.fog {
            fog.change(|look| {
                look.height_map = texture(of.and_then(|of| of.height_map.as_ref()));
                look.color_map = texture(of.and_then(|of| of.color_map.as_ref()));
            });
        }
    }

    pub fn show(&self, seen: &Seen) {
        for proxy in &self.grass.proxies {
            proxy.change(|look| {
                (look.world, look.visible, look.selected) = (seen.world, seen.is_visible, seen.is_selected);
                look.groups.clone_from(&seen.groups);
            });
        }
        for proxy in self.walls.proxies.iter().chain(&self.edges.proxies) {
            proxy.change(|look| {
                (look.world, look.visible) = (seen.world, seen.is_visible);
                look.groups.clone_from(&seen.groups);
            });
        }
        if let Some(fog) = &self.fog {
            fog.change(|look| {
                (look.world, look.visible) = (seen.world, seen.is_visible);
                look.groups.clone_from(&seen.groups);
            });
        }
    }

    #[cfg(test)]
    pub fn has_grass_model(&self) -> bool {
        !self.grass.proxies.is_empty() && self.grass.proxies.iter().all(MeshProxy::has_triangles)
    }

    /// The looks of grass, walls, edges, and the fog
    #[cfg(test)]
    pub fn looks(&self) -> (Vec<MeshLook>, [Vec<PrimitiveLook>; 2], Option<FogBoxLook>) {
        let grass = self.grass.proxies.iter().map(MeshProxy::look).collect();
        let others = [&self.walls.proxies, &self.edges.proxies];
        (
            grass,
            others.map(|proxies| proxies.iter().map(PrimitiveProxy::look).collect()),
            self.fog.as_ref().map(FogBox::look),
        )
    }
}

impl Maker<'_> {
    fn grass(&self, object: u32, layer: GrassLayer, models: &mut Vec<ResourceDescriptor>) -> MeshProxy {
        let pool = self.resources.default_pool();
        let asset = models::object(pool.project(), &layer.model);
        let look = MeshLook {
            instances: Some(layer.places),
            filter: RenderFilter::Grass,
            selects: Some(SelectableId(u64::from(object))),
            visible: false,
            ..Default::default()
        };
        let source = MeshSource::resource(&pool.find::<ModelResource>(&asset.name()));
        if !models.contains(&asset) {
            models.push(asset);
        }
        MeshProxy::new(self.scene, [source], look)
    }

    fn walls(&self, cells: &WallCells, colors: &WallColors) -> Vec<PrimitiveProxy> {
        let mut proxies = Vec::new();
        let kinds: [&[[Vector3; 3]]; 4] = [&cells.walls, &cells.of_others, &cells.none, &cells.no_jump];
        for (triangles, color) in kinds.into_iter().zip(colors) {
            let Some(color) = color else { continue };
            for triangles in triangles.chunks(MOST_TRIANGLES) {
                let shape = Primitive::new(self.card, &Shape::triangles(triangles.iter().copied()));
                let look = PrimitiveLook {
                    filter: RenderFilter::Wall,
                    order: DrawOrder::Transparent,
                    can_be_clicked: false,
                    visible: false,
                    ..PrimitiveLook::new(*color)
                };
                // Without room on the graphics card they aren't shown
                proxies.extend(shape.ok().map(|shape| PrimitiveProxy::new(self.scene, &shape, look)));
            }
        }
        proxies
    }

    fn edges(&self, edge: &Edge) -> Vec<PrimitiveProxy> {
        let settings = &self.settings.viewport;
        let mut proxies = Vec::new();
        for marker in edge_markers(edge, None) {
            let (color, is_cylinder) = (marker.color(settings), marker.is_line());
            let place = marker.place(settings);
            let line = Marker::Edge { is_cylinder, color, on_top: marker.is_selected };
            for kind in [line, Marker::EdgeFill { is_cylinder, color }] {
                let added = self.markers.add(
                    |_| self.scene,
                    kind,
                    settings,
                    &self.settings.graphics,
                    |look| {
                        (look.filter, look.visible) = (RenderFilter::EdgePoint, false);
                        look.can_be_clicked = false;
                        look.shape = place * look.shape;
                    },
                );
                proxies.extend(added.ok());
            }
        }
        proxies
    }
}
