//! Access for tools of the map editor. Neither a tool nor a project keeps a viewport alive.
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Weak};

use parking_lot::RwLock;
use sb_contract::event::ViewChange;
use sb_contract::{AppError, DocId, Host, Part, Project, ProjectId, Result};
use sb_io::{Matrix4x4, Vector3};
use sb_render::debug_primitives::{Marker, Primitive, PrimitiveLook, PrimitiveProxy, Shape};
use sb_render::editor;
use sb_render::presenter::Change;
use sb_render::scene_core::{DrawOrder, RenderSet};
use sb_render::viewport_host::{Stage, ToolFrame, Walk};
use sb_settings::Settings;
use sb_viewport::{DisplayGroups, DisplayMask, Ray, ViewportCamera};

use super::{failed, MapLabel, Scene};
use crate::havok_banks::Layer as CollisionLayer;
use crate::session;

/// Retained by the gizmo until mouse-up. A new selection must not inherit
/// a previous tool's drag, even when it has the same list index.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ToolTarget {
    pub owner: &'static str,
    pub version: u64,
}

#[derive(Default)]
pub enum Handles {
    #[default]
    Objects,
    Hidden,
    Tool(sb_viewport::GizmoTarget<ToolTarget>),
}

/// A tool may capture a click or control the camera. These methods run on the viewport thread, with no
/// project lock held. They must return quickly, leaving slow processing to tasks.
pub trait Tools: Send + Sync {
    /// Called on the drawing thread after animation. Add local effect lights
    /// here. Map-file lights use their own table and retain their full budget.
    fn advance(
        &self,
        _view: u32,
        _stage: &Stage,
        _now: std::time::Instant,
        _camera: &sb_viewport::CameraView,
        _lights: &mut Vec<sb_render::scene_pipeline::SceneLight>,
    ) -> sb_render::presenter::Change {
        sb_render::presenter::Change::None
    }

    fn handles(&self, _view: u32, _choice: sb_viewport::GizmoChoice) -> Handles {
        Handles::Objects
    }

    fn drag(&self, _host: &Host, _project: ProjectId, _view: u32, _drag: &sb_viewport::Drag<ToolTarget>) -> bool {
        false
    }

    /// Suppress editor-only geometry for this view without changing its saved display settings.
    fn hide_helpers(&self, _view: u32) -> bool {
        false
    }

    fn use_tools(&self, _host: &Host, _project: ProjectId, _view: u32, _tools: &mut ToolFrame) -> bool {
        false
    }

    fn walk(&self, _host: &Host, _project: ProjectId, _view: u32, _walk: &mut Walk) -> bool {
        false
    }

    /// A drag paints instead of selecting a rectangle.
    fn is_painting(&self, _host: &Host, _project: ProjectId, _view: u32) -> bool {
        false
    }
}

#[derive(Default)]
pub(super) struct Toolbox(RwLock<BTreeMap<String, Arc<dyn Tools>>>);

impl Toolbox {
    pub fn all(&self) -> Vec<Arc<dyn Tools>> {
        self.0.read().values().cloned().collect()
    }
}

#[derive(Default)]
pub(super) struct Views {
    pub tools: HashMap<u32, Arc<Toolbox>>,
    /// Captures and replacement panels can overlap the mounted viewport of a view.
    pub open: HashMap<u32, Vec<Weak<Scene>>>,
}

impl Part for Views {}

/// A tool can be enabled before the viewport opens. Its handlers live for
/// one MapView, including remounts of that viewport.
pub fn set_tools(project: &mut Project, view: u32, name: &str, tools: Arc<dyn Tools>) {
    let views = project.parts.get_or_default::<Views>();
    views.tools.entry(view).or_default().0.write().insert(name.to_owned(), tools);
}

pub fn remove_tools(project: &mut Project, view: u32, name: &str) {
    if let Some(tools) = project.parts.get::<Views>().ok().and_then(|v| v.tools.get(&view)) {
        tools.0.write().remove(name);
    }
}

pub(crate) fn close_view(project: &mut Project, view: u32) {
    super::capture::close(project, view);
    let Ok(views) = project.parts.get_mut::<Views>() else { return };
    if let Some(tools) = views.tools.remove(&view) {
        tools.0.write().clear();
    }
    let panels = views.open.remove(&view).unwrap_or_default();
    for id in panels.iter().filter_map(|entry| entry.upgrade()?.stage.viewport.id()) {
        let _ = editor::release(project, id);
    }
}

