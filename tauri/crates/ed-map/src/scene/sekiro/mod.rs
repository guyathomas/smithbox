//! Display the view's Sekiro collision marks and grapple points. Proxies follow
//! their parent's transform and visibility without intercepting editor clicks.
mod sources;
pub(super) use sources::Sources;

use std::collections::HashMap;
use std::sync::Arc;

use super::{failed, walls::Geometry, Scene};
use crate::session;
use ed_preview::edges::{markers, Style};
use sb_contract::event::ViewChange;
use sb_contract::{AppError, DocId, Project, Result, TaskContext};
use sb_havok::HavokDocument;
use sb_io::Matrix4x4;
use sb_mapfiles::{Edge, NoJumpWall, Wall};
use sb_render::debug_primitives::{Primitive, PrimitiveLook, PrimitiveProxy, Shape};
use sb_render::scene_core::{DrawOrder, RenderSet};
use sb_settings::{RenderFilter, Settings};
use sb_viewport::DrawGroups;

#[derive(PartialEq)]
pub(super) struct Highlight {
    map: DocId,
    model: String,
    entry: usize,
}

/// Select one EDGE entry in all collision parts using the same file. Passing
/// None clears the view's highlight, including after the part has been deleted.
pub fn highlight_edge(project: &Project, view: u32, object: u32, selected: Option<usize>) -> Result<()> {
    let scene = super::tools::scene(project, view)?;
    let next = if let Some(entry) = selected {
        let drawn = scene.drawn.read();
        let item = drawn
            .objects
            .get(&object)
            .map(|held| &held.item)
            .ok_or_else(|| AppError::not_found("Missing collision part"))?;
        let model = item.model.as_deref().ok_or_else(|| AppError::not_found("Missing collision model"))?;
        Some(Highlight { map: item.map, model: model.to_ascii_lowercase(), entry })
    } else {
        None
    };
    let mut held = scene.edge_highlight.write();
    if *held != next {
        *held = next;
        drop(held);
        session::emit(project, view, ViewChange::Filter);
    }
    Ok(())
}

#[derive(Default)]
struct Input {
    id: u32,
    edge: Option<Arc<Edge>>,
    selected: Option<usize>,
    wall: Option<Arc<Wall>>,
    no_jump: Option<Arc<NoJumpWall>>,
    low: Option<Arc<HavokDocument>>,
    high: Option<Arc<HavokDocument>>,
    high_request: bool,
    request: bool,
}

fn same<T>(a: &Option<Arc<T>>, b: &Option<Arc<T>>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => Arc::ptr_eq(a, b),
        (None, None) => true,
        _ => false,
    }
}

impl PartialEq for Input {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
            && self.selected == other.selected
            && same(&self.edge, &other.edge)
            && same(&self.wall, &other.wall)
            && same(&self.no_jump, &other.no_jump)
            && same(&self.low, &other.low)
    }
}

#[derive(PartialEq)]
struct Look {
    edge: Style,
    walls: [[u8; 4]; 4],
    cells: bool,
    no_jump: bool,
}

impl From<&Settings> for Look {
    fn from(settings: &Settings) -> Self {
        let v = &settings.viewport;
        let walls = [
            v.Viewport_Wall_Fill_Color,
            v.Viewport_Wall_Other_Collision_Color,
            v.Viewport_Wall_None_Color,
            v.Viewport_Wall_NoJump_Color,
        ];
        let alpha = (255.0 * (v.Viewport_Wall_Alpha / 100.0)) as u8;
        Self {
            edge: Style::from(v),
            walls: walls.map(|c| [c.x as u8, c.y as u8, c.z as u8, alpha]),
            cells: settings.map_editor.MapEditor_Wall_Display_Cells,
            no_jump: settings.map_editor.MapEditor_Wall_Display_NoJump,
        }
    }
}

#[derive(Default)]
pub(super) struct Visuals {
    pub geometry: HashMap<u32, Arc<Geometry>>,
    pub surfaces: HashMap<u32, Arc<Vec<Geometry>>>,
    objects: HashMap<u32, Arc<[PrimitiveProxy]>>,
}
impl Visuals {
    #[cfg(test)]
    pub(super) fn looks(&self, id: u32, filter: RenderFilter) -> Vec<PrimitiveLook> {
        let Some(proxies) = self.objects.get(&id) else { return vec![] };
        proxies.iter().map(PrimitiveProxy::look).filter(|look| look.filter == filter).collect()
    }

    pub fn apply(&self, id: u32, world: Matrix4x4, visible: bool, groups: &Arc<DrawGroups>, ghost: bool) {
        let Some(objects) = self.objects.get(&id) else { return };
        let groups = groups.groups.is_some().then(|| groups.clone());
        for proxy in objects.iter() {
            let old = proxy.look();
            if old.world != world || old.visible != visible || old.groups != groups || old.out_of_focus != ghost {
                proxy.change(|look| {
                    look.world = world;
                    look.visible = visible;
                    look.groups = groups.clone();
                    look.out_of_focus = ghost;
                });
            }
        }
    }
}

