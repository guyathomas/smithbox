//! Input arriving on the presenter thread. Project lock always precedes tool lock.
//! Nothing keeps a reference to a project or its viewport when they close.
use super::{capture, collision_world, spawn::Player, CollisionSet, Hook, State, TOOL};
use ed_map::scene::Tools;
use sb_contract::{Host, ProjectId};
use sb_render::viewport_host::{ToolFrame, Walk};
use sb_settings::{MapEditorSettings, MousebindId, Settings};
use sb_viewport::Ray;
use std::sync::Arc;

impl State {
    pub(super) fn refresh_pick(&mut self, enabled: bool, building: bool, world: Option<&Arc<CollisionSet>>) {
        if !enabled || (!building && world.is_none_or(|s| s.meshes().is_empty())) {
            self.cancel_pick();
        } else if building {
            self.hover = None;
        } else if self.message == Some("Wait_Build") {
            self.message = None;
        }
    }

    pub(super) fn pick_frame(
        &mut self,
        config: &MapEditorSettings,
        building: bool,
        world: Option<&Arc<CollisionSet>>,
        ray: Option<Ray>,
        clicked: bool,
    ) -> bool {
        self.refresh_pick(config.MapEditor_ModelLoad_Collisions, building, world);
        if !self.picking {
            return false;
        }
        let player = Player::new(config);
        // A forced rebuild leaves the last set available for walking. Neither
        // the old hover nor a new hit on that set may place a spawn.
        let world = world.filter(|_| !building);
        self.hover = None;
        if let Some(world) = world {
            self.recheck(world, player);
            if let Some(hit) = ray.and_then(|r| world.ray_cast(r.origin, r.direction, 100_000.)) {
                self.hover = Some(player.evaluate(world, &hit));
            }
        }
        if clicked {
            self.swallow = true;
            match (world, self.hover) {
                (Some(world), Some(hover)) => {
                    self.spawn = Some(player.settle(world, hover.feet));
                    self.picking = false;
                    self.hover = None;
                    self.message = None;
                }
                (Some(_), None) => self.message = Some("Nothing_Hit"),
                _ => self.message = Some("Wait_Build"),
            }
        }
        true
    }
}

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
                let (world, building) = collision_world::current_and_building(p, view);
                let settings = p.shared.get::<Settings>();
                let previous = state.hover;
                let clicked = tools.can_pick && tools.input.is_mouse_pressed(button);
                let taken = state.pick_frame(
                    &settings.map_editor,
                    building,
                    world.as_ref(),
                    tools.can_pick.then_some(tools.ray),
                    clicked,
                );
                release = !taken;
                if clicked || release {
                    super::changed(p, view);
                }
                if clicked || release || state.hover != previous {
                    state.draw(p, view);
                }
                Ok(taken)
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
