use super::*;
use crate::capture;
use point::TOOL;
use sb_contract::{Host, ProjectId};
use sb_render::{scene_pipeline::PickFrom, viewport_host::ToolFrame};
use sb_settings::{keybinds::key_from_code, MousebindId};
use sb_viewport::GizmoChoice;
use std::sync::atomic::{AtomicBool, Ordering};

pub(super) struct Hook {
    view: u32,
    id: u32,
    pub armed: AtomicBool,
    swallow: AtomicBool,
}

impl Hook {
    pub fn new(view: u32, id: u32) -> Self {
        Self { view, id, armed: AtomicBool::new(false), swallow: AtomicBool::new(false) }
    }
    fn active(&self, view: u32) -> bool {
        self.view == view && self.armed.load(Ordering::Acquire)
    }
}

impl scene::Tools for Hook {
    fn handles(&self, view: u32, _choice: GizmoChoice) -> scene::Handles {
        if self.active(view) {
            scene::Handles::Hidden
        } else {
            scene::Handles::Objects
        }
    }
    fn is_painting(&self, _: &Host, _: ProjectId, view: u32) -> bool {
        self.active(view)
    }

    fn use_tools(&self, host: &Host, project: ProjectId, view: u32, tools: &mut ToolFrame) -> bool {
        if view != self.view {
            return false;
        }
        let button = MousebindId::Viewport_Picking_Action;
        let took = self.swallow.load(Ordering::Acquire);
        if !tools.input.is_mouse_down(button) || tools.input.is_mouse_released(button) {
            self.swallow.store(false, Ordering::Release);
        }
        if !self.active(view) {
            return took;
        }
        if key_from_code("Escape").is_some_and(|k| tools.input.is_key_pressed(k)) {
            let _ = host.edit_project(project, |p| {
                if self.active(view) && capture::current(p, view) == Some(TOOL) {
                    point::stop(p, view);
                }
                Ok(())
            });
            return true;
        }
        if !tools.can_pick || !tools.input.is_mouse_pressed(button) {
            return true;
        }
        self.swallow.store(true, Ordering::Release);
        let before = host.read_project(project, |p| {
            let t = template::get(p, view)?;
            if t.id != self.id || capture::current(p, view) != Some(TOOL) {
                return Err(stale());
            }
            let version = p.documents().version(t.target.map).ok_or_else(stale)?;
            Ok((CreationTarget { version, ..t.target }, t.placement.revision, t.placement.marker, t.entry.clone()))
        });
        let Ok((target, revision, marker, source)) = before else {
            self.armed.store(false, Ordering::Release);
            return true;
        };
        let pointer = tools.input.pointer;
        let confirm = marker.is_some_and(|point| {
            let (at, in_front) = tools.eye.view.world_to_screen(point);
            in_front && at.distance(pointer) <= 10.
        });
        // The depth read can run queued scene updates, so no project lock may span it.
        let hit = if !confirm { tools.eye.look(pointer, PickFrom::All).and_then(|hit| hit.point) } else { None };
        let _ = host.edit_project(project, |p| {
            if !self.active(view) || capture::current(p, view) != Some(TOOL) {
                return Ok(());
            }
            let t = template::get(p, view)?;
            if t.id != self.id || t.placement.revision != revision {
                return Ok(());
            }
            let result = if !Arc::ptr_eq(&t.entry, &source) {
                Err(stale())
            } else {
                target.check(p).map(|_| ()).and_then(|()| {
                    if confirm {
                        point::place(p, target, self.id)
                    } else {
                        point::mark(p, view, self.id, hit)
                    }
                })
            };
            if let Err(error) = result {
                template::current(p, view, self.id)?.placement.error = Some(error.to_string());
                point::changed(p, view);
            }
            Ok(())
        });
        true
    }
}
