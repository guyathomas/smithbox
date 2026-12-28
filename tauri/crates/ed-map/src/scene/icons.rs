//! RegionIconTool.cs. Unselected wireframes become clickable bullseyes. Keep the depth results
//! by entity rather than by the current sorted position, since the camera can move during readback.
use std::collections::HashSet;
use std::sync::{
    atomic::{AtomicBool, AtomicU32, Ordering},
    Arc, Weak,
};

use super::Scene;
use parking_lot::RwLock;
use sb_contract::{Project, Result};
use sb_io::{Vector2, Vector3, Vector4};
use sb_render::editor;
use sb_render::presenter::ViewportId;
use sb_render::scene_pipeline::{IconOcclusion, SceneDraw, ScenePass, MAX_ICON_POINTS};
use sb_render::viewport_host::ToolFrame;
use sb_settings::{MapEditorSettings, MousebindId, Settings};
use sb_viewport::CameraView;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

const HIT_RADIUS: f32 = 18.0 * 0.6;

pub(super) struct Candidate {
    pub id: u32,
    pub name: String,
    pub center: Vector3,
}

#[derive(Default)]
pub(super) struct State {
    visible: RwLock<HashSet<u32>>,
    unavailable: AtomicBool,
    scale: AtomicU32,
}

impl State {
    fn radius(&self) -> f32 {
        let scale = f32::from_bits(self.scale.load(Ordering::Relaxed));
        HIT_RADIUS * if scale > 0.0 { scale } else { 1.0 }
    }
}

#[derive(Debug, Deserialize, TS)]
pub(super) struct IconRequest {
    viewport: ViewportId,
    scale: f32,
}

#[derive(Debug, Serialize, TS)]
pub(super) struct RegionIcon {
    id: u32,
    name: String,
    x: f32,
    y: f32,
}

struct Point<'a> {
    item: &'a Candidate,
    screen: Vector2,
    distance: f32,
    depth: Option<f32>,
}

fn projected<'a>(candidates: &'a [Candidate], view: &CameraView, cfg: &MapEditorSettings) -> Vec<Point<'a>> {
    let mut points = vec![];
    if !cfg.MapEditor_Region_Icons || view.rect.width < 1 || view.rect.height < 1 {
        return points;
    }
    let max = cfg.MapEditor_Region_Icon_Max_Distance;
    let mut count = 0;
    for item in candidates {
        let distance = view.position.distance(item.center);
        if distance > max || !distance.is_finite() {
            continue;
        }
        let (screen, front) = view.world_to_screen(item.center);
        if !front
            || !(0.0..=view.rect.width as f32).contains(&screen.x)
            || !(0.0..=view.rect.height as f32).contains(&screen.y)
        {
            continue;
        }
        let mut depth = None;
        if cfg.MapEditor_Region_Icon_Occlusion && count < MAX_ICON_POINTS {
            let mut point = item.center;
            if distance > 1e-4 {
                let pull = (distance * 0.02).clamp(0.05, 1.0).min(distance * 0.5);
                point += (view.position - point) / distance * pull;
            }
            let clip = point.extend(1.0).transform(&view.view_projection);
            let z = clip.z / clip.w;
            if clip.w.abs() >= 1e-8 && z.is_finite() {
                depth = Some(z);
                count += 1;
            }
        }
        points.push(Point { item, screen, distance, depth });
    }
    points
}

fn visible<'a>(
    scene: &Scene,
    candidates: &'a [Candidate],
    view: &CameraView,
    cfg: &MapEditorSettings,
) -> Vec<Point<'a>> {
    let mut points = projected(candidates, view, cfg);
    if cfg.MapEditor_Region_Icon_Occlusion && !scene.icons.unavailable.load(Ordering::Relaxed) {
        let visible = scene.icons.visible.read();
        points.retain(|point| point.depth.is_none() || visible.contains(&point.item.id));
    }
    points.sort_by(|a, b| b.distance.total_cmp(&a.distance));
    points
}