pub(super) fn scene(project: &Project, view: u32) -> Result<Arc<Scene>> {
    // A newly allocated lease can still be waiting to join the map view.
    // Only consider linked scenes, and prefer the canvas used for captures.
    let preferred = editor::lookup(project, super::EDITOR, view).ok();
    project
        .parts
        .get::<Views>()
        .ok()
        .and_then(|views| views.open.get(&view))
        .into_iter()
        .flatten()
        .filter_map(Weak::upgrade)
        .filter(|scene| scene.stage.viewport.is_open())
        .filter_map(|scene| editor::state::<Scene>(project, scene.stage.viewport.id()?).ok())
        .max_by_key(|scene| scene.stage.viewport.id() == preferred)
        .ok_or_else(|| AppError::not_found("The map viewport is closed"))
}

/// World position shown by the placement orb. Use this for both creation
/// paths, pasting, prefabs and part transfers.
pub fn placement(project: &Project, view: u32) -> Result<Vector3> {
    let camera = stage(project, view)?.viewport.camera();
    let distance = project.shared.get::<Settings>().map_editor.PlacementOrb_Distance;
    Ok(placement_transform(&camera, distance)?.translation())
}

fn placement_transform(camera: &ViewportCamera, distance: f32) -> Result<Matrix4x4> {
    let mut world =
        camera.transform.view_matrix().invert().ok_or_else(|| AppError::invalid("Invalid placement camera"))?;
    let point = camera.transform.position + Vector3::new(world.m31, world.m32, world.m33).normalize() * distance;
    if ![point.x, point.y, point.z].into_iter().all(f32::is_finite) {
        return Err(AppError::invalid("Invalid placement position"));
    }
    world.set_translation(point);
    Ok(world)
}

/// Live camera hooks run after the frame's movement, before drawing. Use the same canvas as
/// placement commands and keep a single non-pickable marker as the camera moves.
pub(super) fn attach_placement_orb(scene: &Arc<Scene>) {
    let weak = Arc::downgrade(scene);
    scene.stage.viewport.set_camera_hook(
        "map/placement",
        Some(Arc::new(move |_, camera, _| {
            let Some(scene) = weak.upgrade() else { return Change::None };
            let host = &scene.stage.host;
            let settings = host.shared.get::<Settings>();
            let config = &settings.map_editor;
            let active = config.DisplayPlacementOrb
                && host
                    .read_project(scene.project, |p| {
                        Ok(scene.stage.viewport.id() == Some(editor::lookup(p, super::EDITOR, scene.view)?))
                    })
                    .unwrap_or(false);
            let mut held = scene.placement_orb.lock();
            let Some(world) = active.then(|| placement_transform(camera, config.PlacementOrb_Distance).ok()).flatten()
            else {
                return if held.take().is_some() { Change::Still } else { Change::None };
            };
            match held.as_ref() {
                Some(proxy) if proxy.look().world == world => return Change::None,
                Some(proxy) => proxy.change(|look| look.world = world),
                None => match marker_proxy(&scene, &settings, Marker::Placement, world) {
                    Ok(proxy) => *held = Some(proxy),
                    Err(error) => {
                        tracing::warn!("Could not show the placement orb: {error}");
                        return Change::None;
                    }
                },
            }
            Change::Still
        })),
    );
}

/// For a camera order or an overlay that needs its own scene proxies. Keep only the viewport handle
/// afterwards, since retaining the whole stage in a project would also hold the project open.
pub fn stage(project: &Project, view: u32) -> Result<Stage> {
    Ok(scene(project, view)?.stage.clone())
}

/// Holds the asset pool for loading a view's effects on a worker. Never
/// keep the Stage in project state. It owns a reference to the host.
pub fn resources(project: &Project, view: u32) -> Result<Arc<editor::Assets>> {
    Ok(scene(project, view)?.assets.clone())
}

/// Projects visible meshes and optional collision along the requested unit direction.
/// Each result is the distance of the nearest surface plane from the world origin along
/// that direction. Invoke from a task, with no project lock held. For excluded entities
/// use `SelectableId(u64::from(entity))`.
pub fn snap_depth(
    cx: &sb_contract::TaskContext,
    view: u32,
    request: sb_render::scene_pipeline::SnapDepthRequest,
) -> Result<Vec<Option<f32>>> {
    let id =
        cx.read(|project| stage(project, view)?.viewport.id().ok_or_else(|| AppError::not_found("Viewport closed")))?;
    let pending = cx
        .shared()
        .get::<sb_render::presenter::Viewports>()
        .get(id)
        .ok_or_else(|| AppError::not_found("Viewport closed"))?
        .snap_depth(request)?;
    let planes = pending.wait_with(|| cx.check())?;
    cx.read(|project| editor::check_open(project, id))?;
    Ok(planes)
}

