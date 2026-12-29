use super::*;
use sb_contract::{
    event::{ViewChange, ViewChanged},
    Event, Host, ProjectId,
};
use sb_io::{Quaternion, Vector2};
use sb_render::viewport_host::ToolFrame;
use sb_settings::{keybinds::key_from_code, GizmosMode, GizmosSpace, MousebindId};
use sb_viewport::{Drag, GizmoChoice, GizmoTarget, Ray, Transform};
use viewport::{Hit, Pick};

#[derive(Clone, Copy)]
pub(super) struct Press {
    mouse: Vector2,
    distance: f32,
}

pub(super) fn changed(p: &Project, view: u32) {
    p.emit(Event::ViewChanged(ViewChanged { project: p.id, editor: "map".into(), view, change: ViewChange::Filter }));
}

impl State {
    fn select_hit(&mut self, hit: Option<&Hit>, mouse: Vector2) {
        self.picked = None;
        self.change();
        let Some(h) = hit else { return };
        self.switch(Some(h.id));
        match &h.what {
            Pick::Handle(handle) => {
                self.select(handle.entry());
                self.picked = Some((handle.kind, handle.points[0]));
                self.pressed = Some(Press { mouse, distance: h.distance });
            }
            Pick::Segment(i) => self.select(Some(*i)),
            Pick::Triangle(_) => (),
        }
    }

    fn move_picked(&mut self, p: &mut Project, view: u32, world: Vector3, commit: bool) -> Result<()> {
        let c = self.active()?;
        let handle = self.picked().ok_or_else(stale)?;
        let next = edge::move_handle(c.content()?, handle, world.transform(&c.inverse));
        if commit {
            self.preview = None;
            let picked = self.picked;
            self.replace(p, view, next, self.selected, "Move EDGE point")?;
            self.picked = picked;
            self.change();
        } else {
            self.preview = Some(next);
        }
        Ok(())
    }

    fn input(&mut self, p: &mut Project, view: u32, tools: &ToolFrame, ray: Ray, hit: Option<Hit>) -> Result<bool> {
        let button = MousebindId::Viewport_Picking_Action;
        let down = tools.input.is_mouse_down(button);
        let pressed = tools.can_pick && tools.input.is_mouse_pressed(button);
        let released = tools.input.is_mouse_released(button) || !down;
        let mut redraw = self.hover != hit;
        self.hover = hit.clone();
        if self.mode.painting() {
            if down || pressed {
                if let Some(Hit { id, what: Pick::Triangle(key), .. }) = hit {
                    let c = self.part(id)?.clone();
                    redraw |= self.stroke.paint(&c, key, self.mode)?;
                }
            }
            if released && self.stroke.dirty() {
                std::mem::take(&mut self.stroke).commit(p, view)?;
                self.refresh(p, view)?;
                self.change();
                redraw = true;
            }
        } else if self.mode != Mode::Select {
            if self.drawing.is_some()
                && ["Escape", "Enter"]
                    .iter()
                    .filter_map(|name| key_from_code(name))
                    .any(|k| tools.input.is_key_pressed(k))
            {
                self.clear_gesture();
                self.change();
            } else if pressed {
                if let Some(target) = hit {
                    self.place(p, view, &target.into())?;
                } else {
                    self.change();
                    self.message = Some("Point at a loaded collision or an EDGE handle.".into());
                }
            }
        } else if let Some(press) = self.pressed {
            if released {
                self.pressed = None;
                if let Some(next) = self.preview.take() {
                    let picked = self.picked;
                    self.replace(p, view, next, self.selected, "Move EDGE point")?;
                    self.picked = picked;
                    self.change();
                }
            } else if self.preview.is_some() || press.mouse.distance(tools.input.pointer) > 4. {
                let world =
                    self.active()?.surface(ray, false).map_or(ray.origin + ray.direction * press.distance, |h| h.world);
                self.move_picked(p, view, world, false)?;
                redraw = true;
            }
        } else if pressed {
            self.select_hit(hit.as_ref(), tools.input.pointer);
            if released {
                self.pressed = None;
            }
        }
        Ok(redraw)
    }
}

