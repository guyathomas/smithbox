//! Per-view mouse capture. Ray queries do not acquire the project lock. A finished gesture
//! schedules a command through the same registry as an edit from the page.

use super::{
    display::{Face, Hit, Mode, Picking},
    Action, Request, Session,
};
use ed_map::scene;
use parking_lot::Mutex;
use sb_contract::{Call, Host, ProjectId};
use sb_render::viewport_host::ToolFrame;
use sb_settings::MousebindId;
use std::{
    collections::HashSet,
    sync::{Arc, Weak},
};

pub struct Hook {
    pub(super) view: u32,
    host: Weak<Host>,
    pub(super) version: u32,
    picking: Arc<Picking>,
    mode: Mode,
    stroke: Mutex<Stroke>,
    gates: Option<super::gates::Gesture>,
    nodes: Option<Arc<super::Source>>,
    brush: Option<super::brush::Gesture>,
}

#[derive(Default)]
struct Stroke {
    visited: HashSet<Face>,
    painted: Vec<Face>,
    last: Option<Hit>,
}

impl Hook {
    pub fn new(host: &Arc<Host>, view: u32, session: &Session) -> Self {
        Self {
            view,
            host: Arc::downgrade(host),
            version: session.version,
            picking: session.picking.clone(),
            mode: session.display.mode,
            stroke: Default::default(),
            gates: (session.display.mode == Mode::Gates).then(|| super::gates::Gesture::new(session)),
            nodes: matches!(session.display.mode, Mode::Node | Mode::Connect | Mode::NgpGate)
                .then(|| session.source.clone()),
            brush: super::brush::Gesture::new(session),
        }
    }

    fn send(&self, project: ProjectId, action: Action) {
        let Some(host) = self.host.upgrade() else { return };
        let request = Request { view: self.view, version: self.version, action };
        let Ok(args) = serde_json::to_value(request) else { return };
        if let Err(error) = host.call(Call { name: "map/navigation/action".to_owned(), project: Some(project), args }) {
            tracing::error!("Navigation gesture failed: {error}");
        }
    }
}

impl scene::Tools for Hook {
    fn is_painting(&self, _: &Host, _: ProjectId, view: u32) -> bool {
        view == self.view && matches!(self.mode, Mode::Paint | Mode::Brush | Mode::Gates)
    }

    fn use_tools(&self, host: &Host, project: ProjectId, view: u32, tools: &mut ToolFrame) -> bool {
        if view != self.view || self.mode == Mode::Off {
            return false;
        }
        let button = MousebindId::Viewport_Picking_Action;
        if let Some(gesture) = &self.brush {
            match gesture.frame(host, project, self, tools) {
                Ok(Some(action)) => self.send(project, action),
                Ok(None) => (),
                Err(error) => tracing::debug!("Navigation cursor: {error}"),
            }
        } else if let Some(gesture) = &self.gates {
            if let Some(edit) = gesture.frame(host, project, self, &self.picking, tools) {
                self.send(project, Action::Gate { edit });
            }
        } else if let Some(nodes) = &self.nodes {
            use super::nvm::NvmAction;
            use sb_navmesh::{nav_model::overlay::GATE_SIZE, nav_nvm::overlay::pick_node};
            if tools.can_pick && tools.input.is_mouse_pressed(button) {
                let ray = tools.ray;
                if self.mode == Mode::NgpGate {
                    let gate = nodes.ngp().ok().and_then(|map| {
                        sb_navmesh::nav_ngp::overlay::pick_gate(map, ray.origin, ray.direction, GATE_SIZE)
                    });
                    self.send(project, Action::Ngp { edit: super::ngp::NgpAction::Gate { gate, frame: false } });
                } else if let Some(node) =
                    nodes.nvm().ok().and_then(|map| pick_node(map, ray.origin, ray.direction, GATE_SIZE))
                {
                    let edit = if self.mode == Mode::Connect {
                        NvmAction::Connect { node }
                    } else {
                        NvmAction::Node { node, frame: false }
                    };
                    self.send(project, Action::Nvm { edit });
                }
            }
        } else if self.mode == Mode::Paint {
            let mut stroke = self.stroke.lock();
            if tools.input.is_mouse_down(button) {
                if tools.can_pick {
                    if let Some(hit) = self.picking.hit(tools.ray) {
                        if stroke.visited.insert(hit.face) {
                            stroke.painted.push(hit.face);
                        }
                        stroke.last = Some(hit);
                    }
                }
            } else if !stroke.painted.is_empty() {
                let finished = std::mem::take(&mut *stroke);
                drop(stroke);
                self.send(project, Action::Stroke { faces: finished.painted, last: finished.last });
            }
        } else if tools.can_pick && tools.input.is_mouse_pressed(button) {
            self.send(project, Action::Pick { hit: self.picking.hit(tools.ray) });
        }
        true
    }
}