/// What the viewport currently shows for one entity. Keep these snapshots only for the duration of
/// a tool task. For texture extraction call `model.materials[i].texture(place)` and `resources.read_texture`.
#[derive(Clone)]
pub struct ObjectModel {
    pub object: u32,
    pub map: DocId,
    pub name: String,
    pub visible: bool,
    /// Attachment first, then the proxy's world matrix. Includes the map and parent transforms.
    pub world: Matrix4x4,
    /// World-space bounds of the rendered proxy, or of the fallback marker.
    pub bounds: Option<sb_viewport::BoundingBox>,
    /// The object has a FLVER source, even while it is loading or when the file is missing.
    pub model_requested: bool,
    /// Absent for markers, unloaded meshes and non-FLVER geometry.
    pub source: Option<Arc<sb_render::resources::Source>>,
    /// Drawing-only resources can omit the CPU-side FLVER. Use the source to read it when exporting.
    pub model: Option<Arc<sb_render::flver_model::ModelResource>>,
    pub resources: Arc<sb_render::resources::Resources>,
}

/// In the requested order, skipping IDs outside this scene. With no IDs, all scene objects in ID
/// order. Hidden objects are included. This does no file IO and never waits for a resource to load.
pub fn object_models(project: &Project, view: u32, objects: &[u32]) -> Result<Vec<ObjectModel>> {
    let scene = scene(project, view)?;
    let drawn = scene.drawn.read();
    let snapshot = |held: &super::draw::DrawnObject| held.object_model(&scene, drawn.visible(held));
    Ok(if objects.is_empty() {
        drawn.objects.values().map(snapshot).collect()
    } else {
        objects.iter().filter_map(|id| drawn.objects.get(id)).map(snapshot).collect()
    })
}

/// Bounds of the loaded geometry, before applying the entity transform. A fallback icon
/// has no physical extent and returns None, as does an unloaded or closed view.
pub fn local_bounds(project: &Project, view: u32, entity: u32) -> Option<sb_viewport::BoundingBox> {
    let scene = scene(project, view).ok()?;
    let drawn = scene.drawn.read();
    drawn.objects.get(&entity)?.local_bounds()
}

/// With no entities, frames all visible objects of the given map.
pub fn frame(project: &Project, view: u32, map: DocId, entities: &[u32]) -> Result<()> {
    let scene = scene(project, view)?;
    let bounds = scene.drawn.read().bounds(Some(map), entities);
    if let Some(bounds) = bounds {
        editor::frame(&scene.stage.viewport, bounds);
    }
    Ok(())
}

/// The point and object under the last click. The ray updates even when the click missed everything.
#[derive(Debug, Clone, Copy)]
pub struct Cursor {
    pub ray: Ray,
    pub object: Option<u32>,
    pub point: Option<Vector3>,
}

pub fn cursor(project: &Project, view: u32) -> Result<Cursor> {
    (*scene(project, view)?.cursor.lock()).ok_or_else(|| AppError::not_found("No position picked yet"))
}

/// No words disables filtering. An explicit array of zero words shows objects with no groups.
pub fn set_display_groups(project: &Project, view: u32, groups: &[u32]) -> Result<()> {
    let mask = (!groups.is_empty()).then(|| DisplayMask { groups: groups.to_vec(), ..Default::default() });
    set_display_mask(project, view, DisplayGroups { mask, ..Default::default() })
}

/// Per-map overrides, and distinct character and scenery masks where the game uses both.
pub fn set_display_mask(project: &Project, view: u32, display: DisplayGroups) -> Result<()> {
    let scene = scene(project, view)?;
    let mut drawn = scene.drawn.write();
    if drawn.display != display {
        drawn.display = display.clone();
        scene.stage.changes.send(move |scene, _| scene.display = display);
        drop(drawn);
        session::emit(project, view, ViewChange::Filter);
    }
    Ok(())
}

/// From the given IDs keep the ones visible to the user before applying temporary
/// masks from tools. Honors the editor eyes, region filters, draw groups and viewport filters.
pub fn tool_visible(project: &Project, view: u32, objects: &[u32]) -> Result<Vec<u32>> {
    let scene = scene(project, view)?;
    let drawn = scene.drawn.read();
    Ok(objects.iter().copied().filter(|id| drawn.tool_visible(*id)).collect())
}

