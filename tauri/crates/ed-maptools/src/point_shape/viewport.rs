//! A point is a translation-only target. A drag redraws a private snapshot
//! until mouse up, then changes the version once.
use super::*;
use sb_contract::{Host, ProjectId};
use sb_io::Quaternion;
use sb_render::{scene_pipeline::PickFrom, viewport_host::ToolFrame};
use sb_settings::{GizmosMode, MousebindId, Settings};
use sb_viewport::{Drag, GizmoChoice, GizmoTarget, Ray, Transform};
use std::sync::atomic::Ordering;

impl Session {
    pub(super) fn draw(&self, p: &Project) -> Result<()> {
        let target = self.shape.target;
        if scene::stage(p, target.view).is_err() {
            return Ok(());
        }
        let mut overlay = scene::Overlay::default();
        let cfg = p.shared.get::<Settings>();
        let settings = &cfg.map_editor;
        let color = settings.MapEditor_CollisionEditor_Cursor_Color;
        let selected = settings.MapEditor_CollisionEditor_Vertex_Color;
        let options = self.shape.options;
        let points = &self.shape.points;
        for (i, &point) in points.iter().enumerate() {
            let tint = if Some(i) == self.selected { selected } else { color };
            capture::sphere(&mut overlay, point, options.point_size, tint, 0.);
        }
        let mut line = |a: Vector3, b: Vector3| {
            if a.distance_squared(b) > 1e-10 {
                overlay.front_lines.push((a, b, [color.x as u8, color.y as u8, color.z as u8, 255]));
            }
        };
        for pair in points.windows(2) {
            line(pair[0], pair[1]);
        }
        if points.len() > 2 && (options.mode != Mode::Line || options.closed) {
            line(points[points.len() - 1], points[0]);
        }
        let (show, fill) = match target.owner {
            Owner::Collision => {
                let v = cfg.viewport.Viewport_Collision_Color;
                (settings.MapEditor_BasicFilter_Collision, [v.x as u8, v.y as u8, v.z as u8, 180])
            }
            Owner::LightShell => (settings.MapEditor_BasicFilter_MapPiece, [255, 150, 40, 180]),
        };
        if !self.placing && options.preview && show {
            if let Ok((vertices, triangles)) = self.shape.geometry() {
                overlay.triangles.extend(triangles.into_iter().map(|t| (t.map(|i| vertices[i as usize]), fill)));
            }
        }
        scene::set_overlay(p, target.view, target.owner.key(), overlay)
    }
    fn hit(&self, ray: Ray) -> Option<usize> {
        self.shape
            .points
            .iter()
            .enumerate()
            .filter_map(|(i, &p)| Some((i, ray.hit_sphere(p, self.shape.options.point_size)?)))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i)
    }
    fn change(&self, host: &Host, id: ProjectId, preview: bool, f: impl FnOnce(&mut Self)) -> bool {
        let result = host.edit_project(id, |p| {
            self.shape.verify(p)?;
            let mut next = self.clone();
            f(&mut next);
            if preview {
                next.draw(p)
            } else {
                publish(p, next)
            }
        });
        if let Err(error) = result {
            tracing::debug!("Point tool: {error}");
        }
        true
    }
}

impl scene::Tools for Session {
    fn handles(&self, view: u32, choice: GizmoChoice) -> scene::Handles {
        let target = self.shape.target;
        if target.view != view {
            return scene::Handles::Objects;
        }
        if self.placing {
            return scene::Handles::Hidden;
        }
        let Some(&point) = self.selected.and_then(|i| self.shape.points.get(i)) else {
            return scene::Handles::Objects;
        };
        if choice.mode != GizmosMode::Translate {
            return scene::Handles::Hidden;
        }
        scene::Handles::Tool(GizmoTarget {
            what: scene::ToolTarget { owner: target.owner.key(), version: u64::from(self.shape.version) },
            place: Transform::new(point, Quaternion::IDENTITY, Vector3::ONE),
            can_be_scaled: false,
        })
    }
    fn drag(&self, host: &Host, id: ProjectId, view: u32, drag: &Drag<scene::ToolTarget>) -> bool {
        let target = self.shape.target;
        if target.view != view || drag.what.owner != target.owner.key() {
            return false;
        }
        let Some(index) = self.selected else {
            return true;
        };
        if drag.what.version != u64::from(self.shape.version)
            || drag.mode != GizmosMode::Translate
            || !finite(drag.to.position)
        {
            return true;
        }
        self.change(host, id, !drag.is_over, |s| s.shape.points[index] = drag.to.position)
    }
    fn is_painting(&self, _: &Host, _: ProjectId, view: u32) -> bool {
        self.shape.target.view == view && (self.placing || self.swallow.load(Ordering::Relaxed))
    }
    fn use_tools(&self, host: &Host, id: ProjectId, view: u32, tools: &mut ToolFrame) -> bool {
        if self.shape.target.view != view {
            return false;
        }
        let button = MousebindId::Viewport_Picking_Action;
        let held = self.swallow.load(Ordering::Relaxed);
        if !tools.input.is_mouse_down(button) || tools.input.is_mouse_released(button) {
            self.swallow.store(false, Ordering::Relaxed);
        }
        if !tools.can_pick || !tools.input.is_mouse_pressed(button) {
            return self.placing || held;
        }
        if self.placing {
            // Read the rendered depth before taking the project lock. Resource
            // loading and rendering can themselves need that lock.
            let point =
                tools.eye.look(tools.input.pointer, PickFrom::All).and_then(|hit| hit.point).filter(|p| finite(*p));
            self.swallow.store(true, Ordering::Relaxed);
            return self.change(host, id, false, |s| {
                s.missed = point.is_none();
                if let Some(point) = point {
                    s.shape.points.push(point);
                }
            });
        }
        let pick = self.hit(tools.ray);
        if pick.is_some() {
            self.swallow.store(true, Ordering::Relaxed);
        }
        if pick != self.selected {
            self.change(host, id, false, |s| s.selected = pick);
        }
        pick.is_some() || held
    }
}
