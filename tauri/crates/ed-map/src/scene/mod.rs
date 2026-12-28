//! Map Editor viewports, shared by the object lists and tools. Each canvas has its own
//! presenter and camera. The canvases in a view share maps, selection and resource pools.
mod animation;
mod assets;
pub mod backdrop;
pub mod capture;
mod character;
pub mod display;
mod draw;
mod draw_param;
mod dressing;
#[cfg(test)]
#[path = "tests/dressing.rs"]
mod dressing_tests;
mod environment;
pub mod gparam;
mod grass;
mod groups;
mod icons;
mod irradiance;
mod light_files;
#[cfg(test)]
#[path = "tests/light.rs"]
mod light_tests;
pub mod lighting;
mod lightmaps;
mod lights;
mod owner;
mod prefabs;
pub mod rendering;
mod sekiro;
mod slicing;
mod snapshot;
mod tools;
pub mod walls;

use parking_lot::{Mutex, RwLock};
use sb_contract::{AppError, DocId, Project, ProjectId, Registry, Result, TaskContext};
use sb_io::Vector3;
use sb_project::project_model::ProjectModel;
use sb_render::debug_primitives::{Markers, PrimitiveProxy};
use sb_render::editor::{self, Assets};
use sb_render::presenter::ViewportId;
use sb_render::viewport_host::{LightOptions, Stage, ViewportOptions};
use sb_settings::Settings;
use sb_viewport::GridEditor;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::Arc;
use ts_rs::TS;

use crate::session::{self, MapViews, EDITOR};
use draw::{Changes, Drawn};
pub use groups::{draw_groups, group_owner};
use owner::Owner;
pub use sekiro::highlight_edge;
pub(crate) use tools::close_view;
pub use tools::{
    cursor, frame, local_bounds, object_models, placement, remove_tools, resources, set_display_groups,
    set_display_mask, set_draw_groups, set_layer_visible, set_overlay, set_tools, set_visible, snap_depth, stage,
    tool_visible, Cursor, Handles, ObjectModel, Overlay, ToolTarget, Tools,
};
use tools::{Layer, Toolbox, Views};

pub fn register(r: &mut Registry) {
    r.service::<dyn sb_contract::services::ProjectExtension>(Arc::new(light_files::Extension));
    rendering::register(r);
    r.task("map/viewport/open", open);
    r.task("map/viewport/sync", sync);
    r.task("map/viewport/poses", animation::play);
    r.edit("map/viewport/focus", focus);
    r.query("map/viewport/look-as", look_as);
    r.query("map/viewport/frame", frame_map);
    r.edit("map/viewport/region", region);
    r.query("map/viewport/icons", icons::page);
    slicing::register(r);
}

#[derive(Debug, Deserialize, TS)]
struct OpenMapViewport {
    view: u32,
}
#[derive(Debug, Deserialize, TS)]
struct DrawMap {
    viewport: ViewportId,
    reload: bool,
}
#[derive(Debug, Deserialize, TS)]
enum FrameScope {
    All,
    Active,
    Selection,
}
#[derive(Debug, Deserialize, TS)]
struct FrameMap {
    viewport: ViewportId,
    scope: FrameScope,
}
#[derive(Debug, Deserialize, TS)]
struct ShowRegion {
    viewport: ViewportId,
    name: Option<String>,
    shown: bool,
}