/// Suppress one map collision layer during a preview without hiding the others.
/// This mask follows live replacements and never enables a layer disabled by the user.
pub fn set_layer_visible(
    project: &Project,
    view: u32,
    objects: &[u32],
    layer: crate::havok_banks::Layer,
    visible: bool,
) -> Result<()> {
    let scene = scene(project, view)?;
    let mut drawn = scene.drawn.write();
    let mut changed = false;
    let mask = 1 << layer as u8;
    for id in objects {
        let old = drawn.hidden_layers.get(id).copied().unwrap_or_default();
        let next = if visible { old & !mask } else { old | mask };
        if old != next {
            if next == 0 {
                drawn.hidden_layers.remove(id);
            } else {
                drawn.hidden_layers.insert(*id, next);
            }
            changed = true;
        }
    }
    if changed {
        drawn.apply_visibility();
        drop(drawn);
        session::emit(project, view, ViewChange::Filter);
    }
    Ok(())
}

/// A temporary tool visibility mask, in addition to the editor's per-object eyes and the basic filters.
pub fn set_visible(project: &Project, view: u32, objects: &[u32], visible: bool) -> Result<()> {
    let scene = scene(project, view)?;
    let mut drawn = scene.drawn.write();
    let mut changed = false;
    for id in objects {
        changed |= if visible { drawn.hidden.remove(id) } else { drawn.hidden.insert(*id) };
    }
    if changed {
        drawn.apply_visibility();
        drop(drawn);
        session::emit(project, view, ViewChange::Filter);
    }
    Ok(())
}

/// A tool's additions to one view. Geometry with the same RGBA colour is batched for drawing.
#[derive(Debug, Default)]
pub struct Overlay {
    /// Selected and hovered outlines remain visible through scene geometry.
    pub front_lines: Vec<(Vector3, Vector3, [u8; 4])>,
    pub markers: Vec<(Marker, Matrix4x4)>,
    pub lines: Vec<(Vector3, Vector3, [u8; 4])>,
    pub triangles: Vec<([Vector3; 3], [u8; 4])>,
    /// A sculpted collision preview follows its layer's live color. Painted materials keep their own.
    pub collision: Option<(CollisionLayer, Vec<[Vector3; 3]>)>,
    pub labels: Vec<(Vector3, String)>,
}

enum OverlayColor {
    Fixed,
    Marker(Marker),
    Collision(CollisionLayer),
}

pub(super) struct Layer {
    objects: Vec<(PrimitiveProxy, OverlayColor)>,
    pub labels: Vec<MapLabel>,
}

fn layer_color(settings: &Settings, layer: CollisionLayer) -> [u8; 4] {
    let cfg = &settings.viewport;
    let color = match layer {
        CollisionLayer::Low => cfg.Viewport_Collision_Color,
        CollisionLayer::High => cfg.Viewport_High_Collision_Color,
        CollisionLayer::FallProtection => cfg.Viewport_FallProtection_Collision_Color,
    };
    [color.x as u8, color.y as u8, color.z as u8, 255]
}

impl Layer {
    pub(super) fn recolor(&self, settings: &Settings) {
        for (proxy, color) in &self.objects {
            let look = match color {
                OverlayColor::Fixed => continue,
                OverlayColor::Marker(marker) => marker.look(&settings.viewport, &settings.graphics).look,
                OverlayColor::Collision(layer) => PrimitiveLook::new(layer_color(settings, *layer)),
            };
            proxy.recolor(&look);
        }
    }

    #[cfg(test)]
    pub(super) fn colors(&self) -> Vec<[u8; 4]> {
        self.objects.iter().map(|(proxy, _)| proxy.look().material.color).collect()
    }
}

fn marker_proxy(scene: &Scene, settings: &Settings, marker: Marker, world: Matrix4x4) -> Result<PrimitiveProxy> {
    let stage = &scene.stage;
    scene
        .markers
        .add(
            |set| match set {
                RenderSet::Scene => &stage.scene,
                RenderSet::Overlay => &stage.overlay,
            },
            marker,
            &settings.viewport,
            &settings.graphics,
            |look| {
                look.world = world;
                look.visible = true;
                look.can_be_clicked = false;
                if marker == Marker::Placement {
                    // Captures that suppress editor helpers should not show the active camera's orb.
                    look.filter = sb_settings::RenderFilter::Editor;
                }
            },
        )
        .map_err(failed)
}