pub(super) fn page(project: &Project, request: IconRequest) -> Result<Vec<RegionIcon>> {
    let scene = editor::state::<Scene>(project, request.viewport)?;
    // Pointer positions and occlusion taps are measured in device pixels.
    let scale = request.scale.clamp(0.25, 8.0).to_bits();
    if scene.icons.scale.swap(scale, Ordering::Relaxed) != scale {
        scene.stage.viewport.changed();
    }
    let settings = project.shared.get::<Settings>();
    let view = scene.stage.viewport.camera().view(&settings.viewport);
    let icons = scene.drawn.read().icons.clone();
    let points = visible(&scene, &icons, &view, &settings.map_editor);
    Ok(points
        .into_iter()
        .map(|p| RegionIcon {
            id: p.item.id,
            name: p.item.name.clone(),
            x: p.screen.x / view.rect.width as f32,
            y: p.screen.y / view.rect.height as f32,
        })
        .collect())
}

pub(super) struct Pass {
    scene: Weak<Scene>,
    tester: Option<IconOcclusion>,
}

impl Pass {
    pub fn new(scene: &Arc<Scene>) -> Self {
        Self { scene: Arc::downgrade(scene), tester: None }
    }
}

impl ScenePass for Pass {
    fn name(&self) -> &'static str {
        "Region icons"
    }
    fn after_scene(&mut self, draw: &mut SceneDraw) {
        let Some(scene) = self.scene.upgrade() else { return };
        let settings = scene.stage.host.shared.get::<Settings>();
        let cfg = &settings.map_editor;
        if !cfg.MapEditor_Region_Icons || !cfg.MapEditor_Region_Icon_Occlusion {
            scene.icons.visible.write().clear();
            return;
        }
        let icons = scene.drawn.read().icons.clone();
        let view = &draw.frame.input.view;
        let radius = scene.icons.radius();
        let (ids, points): (Vec<_>, Vec<_>) = projected(&icons, view, cfg)
            .into_iter()
            .filter_map(|p| {
                let point = Vector4::new(
                    p.screen.x / view.rect.width as f32,
                    p.screen.y / view.rect.height as f32,
                    p.depth?,
                    radius * 0.5,
                );
                Some((p.item.id, point))
            })
            .unzip();
        if ids.is_empty() {
            scene.icons.visible.write().clear();
            return;
        }
        if self.tester.is_none() {
            match IconOcclusion::new(draw.resources) {
                Ok(test) => {
                    scene.icons.unavailable.store(false, Ordering::Relaxed);
                    self.tester = Some(test);
                }
                Err(e) => {
                    if !scene.icons.unavailable.swap(true, Ordering::Relaxed) {
                        tracing::warn!("Region icon occlusion unavailable: {e}");
                    }
                    return;
                }
            }
        }
        if draw.target.depth_copy().is_none() {
            let mut visible = scene.icons.visible.write();
            visible.clear();
            visible.extend(ids);
            return;
        }
        let weak = self.scene.clone();
        if !self.tester.as_ref().unwrap().test(draw, &points, move |flags| {
            let Some(scene) = weak.upgrade() else { return };
            let next = ids.into_iter().zip(flags).filter_map(|(id, show)| show.then_some(id)).collect::<HashSet<_>>();
            let changed = {
                let mut visible = scene.icons.visible.write();
                let changed = *visible != next;
                *visible = next;
                changed
            };
            if changed {
                scene.stage.viewport.changed();
            }
        }) {
            // An older frame is still being tested. Make sure the final camera gets a test.
            scene.stage.viewport.changed();
        }
    }
}

/// None means continue picking. A captured click selects only on a matching release.
pub(super) fn capture(scene: &Scene, tools: &ToolFrame, pressed: &mut Option<u32>) -> Option<Option<(u32, Vector3)>> {
    let action = MousebindId::Viewport_Picking_Action;
    let start = tools.can_pick && tools.input.is_mouse_pressed(action);
    if pressed.is_none() && !start {
        return None;
    }
    let settings = scene.stage.host.shared.get::<Settings>();
    if !settings.map_editor.MapEditor_Region_Icons {
        *pressed = None;
        return None;
    }
    let icons = scene.drawn.read().icons.clone();
    let points = visible(scene, &icons, &tools.eye.view, &settings.map_editor);
    let radius = scene.icons.radius();
    let hit = points.iter().rev().find(|p| p.screen.distance(tools.input.pointer) <= radius).map(|p| p.item);
    if pressed.is_none() {
        *pressed = Some(hit?.id);
    }
    if tools.input.is_mouse_released(action) {
        let id = pressed.take();
        return Some(hit.filter(|item| Some(item.id) == id).map(|item| (item.id, item.center)));
    }
    if !tools.input.is_mouse_down(action) {
        *pressed = None;
    }
    Some(None)
}
