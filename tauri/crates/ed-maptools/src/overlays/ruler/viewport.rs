use super::*;
use sb_contract::{Host, ProjectId};
use sb_io::Quaternion;
use sb_render::{scene_pipeline::PickFrom, viewport_host::ToolFrame};
use sb_settings::{GizmosMode, MousebindId};
use sb_viewport::{Drag, GizmoChoice, GizmoTarget, Ray, Transform};
use std::sync::atomic::Ordering;

const ENDS: [Endpoint; 2] = [Endpoint::Start, Endpoint::End];

impl Session {
    pub(super) fn draw(&self, p: &Project) -> Result<()> {
        if scene::stage(p, self.view).is_err() {
            return Ok(());
        }
        let cfg = p.shared.get::<Settings>();
        let radius = cfg.map_editor.MapEditor_Ruler_Point_Size.max(0.01);
        let color = cfg.map_editor.MapEditor_Ruler_Color;
        let mut overlay = Overlay::default();
        for endpoint in ENDS {
            if let Some(point) = self.point(endpoint) {
                let tint =
                    if self.selected == Some(endpoint) { cfg.map_editor.MapEditor_Ruler_Selected_Color } else { color };
                capture::sphere(&mut overlay, point, radius, tint, 0.);
            }
        }
        overlay.front_lines.append(&mut overlay.lines);
        if let (Some(a), Some(b)) = (self.start, self.end) {
            if a.distance_squared(b) > 1e-10 {
                overlay.front_lines.push((a, b, [color.x as u8, color.y as u8, color.z as u8, 255]));
            }
        }
        scene::set_overlay(p, self.view, OWNER, overlay)
    }

    fn hit(&self, ray: Ray, radius: f32) -> Option<Endpoint> {
        ENDS.into_iter()
            .filter_map(|side| Some((side, ray.hit_sphere(self.point(side)?, radius)?)))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(side, _)| side)
    }

    // Depth is read on the render thread before acquiring the project lock.
    // An old result cannot take the mouse back from another tool or view.
    fn update(&self, host: &Host, id: ProjectId, preview: bool, f: impl FnOnce(&mut Session) -> Result<()>) {
        let result = host.edit_project(id, |p| {
            if capture::current(p, self.view) != Some(OWNER)
                || current(p, self.view).is_none_or(|s| s.version != self.version)
            {
                return Ok(());
            }
            let mut next = self.clone();
            f(&mut next)?;
            if preview {
                next.draw(p)?;
                // Keep the same handle for the rest of this gesture.
                p.parts.get_or_default::<Rulers>().0.insert(self.view, Arc::new(next));
                notify(p, self.view);
                Ok(())
            } else {
                publish(p, next)
            }
        });
        if let Err(e) = result {
            tracing::debug!("Ruler input failed: {e}");
        }
    }
}

impl scene::Tools for Session {
    fn handles(&self, view: u32, choice: GizmoChoice) -> scene::Handles {
        if self.view != view {
            return scene::Handles::Objects;
        }
        if self.placing.is_some() {
            return scene::Handles::Hidden;
        }
        let Some(place) = self.selected.and_then(|end| self.point(end)) else {
            return scene::Handles::Objects;
        };
        if choice.mode != GizmosMode::Translate {
            return scene::Handles::Hidden;
        }
        scene::Handles::Tool(GizmoTarget {
            what: scene::ToolTarget { owner: OWNER, version: u64::from(self.version) },
            place: Transform::new(place, Quaternion::IDENTITY, Vector3::ONE),
            can_be_scaled: false,
        })
    }
    fn drag(&self, host: &Host, id: ProjectId, view: u32, drag: &Drag<scene::ToolTarget>) -> bool {
        if self.view != view || drag.what.owner != OWNER {
            return false;
        }
        if let Some(which) = self.selected {
            if drag.what.version == u64::from(self.version) && drag.mode == GizmosMode::Translate {
                self.update(host, id, !drag.is_over, |s| s.set(which, drag.to.position));
            }
        }
        true
    }
    fn is_painting(&self, _: &Host, _: ProjectId, view: u32) -> bool {
        self.view == view && (self.placing.is_some() || self.swallow.load(Ordering::Relaxed))
    }
    fn use_tools(&self, host: &Host, id: ProjectId, view: u32, tools: &mut ToolFrame) -> bool {
        if self.view != view {
            return false;
        }
        let pick = MousebindId::Viewport_Picking_Action;
        let held = self.swallow.load(Ordering::Relaxed);
        if !tools.input.is_mouse_down(pick) || tools.input.is_mouse_released(pick) {
            self.swallow.store(false, Ordering::Relaxed);
        }
        if !tools.can_pick || !tools.input.is_mouse_pressed(pick) {
            return self.placing.is_some() || held;
        }
        if self.placing.is_some() {
            let point = tools.eye.look(tools.input.pointer, PickFrom::All).and_then(|h| h.point).filter(|v| finite(*v));
            self.swallow.store(true, Ordering::Relaxed);
            self.update(host, id, false, |s| s.picked(point));
            return true;
        }
        let radius = host.shared.get::<Settings>().map_editor.MapEditor_Ruler_Point_Size.max(0.01);
        let hit = self.hit(tools.ray, radius);
        if hit.is_some() {
            self.swallow.store(true, Ordering::Relaxed);
        }
        if hit != self.selected {
            self.update(host, id, false, |s| {
                s.selected = hit;
                Ok(())
            });
        }
        hit.is_some() || held
    }
}

#[test]
fn the_near_sphere_wins_even_when_it_is_the_second_endpoint() {
    let mut s = Session { start: Some(Vector3::UNIT_Z * 5.), end: Some(Vector3::UNIT_Z * 2.), ..Default::default() };
    let ray = Ray::new(Vector3::ZERO, Vector3::UNIT_Z);
    assert_eq!(s.hit(ray, 0.25), Some(Endpoint::End));
    s.end = None;
    assert_eq!(s.hit(ray, 0.25), Some(Endpoint::Start));
    assert_eq!(s.hit(Ray::new(Vector3::UNIT_X, Vector3::UNIT_Z), 0.25), None);
}