#[derive(Debug, Default, Serialize, TS)]
pub struct MapPicture {
    pub docs: Vec<DocId>,
    pub active: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub alias: Option<String>,
    pub maps: u32,
    pub objects: u32,
    pub visible: u32,
    pub meshes: u32,
    pub labels: Vec<MapLabel>,
    pub regions: Vec<RegionFilter>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct MapLabel {
    text: String,
    position: [f32; 3],
    selected: bool,
}

impl MapLabel {
    fn new(position: Vector3, text: String, selected: bool) -> Self {
        Self { position: [position.x, position.y, position.z], text, selected }
    }
}

#[derive(Debug, Serialize, TS)]
pub struct RegionFilter {
    name: String,
    count: u32,
    shown: bool,
}

#[derive(Default)]
struct Loader {
    environment: environment::Cache,
    grass: grass::Cache,
    prefabs: prefabs::Cache,
    sekiro: sekiro::Cache,
}
struct Scene {
    stage: Stage,
    playback: ed_preview::clips::Playback,
    animation: Arc<ed_preview::animation::Controller>,
    assets: Arc<Assets>,
    lamp_counts: Mutex<(usize, u32)>,
    markers: Markers,
    placement_orb: Mutex<Option<PrimitiveProxy>>,
    project: ProjectId,
    view: u32,
    loading: Mutex<Loader>,
    edge_highlight: RwLock<Option<sekiro::Highlight>>,
    drawn: RwLock<Drawn>,
    tools: Arc<Toolbox>,
    overlays: RwLock<BTreeMap<String, Layer>>,
    cursor: Mutex<Option<Cursor>>,
    slice: RwLock<slicing::Plane>,
    icons: icons::State,
}

fn failed(error: impl std::fmt::Display) -> AppError {
    AppError::internal(error.to_string())
}

/// A disconnected viewport for one capture when no panel is mounted.
/// The caller owns this lease and releases it with editor::release.
pub fn open_capture(cx: &TaskContext, view: u32) -> Result<ViewportId> {
    open_view(cx.clone(), OpenMapViewport { view }, false)
}

fn open(cx: TaskContext, args: OpenMapViewport) -> Result<ViewportId> {
    open_view(cx, args, true)
}

/// Before the desktop releases an outgoing panel, keep its take and disarm tools that capture a click.
pub fn retire_viewport(project: &mut Project, id: ViewportId) {
    ed_preview::clips::preserve_recording(project, id);
    if let Some(view) = editor::last_retiring_view(project, id, EDITOR) {
        capture::close(project, view);
    }
}

fn open_view(cx: TaskContext, args: OpenMapViewport, interactive: bool) -> Result<ViewportId> {
    let (game, tools, instance) = cx.edit(|project| {
        let instance = project.parts.get::<MapViews>()?.get(args.view)?.instance();
        let game = project.parts.get::<ProjectModel>()?.profile.project_type;
        Ok((game, project.parts.get_or_default::<Views>().tools.entry(args.view).or_default().clone(), instance))
    })?;
    let project = cx.project()?;
    let options = ViewportOptions {
        editor: EDITOR,
        game,
        grids: Some(GridEditor::Map),
        lights: LightOptions { map: true, volumes: true },
    };
    let id = editor::open_view(&cx, options, args.view, |stage, assets| {
        let scene = Arc::new(Scene {
            stage: stage.clone(),
            playback: ed_preview::clips::Playback::default(),
            animation: ed_preview::animation::Controller::new(stage),
            markers: Markers::new(&assets.card.resources),
            placement_orb: Mutex::default(),
            project,
            view: args.view,
            assets,
            loading: Mutex::default(),
            edge_highlight: RwLock::default(),
            drawn: RwLock::default(),
            tools,
            overlays: RwLock::default(),
            cursor: Mutex::default(),
            slice: RwLock::default(),
            icons: Default::default(),
            lamp_counts: Default::default(),
        });
        (Owner::new(scene.clone()), scene)
    })?;
    let linked = cx.edit(|project| {
        let scene = editor::state::<Scene>(project, id)?;
        if project.parts.get::<MapViews>()?.get(args.view)?.instance() != instance {
            return Err(AppError::not_found("The map view was closed while loading the viewport"));
        }
        // A detached capture has no recorder UI and cannot adopt an unsaved camera take.
        if interactive {
            ed_preview::clips::attach(project, id, &scene.stage.viewport, clip_placement, &scene.playback);
        }
        ed_preview::animation::attach(project, id, &scene.animation);
        let panels = project.parts.get_or_default::<Views>().open.entry(args.view).or_default();
        panels.retain(|entry| entry.strong_count() > 0);
        panels.push(Arc::downgrade(&scene));
        tools::attach_placement_orb(&scene);
        Ok(id)
    });
    if linked.is_err() {
        let _ = cx.uncancellable().edit(|project| editor::release(project, id));
    }
    linked
}

fn clip_placement(project: &Project, viewport: ViewportId, wanted: Option<&str>) -> Result<(String, sb_io::Matrix4x4)> {
    use crate::entities::Places;
    let scene = editor::state::<Scene>(project, viewport)?;
    let current = project.parts.get::<MapViews>()?.get(scene.view)?.map();
    let session = project.parts.get::<session::MapSession>()?;
    let candidate = |name: &str| session.find(name).filter(|map| map.view() == scene.view);
    let map = match wanted {
        Some(name) => candidate(name),
        None => current.and_then(candidate).or_else(|| session.maps().iter().find(|map| map.view() == scene.view)),
    };
    match map {
        Some(map) => Ok((map.name().to_owned(), Places::of(project, map).world_matrix(map.root())?)),
        None => Ok((String::new(), sb_io::Matrix4x4::IDENTITY)),
    }
}

fn sync(cx: TaskContext, args: DrawMap) -> Result<MapPicture> {
    synchronize_scene(cx, args, false)
}

fn synchronize_scene(cx: TaskContext, args: DrawMap, capture: bool) -> Result<MapPicture> {
    let scene = cx.read(|project| editor::state::<Scene>(project, args.viewport))?;
    scene.assets.refresh_materials(&cx, capture)?;
    let mut loader = scene.loading.lock();
    cx.check()?;
    let settings = cx.shared().get::<Settings>();
    let (mut snapshot, marks, jump) = cx.read(|project| {
        let mut snapshot = loader.environment.snapshot(project, scene.view)?;
        loader.grass.snapshot(project, &mut snapshot);
        loader.prefabs.snapshot(project, &snapshot);
        let marks = sekiro::Sources::of(
            project,
            scene.stage.options.game,
            &snapshot,
            &settings,
            scene.edge_highlight.read().as_ref(),
        );
        Ok((snapshot, marks, project.parts.get::<MapViews>()?.needs_frame(scene.view)))
    })?;
    if args.reload {
        scene.animation.clear_library();
    }
    let opening = if settings.map_editor.MapEditor_Hold_Idle_Poses_On_Load {
        let drawn = scene.drawn.read();
        snapshot.maps.iter().filter(|map| !drawn.has_map(map.id)).map(|map| map.id).collect()
    } else {
        std::collections::HashSet::new()
    };
    let _loading = scene.stage.changes.start_load();
    let environment = loader.environment.prepare(&cx, &scene, &snapshot, &settings, args.reload)?;
    snapshot.grass = loader.grass.prepare(&cx, &scene, &snapshot, &settings, args.reload)?;
    snapshot.prefabs = loader.prefabs.prepare(&cx, &scene, &snapshot, &settings, args.reload)?;
    snapshot.sekiro = loader.sekiro.prepare(&cx, &scene, marks, &settings, args.reload)?;
    let picture = Changes::run(&scene, &cx, snapshot, &settings, args.reload, environment)?;
    if let Some(jump) = jump {
        cx.edit(|project| frame_jump(project, args.viewport, &scene, jump))?;
    }
    if !opening.is_empty() {
        animation::apply(&cx, &scene, Some(&opening), animation::Scope::Assets, true)?;
    }
    Ok(picture)
}

/// ApplyViewportFrame runs after the linked object's geometry is ready. Other canvases, ordinary selections,
/// repeated syncs and an old draw that finished after another click must leave the camera alone.
fn frame_jump(project: &mut Project, viewport: ViewportId, scene: &Scene, jump: crate::page::MapJump) -> Result<()> {
    if editor::lookup(project, EDITOR, scene.view).ok() != Some(viewport)
        || project.parts.get::<MapViews>()?.needs_frame(scene.view) != Some(jump)
    {
        return Ok(());
    }
    let map = project.parts.get::<session::MapSession>()?.map_of(jump.object)?;
    let bounds = if map.root() == jump.object {
        let center = crate::entities::Places::of(project, map).world_matrix(jump.object)?.translation();
        let extent = Vector3::new(10.0, 10.0, 10.0);
        Some(sb_viewport::BoundingBox::new(center - extent, center + extent))
    } else {
        scene.drawn.read().objects.get(&jump.object).and_then(|held| held.bounds())
    };
    if let Some(bounds) = bounds {
        editor::frame(&scene.stage.viewport, bounds);
    }
    project.parts.get_mut::<MapViews>()?.mark_framed();
    Ok(())
}

/// Bring the open view up to date before requesting a settled capture.
/// The returned bounds are those of Frame All. Pending GPU work is
/// finished by the viewport's capture queue.
pub fn synchronize(cx: &TaskContext, view: u32) -> Result<Option<sb_viewport::BoundingBox>> {
    let viewport = cx.read(|p| editor::lookup(p, EDITOR, view))?;
    synchronize_scene(cx.clone(), DrawMap { viewport, reload: false }, true)?;
    cx.read(|p| {
        let scene = editor::state::<Scene>(p, viewport)?;
        let bounds = scene.drawn.read().bounds(None, &[]);
        Ok(bounds)
    })
}

fn focus(project: &mut Project, viewport: ViewportId) -> Result<()> {
    // Only the map editor can opt its canvases into explicit focus.
    let scene = editor::state::<Scene>(project, viewport)?;
    editor::focus(project, viewport)?;
    if project.shared.get::<Settings>().map_editor.DisplayPlacementOrb {
        if let Some(panels) = project.parts.get::<Views>()?.open.get(&scene.view) {
            for panel in panels.iter().filter_map(std::sync::Weak::upgrade) {
                panel.stage.viewport.changed();
            }
        }
    }
    Ok(())
}

#[derive(Debug, Deserialize, TS)]
struct LookAsViewport {
    viewport: ViewportId,
    other: ViewportId,
    view: sb_viewport::PresetView,
}

/// AddAxisViews copies the source focus and scale, then turns the new camera along an axis.
fn look_as(project: &Project, args: LookAsViewport) -> Result<()> {
    let target = editor::state::<Scene>(project, args.viewport)?;
    let source = editor::state::<Scene>(project, args.other)?;
    if target.view != source.view || args.viewport == args.other {
        return Err(AppError::invalid("Choose another viewport of this map view"));
    }
    let from = source.stage.viewport.camera();
    target.stage.viewport.move_camera(move |order| {
        let camera = &mut *order.camera;
        camera.transform = from.transform;
        camera.focus_distance = from.focus_distance;
        camera.orthographic_size = from.orthographic_size;
        camera.view_mode = from.view_mode;
        camera.set_view_mode(sb_viewport::ViewMode::Orthographic, order.settings);
        camera.set_preset_view(args.view, order.settings);
    });
    Ok(())
}

fn frame_map(project: &Project, args: FrameMap) -> Result<()> {
    let scene = editor::state::<Scene>(project, args.viewport)?;
    let drawn = scene.drawn.read();
    let bounds = match args.scope {
        FrameScope::Selection if drawn.selected.is_empty() => None,
        FrameScope::Selection => drawn.bounds(None, &drawn.selected),
        FrameScope::Active => drawn.active.and_then(|map| drawn.bounds(Some(map), &[])),
        FrameScope::All => drawn.bounds(None, &[]),
    };
    if let Some(bounds) = bounds {
        editor::frame(&scene.stage.viewport, bounds);
    }
    Ok(())
}

fn region(project: &mut Project, args: ShowRegion) -> Result<()> {
    use session::EntityKind::{DS2EventLocation, Region};

    let scene = editor::state::<Scene>(project, args.viewport)?;
    // RegionFilters.cs sets EditorVisible on the existing objects. This also
    // updates the contents list, new canvases, and the list's Show All command.
    let mut objects = Vec::new();
    let maps = project.parts.get::<session::MapSession>()?.maps();
    for map in maps.iter().filter(|map| map.view() == scene.view) {
        for &id in map.objects() {
            if !matches!(map.entity(id)?.kind(), Region | DS2EventLocation) {
                continue;
            }
            if let Some(name) = &args.name {
                if map.type_name(id)? != *name {
                    continue;
                }
            }
            objects.push(id);
        }
    }
    crate::page::set_objects_visible(project, scene.view, &objects, Some(args.shown))?;
    // Refresh picks immediately, before a canvas can submit its next sync.
    let views = project.parts.get::<Views>()?;
    for panel in views.open.get(&scene.view).into_iter().flatten().filter_map(std::sync::Weak::upgrade) {
        if !panel.stage.viewport.is_open() {
            continue;
        }
        panel.drawn.write().show_objects(&objects, args.shown);
        panel.stage.viewport.changed();
    }
    Ok(())
}