/// Replaces one tool's overlay without affecting the others. An empty overlay clears it. The tool handles
/// its own clicks by ray, so an overlay doesn't obstruct picking the map below it.
pub fn set_overlay(project: &Project, view: u32, owner: &str, overlay: Overlay) -> Result<()> {
    let scene = scene(project, view)?;
    let settings = project.shared.get::<Settings>();
    let stage = &scene.stage;
    let mut objects = Vec::new();
    let labels = overlay.labels.into_iter().map(|(pos, text)| MapLabel::new(pos, text, false)).collect::<Vec<_>>();
    for (marker, world) in overlay.markers {
        objects.push((marker_proxy(&scene, &settings, marker, world)?, OverlayColor::Marker(marker)));
    }
    let mut add = |color: [u8; 4], shape: Shape, front: bool, source: OverlayColor| -> Result<()> {
        let primitive = Primitive::new(&stage.card.resources, &shape).map_err(failed)?;
        let order = if color[3] < 255 { DrawOrder::Transparent } else { DrawOrder::Opaque };
        let look = PrimitiveLook { order, can_be_clicked: false, ..PrimitiveLook::new(color) };
        let destination = if front { &stage.overlay } else { &stage.scene };
        objects.push((PrimitiveProxy::new(destination, &primitive, look), source));
        Ok(())
    };
    for (front, edges) in [(false, overlay.lines), (true, overlay.front_lines)] {
        let mut lines = BTreeMap::<_, Vec<_>>::new();
        for (a, b, color) in edges {
            lines.entry(color).or_default().push([a, b]);
        }
        for (color, set) in lines {
            add(color, Shape::lines(set), front, OverlayColor::Fixed)?;
        }
    }
    let mut faces = BTreeMap::<_, Vec<_>>::new();
    for (triangle, color) in overlay.triangles {
        faces.entry(color).or_default().push(triangle);
    }
    for (color, set) in faces {
        add(color, Shape::triangles(set), false, OverlayColor::Fixed)?;
    }
    if let Some((layer, triangles)) = overlay.collision.filter(|(_, faces)| !faces.is_empty()) {
        add(layer_color(&settings, layer), Shape::triangles(triangles), false, OverlayColor::Collision(layer))?;
    }
    if !objects.is_empty() {
        stage.card.resources.geometry.flush();
    }
    let mut overlays = scene.overlays.write();
    let changed = overlays.get(owner).map_or(!labels.is_empty(), |layer| layer.labels != labels);
    if objects.is_empty() && labels.is_empty() {
        overlays.remove(owner);
    } else {
        overlays.insert(owner.to_owned(), Layer { objects, labels });
    }
    drop(overlays);
    if changed {
        session::emit(project, view, ViewChange::Filter);
    }
    Ok(())
}

/// Replaces the loader preview. Unmentioned objects revert to their stored groups.
pub fn set_draw_groups(project: &Project, view: u32, changes: &[(u32, sb_viewport::DrawGroups)]) -> Result<()> {
    let scene = scene(project, view)?;
    let mut drawn = scene.drawn.write();
    let overrides = changes.iter().cloned().collect();
    if drawn.overrides != overrides {
        drawn.overrides = overrides;
        drawn.apply_visibility();
        drop(drawn);
        session::emit(project, view, ViewChange::Filter);
    }
    Ok(())
}

#[cfg(test)]
mod view_lifetime {
    use super::*;
    use crate::session::MapViews;

    #[derive(Default)]
    struct Recorder;
    impl Tools for Recorder {}

    #[test]
    fn a_tool_survives_a_remount_but_cannot_capture_the_next_view() {
        let mut p = Project::new(ProjectId(1), sb_contract::Shared::default());
        p.parts.insert(MapViews::default());
        let second = MapViews::open(&mut p).unwrap();
        let tool = Arc::new(Recorder);
        set_tools(&mut p, 0, "a", tool.clone());
        set_tools(&mut p, second, "a", tool.clone());
        let boxes = &p.parts.get::<Views>().unwrap().tools;
        let first_box = boxes[&0].clone();
        let old_box = boxes[&second].clone();
        assert_eq!(first_box.all().len(), 1);
        assert_eq!(old_box.all().len(), 1);
        MapViews::close(&mut p, second).unwrap();
        assert!(old_box.all().is_empty());
        assert_eq!(first_box.all().len(), 1);
        assert_eq!(MapViews::open(&mut p).unwrap(), second);
        set_tools(&mut p, second, "a", tool);
        assert!(old_box.all().is_empty());
        assert_eq!(p.parts.get::<Views>().unwrap().tools[&second].all().len(), 1);
    }
}