#[derive(Clone)]
struct Loaded {
    // Pin the address used as a cache key. An edited collision owns a new document.
    _source: Arc<HavokDocument>,
    geometry: Option<Arc<Geometry>>,
    surfaces: Arc<Vec<Geometry>>,
}

#[derive(Default)]
pub(super) struct Cache {
    objects: HashMap<String, Option<Arc<Edge>>>,
    look: Option<Look>,
    geometry: HashMap<usize, Loaded>,
    meshes: HashMap<u32, (Input, Arc<[PrimitiveProxy]>)>,
}

impl Cache {
    pub fn prepare(
        &mut self,
        cx: &TaskContext,
        scene: &Scene,
        sources: Sources,
        settings: &Settings,
        reload: bool,
    ) -> Result<Visuals> {
        if reload {
            self.objects.clear();
            self.geometry.clear();
            self.meshes.clear();
        }
        let look = Look::from(settings);
        if self.look.as_ref() != Some(&look) {
            self.meshes.clear();
        }
        let mut visuals = Visuals::default();
        let mut geometry = HashMap::new();
        let mut pending = Vec::new();
        for input in sources.load(cx, &mut self.objects)? {
            cx.check()?;
            let id = input.id;
            let mut load = |doc: &Arc<HavokDocument>| {
                let key = Arc::as_ptr(doc) as usize;
                geometry
                    .entry(key)
                    .or_insert_with(|| {
                        if let Some(existing) = self.geometry.get(&key) {
                            return existing.clone();
                        }
                        let surfaces = match Geometry::all(doc) {
                            Ok(items) => items,
                            Err(e) => {
                                tracing::warn!("Invalid collision for {id}: {e}");
                                vec![]
                            }
                        };
                        Loaded {
                            _source: doc.clone(),
                            geometry: surfaces.first().cloned().map(Arc::new),
                            surfaces: Arc::new(surfaces),
                        }
                    })
                    .clone()
            };
            let loaded = input.low.as_ref().map(&mut load);
            if settings.map_editor.MapEditor_BasicFilter_EdgePoint {
                if let Some(hit) = input
                    .high
                    .as_ref()
                    .map(load)
                    .filter(|v| !v.surfaces.is_empty())
                    .or_else(|| loaded.clone().filter(|v| !v.surfaces.is_empty()))
                {
                    visuals.surfaces.insert(id, hit.surfaces);
                }
            }
            let low = loaded.and_then(|v| v.geometry);
            if let Some(low) = &low {
                visuals.geometry.insert(id, low.clone());
            }
            if let Some((_, prior)) = self.meshes.get(&id).filter(|(previous, _)| previous == &input) {
                visuals.objects.insert(id, prior.clone());
                continue;
            }
            let objects = proxies(scene, settings, &look, &input, low.as_deref())?;
            visuals.objects.insert(id, objects.clone());
            pending.push((id, (input, objects)));
        }
        cx.check()?;
        if !pending.is_empty() {
            scene.stage.card.resources.geometry.flush();
        }
        self.geometry = geometry;
        self.look = Some(look);
        self.meshes.extend(pending);
        self.meshes.retain(|id, _| visuals.objects.contains_key(id));
        Ok(visuals)
    }
}

fn proxies(
    scene: &Scene,
    settings: &Settings,
    look: &Look,
    input: &Input,
    geometry: Option<&Geometry>,
) -> Result<Arc<[PrimitiveProxy]>> {
    let stage = &scene.stage;
    let mut proxies = vec![];
    if let Some(edge) = &input.edge {
        for marker in markers(edge, input.selected) {
            let (pieces, shape) = look.edge.pieces(marker, false);
            for part in pieces {
                let proxy = scene
                    .markers
                    .add(
                        |set| match set {
                            RenderSet::Scene => &stage.scene,
                            RenderSet::Overlay => &stage.overlay,
                        },
                        part,
                        &settings.viewport,
                        &settings.graphics,
                        |appearance| {
                            appearance.visible = false;
                            appearance.shape = shape;
                            appearance.filter = RenderFilter::EdgePoint;
                            appearance.can_be_clicked = false;
                        },
                    )
                    .map_err(failed)?;
                proxies.push(proxy);
            }
        }
    }
    if let Some(geometry) = geometry {
        let cells = geometry
            .cells(input.wall.as_deref().filter(|_| look.cells), input.no_jump.as_deref().filter(|_| look.no_jump));
        let surfaces = [cells.walls, cells.other_collision_walls, cells.none, cells.no_jump];
        for (triangles, color) in surfaces.into_iter().zip(look.walls) {
            for chunk in triangles.chunks(10_000) {
                let shape = Shape::triangles(chunk.iter().copied());
                let primitive = Primitive::new(&stage.card.resources, &shape).map_err(failed)?;
                let material = PrimitiveLook {
                    visible: false,
                    order: DrawOrder::Transparent,
                    filter: RenderFilter::Wall,
                    can_be_clicked: false,
                    ..PrimitiveLook::new(color)
                };
                proxies.push(PrimitiveProxy::new(&stage.scene, &primitive, material));
            }
        }
    }
    Ok(proxies.into())
}