impl Hook {
    fn with_project(
        &self,
        host: &Host,
        id: ProjectId,
        revision: u32,
        f: impl FnOnce(&mut State, &mut Project) -> Result<bool>,
    ) {
        let view = self.view;
        let result = host.edit_project(id, |p| {
            if !existing(p, view).is_some_and(|h| std::ptr::eq(h.as_ref(), self))
                || capture::current(p, view) != Some(TOOL)
            {
                return Ok(());
            }
            let mut s = self.state.lock();
            if s.mode == Mode::Off || s.revision != revision {
                return Ok(());
            }
            let redraw = match f(&mut s, p) {
                Err(e) => {
                    s.clear_gesture();
                    s.change();
                    s.message = Some(e.to_string());
                    true
                }
                Ok(redraw) => redraw,
            };
            if redraw || s.revision != revision {
                s.redraw(p, view);
            }
            if s.revision != revision {
                changed(p, view);
            }
            Ok(())
        });
        if let Err(error) = result {
            tracing::warn!("Sekiro collision input failed: {error}");
        }
    }
}

impl scene::Tools for Hook {
    fn handles(&self, view: u32, choice: GizmoChoice) -> scene::Handles {
        if view != self.view {
            return scene::Handles::Objects;
        }
        let s = self.state.lock();
        if !s.enabled() {
            return scene::Handles::Objects;
        }
        if s.mode != Mode::Select || choice.mode != GizmosMode::Translate || s.pressed.is_some() {
            return scene::Handles::Hidden;
        }
        let (Ok(c), Some(h)) = (s.active(), s.picked()) else { return scene::Handles::Hidden };
        if !c.visible {
            return scene::Handles::Hidden;
        }
        let orientation = if choice.space == GizmosSpace::World {
            Quaternion::IDENTITY
        } else {
            Transform::from_matrix(c.world).rotation
        };
        scene::Handles::Tool(GizmoTarget {
            what: scene::ToolTarget { owner: TOOL, version: u64::from(s.revision) },
            place: Transform::new(h.position.transform(&c.world), orientation, Vector3::ONE),
            can_be_scaled: false,
        })
    }
    fn drag(&self, host: &Host, project: ProjectId, view: u32, drag: &Drag<scene::ToolTarget>) -> bool {
        if view != self.view || drag.what.owner != TOOL {
            return false;
        }
        self.with_project(host, project, drag.what.version as u32, |s, p| {
            if s.probe(p, view) || !s.enabled() || !s.active()?.visible {
                return Ok(true);
            }
            if s.mode == Mode::Select && s.picked().is_some() && drag.mode == GizmosMode::Translate {
                s.move_picked(p, view, drag.to.position, drag.is_over)?;
            }
            Ok(true)
        });
        true
    }
    fn is_painting(&self, _: &Host, _: ProjectId, view: u32) -> bool {
        view == self.view && self.state.lock().enabled()
    }
    fn use_tools(&self, host: &Host, project: ProjectId, view: u32, tools: &mut ToolFrame) -> bool {
        if view != self.view {
            return false;
        }
        let ray = Ray::new(tools.ray.origin, tools.ray.direction.normalize());
        let (revision, hit, probe, enabled) = {
            let mut s = self.state.lock();
            if s.mode == Mode::Off {
                return false;
            }
            let button = MousebindId::Viewport_Picking_Action;
            // Collision bodies stream in after the tool opens. Revalidate the exact
            // geometry and visibility at both ends of a pointer gesture.
            let probe = s.next_probe.is_none_or(|after| tools.now >= after)
                || tools.input.is_mouse_pressed(button)
                || tools.input.is_mouse_released(button);
            if probe {
                s.next_probe = Some(tools.now + std::time::Duration::from_millis(550));
            }
            if !probe && !s.enabled() {
                return false;
            }
            let hit = (!probe && tools.can_pick).then(|| s.hit(ray, tools.settings)).flatten();
            if !probe
                && s.hover == hit
                && s.pressed.is_none()
                && !s.stroke.dirty()
                && s.drawing.is_none()
                && !tools.input.is_mouse_pressed(button)
                && !(s.mode.painting() && tools.input.is_mouse_down(button))
            {
                return true;
            }
            (s.revision, hit, probe, s.enabled())
        };
        self.with_project(host, project, revision, |s, p| {
            let hit = if probe {
                let invalidated = s.probe(p, view);
                if !s.enabled() || !enabled || invalidated {
                    return Ok(invalidated);
                }
                tools.can_pick.then(|| s.hit(ray, tools.settings)).flatten()
            } else {
                hit
            };
            s.input(p, view, tools, ray, hit)
        });
        enabled
    }
}
