use sb_contract::{Project, Registry, Result};
use sb_io::Vector3;
use sb_render::presenter::ViewportId;
use sb_settings::Settings;
use sb_viewport::{BoundingBox, PresetView, ViewMode};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::owner::placement;
use super::{MapScenes, Open};
use crate::entities::Places;
use crate::session::{MapSession, MapViews};

pub(super) fn register(r: &mut Registry) {
    r.task("map/viewport/open", |cx, args: OpenViewport| {
        let scenes = cx.read(|project| {
            project.parts.get::<MapViews>()?.get(args.view)?;
            MapScenes::of(project)
        })?;
        scenes.open(&cx, args.view)
    });
    r.task("map/viewport/close", |cx, args: OfViewport| {
        cx.read(MapScenes::of)?.close(cx.host(), args.viewport);
        Ok(())
    });
    r.query("map/viewport/frame", frame);
    r.query("map/viewport/frame-map", frame_map);
    r.query("map/viewport/placement", |project, args: OfViewport| {
        let open = MapScenes::of(project)?.open_viewport(args.viewport)?;
        let distance = project.shared.get::<Settings>().map_editor.PlacementOrb_Distance;
        let place = placement(&open.handle.camera().transform, distance);
        Ok(PlacementPoint {
            position: {
                let Vector3 { x, y, z } = place.position;
                [x, y, z]
            },
        })
    });
    r.query("map/viewport/look-as", look_as);
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "OpenMapViewport")]
struct OpenViewport {
    /// Of the Map Editor
    view: u32,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "OfMapViewport")]
struct OfViewport {
    viewport: ViewportId,
}

/// Where new objects are put: in front of the camera, as far away as the settings say
#[derive(Debug, Clone, Copy, PartialEq, Serialize, TS)]
#[ts(rename = "MapPlacementPoint")]
struct PlacementPoint {
    position: [f32; 3],
}

/// For these objects, or without them those that the view has selected
#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "FrameMapObjects")]
struct Frame {
    viewport: ViewportId,
    #[serde(default)]
    #[ts(optional = nullable)]
    objects: Option<Vec<u32>>,
}

/// Moves the camera to the objects, all together (`FrameAction.cs`). Nothing happens when none of them is drawn. The map itself has
/// a box around its place.
fn frame(project: &Project, args: Frame) -> Result<()> {
    let open = MapScenes::of(project)?.open_viewport(args.viewport)?;
    let objects = match args.objects {
        Some(objects) => objects,
        None => project.parts.get::<MapViews>()?.get(open.view)?.objects().to_vec(),
    };
    let session = project.parts.get::<MapSession>()?;
    let mut roots = Vec::new();
    for object in &objects {
        let map = session.map_of(*object)?;
        if map.root() == *object {
            let place = Places::of(project, map).local_transform(*object)?.position;
            roots.push(BoundingBox::new(place - ROOT_SIZE, place + ROOT_SIZE));
        }
    }
    let shown = open.shown.lock().framing(&objects);
    move_to(&open, shown.into_iter().chain(roots).reduce(BoundingBox::combine));
    Ok(())
}

const ROOT_SIZE: Vector3 = Vector3::new(10.0, 10.0, 10.0);

/// Moves the camera to all that is seen of the map that the view shows. An empty map is framed at its place.
#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "FrameWholeMap")]
struct FrameMap {
    viewport: ViewportId,
}

fn frame_map(project: &Project, args: FrameMap) -> Result<()> {
    let open = MapScenes::of(project)?.open_viewport(args.viewport)?;
    let Some(name) = project.parts.get::<MapViews>()?.get(open.view)?.map() else { return Ok(()) };
    let Some(map) = project.parts.get::<MapSession>()?.find(name) else { return Ok(()) };
    let place = Places::of(project, map).local_transform(map.root())?.position;
    let bounds = open.shown.lock().seen_bounds(map.objects());
    open.handle.move_camera(move |order| {
        let settings = order.settings;
        match bounds {
            Some(bounds) => {
                order.camera.frame_box(bounds, Vector3::ZERO, settings.Viewport_Frame_Distance, settings);
            }
            None => order.camera.frame_position(place, ROOT_SIZE.x, settings),
        }
    });
    Ok(())
}

fn move_to(open: &Open, bounds: Option<BoundingBox>) {
    let Some(bounds) = bounds else { return };
    open.handle.move_camera(move |order| {
        let settings = order.settings;
        let sb_settings::Vector3 { x, y, z } = settings.Viewport_Frame_Offset;
        order.camera.frame_box(bounds, Vector3::new(x, y, z), settings.Viewport_Frame_Distance, settings);
    });
}

/// Gives a viewport the camera of another one of its view, seen along an axis. For the three viewports that C# adds at once
/// (`AddAxisViews`).
#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "LookAsViewport")]
struct LookAs {
    viewport: ViewportId,
    other: ViewportId,
    view: PresetView,
}

fn look_as(project: &Project, args: LookAs) -> Result<()> {
    let scenes = MapScenes::of(project)?;
    let (open, other) = (scenes.open_viewport(args.viewport)?, scenes.open_viewport(args.other)?);
    let from = other.handle.camera();
    open.handle.move_camera(move |order| {
        let (camera, settings) = (&mut *order.camera, order.settings);
        camera.transform = from.transform;
        camera.focus_distance = from.focus_distance;
        camera.orthographic_size = from.orthographic_size;
        camera.set_view_mode(ViewMode::Orthographic, settings);
        camera.set_preset_view(args.view, settings);
    });
    Ok(())
}
