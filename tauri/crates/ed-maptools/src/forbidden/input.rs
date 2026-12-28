use super::*;
use sb_contract::{
    event::{ViewChange, ViewChanged},
    Event, Host, ProjectId,
};
use sb_render::{scene_pipeline::PickFrom, viewport_host::ToolFrame};
use sb_settings::{GizmosSpace, MousebindId};
use sb_viewport::{Drag, GizmoChoice, GizmoTarget};

fn changed(p: &Project, view: u32) {
    p.emit(Event::ViewChanged(ViewChanged { project: p.id, editor: "map".into(), view, change: ViewChange::Filter }));
}

impl scene::Tools for Hook {
    fn handles(&self, view: u32, choice: GizmoChoice) -> scene::Handles {
        if self.view != view {
            return scene::Handles::Objects;
        }
        let state = self.state.lock();
        if !state.editing {
            return scene::Handles::Objects;
        }
        let (Some(map), Some(entry)) = (state.map(), state.entry()) else { return scene::Handles::Hidden };
        if state.placing {
            return scene::Handles::Hidden;
        }
        scene::Handles::Tool(GizmoTarget {
            what: scene::ToolTarget { owner: TOOL, version: u64::from(state.revision) },
            place: boxes::gizmo(entry, map.root, choice.space == GizmosSpace::World),
            can_be_scaled: true,
        })
    }

    fn drag(&self, host: &Host, project: ProjectId, view: u32, drag: &Drag<scene::ToolTarget>) -> bool {
        if view != self.view || drag.what.owner != TOOL {
            return false;
        }
        let result = host.edit_project(project, |p| {
            let mut state = self.state.lock();
            state.refresh(p, view)?;
            if !state.editing || state.placing || u64::from(state.revision) != drag.what.version {
                return Ok(());
            }
            let (Some(map), Some(index), Some(entry)) = (state.map(), state.selected, state.entry()) else {
                return Ok(());
            };
            let Some(next) = boxes::moved(entry, map.root, drag.from, drag.to, drag.mode) else { return Ok(()) };
            if drag.is_over {
                let mut data = map.data.as_deref().expect("Entry is in a file").clone();
                data.entries[index] = next;
                let result = edit::replace(p, map, data, "Transform forbidden region");
                state.change();
                state.refresh(p, view)?;
                state.redraw(p, view);
                changed(p, view);
                result?;
            } else {
                state.preview = Some(next);
                state.redraw(p, view);
            }
            Ok(())
        });
        if let Err(error) = result {
            tracing::warn!("Forbidden region drag failed: {error}");
        }
        true
    }

    fn is_painting(&self, _: &Host, _: ProjectId, view: u32) -> bool {
        view == self.view && self.state.lock().editing
    }

    fn use_tools(&self, host: &Host, project: ProjectId, view: u32, tools: &mut ToolFrame) -> bool {
        if view != self.view {
            return false;
        }
        let button = MousebindId::Viewport_Picking_Action;
        let down = tools.input.is_mouse_down(button);
        let pressed = tools.can_pick && tools.input.is_mouse_pressed(button);
        let (placing, taken, revision, current) = {
            let mut state = self.state.lock();
            if !state.editing {
                return false;
            }
            let taken = state.swallow;
            if !down || tools.input.is_mouse_released(button) {
                state.swallow = false;
            }
            (state.placing, taken, state.revision, state.current)
        };
        // Read back outside the project and tool locks, as the renderer can run queued changes.
        let hit = if placing && pressed {
            tools.eye.look(tools.input.pointer, PickFrom::All).and_then(|hit| hit.point)
        } else {
            None
        };
        if pressed {
            let result = host.edit_project(project, |p| {
                let mut state = self.state.lock();
                state.refresh(p, view)?;
                // A focus change or undo can move the target while the depth read runs.
                if !state.editing || state.placing != placing || state.revision != revision || state.current != current
                {
                    return Ok(true);
                }
                if placing {
                    state.swallow = true;
                    if let (Some(point), Some(map)) = (hit, state.map()) {
                        let entry = edit::from_world(map, point, state.new_type(), true)?;
                        let id = map.id;
                        let index = edit::add(p, map, entry)?;
                        state.select(id, Some(index));
                        state.placing = false;
                        state.refresh(p, view)?;
                    }
                    state.missed = hit.is_none();
                } else if let Some(choice) = state.pick(&p.shared.get::<Settings>().map_editor, &tools.ray) {
                    state.select(choice.id, Some(choice.index));
                    state.swallow = true;
                } else {
                    return Ok(taken);
                }
                state.redraw(p, view);
                changed(p, view);
                Ok(true)
            });
            return result.unwrap_or_else(|error| {
                tracing::warn!("Forbidden region pick failed: {error}");
                true
            });
        }
        let _ = host.read_project(project, |p| {
            let mut state = self.state.lock();
            if !state.editing || state.placing != placing || state.revision != revision || state.current != current {
                return Ok(());
            }
            let hover = if tools.can_pick && !placing {
                state.pick(&p.shared.get::<Settings>().map_editor, &tools.ray)
            } else {
                None
            };
            if hover != state.hover || (!down && state.preview.is_some()) {
                if !down {
                    state.preview = None;
                }
                state.hover = hover;
                state.redraw(p, view);
            }
            Ok(())
        });
        taken || placing
    }
}
