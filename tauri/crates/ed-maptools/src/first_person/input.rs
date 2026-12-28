//! Input arriving on the presenter thread. Project lock always precedes tool lock.
//! Nothing keeps a reference to a project or its viewport when they close.
use super::{capture, collision_world, spawn::Player, Hook, TOOL};
use ed_map::scene::Tools;
use sb_contract::{Host, ProjectId};
use sb_render::viewport_host::{ToolFrame, Walk};
use sb_settings::{MousebindId, Settings};

impl Tools for Hook {
    fn handles(&self, view: u32, _: sb_viewport::GizmoChoice) -> ed_map::scene::Handles {
        if self.is_painting_view(view) {
            ed_map::scene::Handles::Hidden
        } else {
            ed_map::scene::Handles::Objects
        }
    }
    fn is_painting(&self, _: &Host, _: ProjectId, view: u32) -> bool {
        self.is_painting_view(view)
    }
    fn hide_helpers(&self, view: u32) -> bool {
        view == self.index && self.state.lock().session.as_ref().is_some_and(|s| s.hidden)
    }

    fn walk(&self, host: &Host, project: ProjectId, view: u32, frame: &mut Walk) -> bool {
        if view != self.index || self.state.lock().session.is_none() {
            return false;
        }
        let mut exit = None;
        let walking = host
            .read_project(project, |p| {
                let Some(set) = collision_world::current(p, view) else {
                    return Ok(true);
                };
                let player = Player::new(&p.shared.get::<Settings>().map_editor);
                let mut state = self.state.lock();
                state.recheck(&set, player);
                let Some(spawn) = state.spawn else { return Ok(false) };
                let Some(session) = &mut state.session else { return Ok(false) };
                if set.meshes().is_empty() || session.frame(frame, &set, player, spawn) {
                    exit = Some(state.serial);
                }
                Ok(true)
            })
            .unwrap_or(false);
        if let Some(serial) = exit {
            let _ = host.edit_project(project, |p| {
                let same_session = {
                    let state = self.state.lock();
                    state.serial == serial && state.session.is_some()
                };
                if same_session && capture::current(p, view) == Some(TOOL) {
                    super::stop(p, view);
                    capture::release(p, view, TOOL);
                }
                Ok(())
            });
        }
        walking
    }

    fn use_tools(&self, host: &Host, project: ProjectId, view: u32, tools: &mut ToolFrame) -> bool {
        if view != self.index {
            return false;
        }
        let button = MousebindId::Viewport_Picking_Action;
        {
            let state = self.state.lock();
            if !state.picking && !state.swallow {
                return false;
            }
        }
        let mut release = false;
        let taken = host
            .read_project(project, |p| {
                let mut state = self.state.lock();
                if state.swallow && (!tools.input.is_mouse_down(button) || tools.input.is_mouse_released(button)) {
                    state.swallow = false;
                    release = !state.picking;
                }
                if !state.picking {
                    return Ok(true);
                }
                let world = collision_world::current(p, view);
                let player = Player::new(&p.shared.get::<Settings>().map_editor);
                let previous = state.hover.take();
                if let Some(world) = &world {
                    state.recheck(world, player);
                    if tools.can_pick {
                        if let Some(hit) = world.ray_cast(tools.ray.origin, tools.ray.direction, 100_000.) {
                            state.hover = Some(player.evaluate(world, &hit));
                        }
                    }
                }
                let clicked = tools.can_pick && tools.input.is_mouse_pressed(button);
                if clicked {
                    state.swallow = true;
                    match (&world, state.hover) {
                        (Some(world), Some(hover)) => {
                            state.spawn = Some(player.settle(world, hover.feet));
                            state.picking = false;
                            state.hover = None;
                            state.message = None;
                        }
                        (Some(_), None) => state.message = Some("Nothing_Hit"),
                        _ => state.message = Some("Wait_Build"),
                    }
                    super::changed(p, view);
                }
                if clicked || state.hover != previous {
                    state.draw(p, view);
                }
                Ok(true)
            })
            .unwrap_or(false);
        if release {
            let _ = host.edit_project(project, |p| {
                let state = self.state.lock();
                if !state.picking && !state.swallow && state.session.is_none() {
                    capture::release(p, view, TOOL);
                }
                Ok(())
            });
        }
        taken
    }
}

impl Hook {
    fn is_painting_view(&self, view: u32) -> bool {
        if view != self.index {
            return false;
        }
        let state = self.state.lock();
        state.picking || state.swallow
    }
}
