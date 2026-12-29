//! Gate edits use map coordinates. The preview snaps to the same connection edges as
//! the committed edit, without changing either gate or its cost table until release.
use super::{
    data::{stale, Edited, Source},
    display::{self, point, xyz, Display, Picking},
    operation, Session,
};
use ed_map::scene;
use parking_lot::Mutex;
use sb_contract::{AppError, Host, ProjectId, Result, TaskContext};
use sb_io::{Matrix4x4, Vector3};
use sb_navmesh::nav_model::{
    gates::{self, GateEdit, GateStatus},
    overlay::{self, OverlayLayer},
    NavigationMap, NavmeshSet,
};
use sb_render::viewport_host::ToolFrame;
use sb_settings::{Localization, MousebindId, Settings};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use ts_rs::TS;

pub const LAYER: &str = "navigation-gates";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct GateSelection {
    pub entry: usize,
    pub gate: Option<usize>,
}

impl GateSelection {
    pub fn validate(&self, source: &Source, display: &Display) -> Result<()> {
        let owner = source.modern()?.navmeshes().get(self.entry).ok_or_else(stale)?;
        if !display.includes(source, self.entry) || self.gate.is_some_and(|g| g >= owner.gate_nodes.len()) {
            return Err(stale());
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, TS)]
#[serde(tag = "kind")]
pub enum GateAction {
    Choose { selection: GateSelection },
    Rebuild { all: bool, join: f32 },
    Recompute,
    Add { target: usize },
    Remove { gate: usize },
    Move { position: [f32; 3] },
    Cost { a: usize, b: usize, metres: Option<f32> },
}

#[derive(Clone, Serialize, TS)]
pub struct GateRow {
    position: [f32; 3],
    status: String,
    target: i16,
    partner: i16,
    costs: Vec<Option<f32>>,
}

#[derive(Clone, Serialize, TS)]
pub struct Gates {
    selection: Option<GateSelection>,
    unpaired: usize,
    broken: usize,
    neighbours: Vec<usize>,
    rows: Vec<GateRow>,
}

#[derive(Default, Clone, Copy, Debug, Serialize, TS)]
pub struct Warnings {
    unpaired: usize,
    broken: usize,
}
impl Warnings {
    pub fn new(map: &NavigationMap, set: NavmeshSet) -> Self {
        let mut warnings = Self::default();
        for (owner, entry) in map.entries_of(set) {
            for gate in 0..entry.gate_nodes.len() {
                match gates::status(map, owner, gate) {
                    GateStatus::Unpaired => warnings.unpaired += 1,
                    GateStatus::Broken => warnings.broken += 1,
                    _ => (),
                }
            }
        }
        warnings
    }
}

pub fn page(session: &Session) -> Option<Gates> {
    let source = &session.source;
    let map = source.modern().ok()?;
    let warnings = source.roster.as_ref()?.gate_warnings[usize::from(session.display.o_set)];
    let mut result = Gates {
        selection: session.gates,
        unpaired: warnings.unpaired,
        broken: warnings.broken,
        neighbours: Vec::new(),
        rows: Vec::new(),
    };
    if let Some(GateSelection { entry, .. }) = session.gates {
        let nodes = &map.navmeshes().get(entry)?.gate_nodes;
        result.neighbours = gates::neighbours(map, entry);
        result.rows = nodes
            .iter()
            .enumerate()
            .map(|(index, node)| GateRow {
                position: xyz(node.position),
                status: format!("{:?}", gates::status(map, entry, index)),
                target: node.connected_navmesh_index,
                partner: node.node_sub_id,
                costs: node
                    .neighbour_gate_node_costs
                    .iter()
                    .take(nodes.len())
                    .map(|&cost| gates::cost_metres(cost))
                    .collect(),
            })
            .collect();
    }
    Some(result)
}

pub fn apply(cx: &TaskContext, session: &mut Session, action: GateAction) -> Result<Option<Edited>> {
    let source = &session.source;
    let old = source.modern()?;
    if let GateAction::Choose { selection } = action {
        selection.validate(source, &session.display)?;
        session.gates = Some(selection);
        session.selected = Some(selection.entry);
        return Ok(None);
    }
    let selection = session.gates;
    if let Some(selection) = selection {
        selection.validate(source, &session.display)?;
    }
    let selected = || selection.map(|s| s.entry).ok_or_else(stale);
    let matrices = (0..source.entries.len()).map(|i| source.to_map(i)).collect::<Result<Vec<_>>>()?;
    let to_map = |i: usize, _: &sb_nav::nva::Navmesh| matrices[i];
    let mut map = old.clone();
    let (edit, key) = match action {
        GateAction::Rebuild { all, join } => {
            if !(0.5..=20.0).contains(&join) {
                return Err(AppError::invalid("Invalid gate join distance"));
            }
            let owners =
                if all { old.entries_of(session.display.set()).map(|(i, _)| i).collect() } else { vec![selected()?] };
            let edit = gates::rebuild(&mut map, &owners, &to_map, join)?;
            if let Some(s) = &mut session.gates {
                s.gate = None;
            }
            (edit, "MAP_Navigation_Gates_Rebuilt")
        }
        GateAction::Add { target } => {
            let entry = selected()?;
            if !gates::neighbours(old, entry).contains(&target) {
                return Err(stale());
            }
            let edit = operation(cx, gates::add(&mut map, entry, target, None, &to_map))?;
            (edit, "MAP_Navigation_Gates_Added")
        }
        GateAction::Recompute => {
            gates::recompute_costs(&mut map, selected()?, &to_map)?;
            (GateEdit::default(), "MAP_Navigation_Gates_Recomputed")
        }
        GateAction::Remove { gate } => {
            let entry = selected()?;
            if gate >= old.navmeshes()[entry].gate_nodes.len() {
                return Err(stale());
            }
            let edit = gates::remove(&mut map, entry, gate);
            if let Some(s) = &mut session.gates {
                s.gate = None;
            }
            (edit, "MAP_Navigation_Gates_Removed")
        }
        GateAction::Move { position } => {
            let gate = selection.and_then(|s| s.gate).ok_or_else(stale)?;
            let edit = operation(cx, gates::move_to(&mut map, selected()?, gate, point(position)?, &to_map))?;
            (edit, "MAP_Navigation_Gates_Moved")
        }
        GateAction::Cost { a, b, metres } => {
            let entry = selected()?;
            let count = old.navmeshes()[entry].gate_nodes.len();
            if a == b || a.max(b) >= count || metres.is_some_and(|m| !m.is_finite() || m < 0.0) {
                return Err(AppError::invalid("Invalid gate cost"));
            }
            let cost = metres.map_or(gates::UNREACHABLE, gates::encode_cost);
            gates::set_cost(&mut map, entry, a, b, cost);
            (GateEdit::default(), "MAP_Navigation_Gates_Cost_Set")
        }
        GateAction::Choose { .. } => unreachable!(),
    };
    session.message =
        Some(cx.shared().get::<Localization>().format(key, &[&edit.added, &edit.removed, &edit.touched.len()]));
    if old.navmeshes().iter().zip(map.navmeshes()).all(|(a, b)| a.gate_nodes == b.gate_nodes) {
        return Ok(None);
    }
    Ok(Some(Edited::Havok(Box::new(map))))
}

pub fn draw(session: &Session, settings: &Settings, preview: Option<Vector3>) -> Result<scene::Overlay> {
    let Some(selection) = session.gates.filter(|_| session.display.shown) else { return Ok(Default::default()) };
    let source = &session.source;
    let original = source.modern()?.navmeshes().get(selection.entry).ok_or_else(stale)?;
    let mut prepared;
    let entry = if let (Some(position), Some(gate)) = (preview, selection.gate) {
        prepared = original.clone();
        prepared.gate_nodes.get_mut(gate).ok_or_else(stale)?.position = position;
        &prepared
    } else {
        original
    };
    let costs = session.display.layers().contains(OverlayLayer::GateCosts);
    let batches = overlay::highlight_gates(entry, selection.gate, &source.world, costs);
    let mut drawing = display::colour(batches, session.display.opacity, settings).overlay;
    let nodes = &entry.gate_nodes;
    let position = |i: usize| nodes[i].position.transform(&source.world);
    for (i, node) in nodes.iter().enumerate() {
        let at = position(i);
        drawing.labels.push((at, i.to_string()));
        if costs {
            for (j, &cost) in node.neighbour_gate_node_costs.iter().enumerate().take(nodes.len()).skip(i + 1) {
                if let Some(metres) = gates::cost_metres(cost) {
                    let value = format!("{metres:.1}");
                    drawing.labels.push(((at + position(j)) * 0.5, format!("{} m", value.trim_end_matches(".0"))));
                }
            }
        }
    }
    Ok(drawing)
}

struct Drag {
    selection: GateSelection,
    inverse: Matrix4x4,
    y: f32,
    start: Vector3,
    last: Vector3,
}

pub struct Gesture {
    source: Arc<Source>,
    display: Display,
    selection: Option<GateSelection>,
    drag: Mutex<Option<Drag>>,
}
impl Gesture {
    pub fn new(session: &Session) -> Self {
        Self {
            source: session.source.clone(),
            display: session.display.clone(),
            selection: session.gates,
            drag: Default::default(),
        }
    }

    pub fn frame(
        &self,
        host: &Host,
        project: ProjectId,
        hook: &super::input::Hook,
        picking: &Picking,
        tools: &ToolFrame,
    ) -> Option<GateAction> {
        let map = self.source.modern().ok()?;
        let button = MousebindId::Viewport_Picking_Action;
        let mut drag = self.drag.lock();
        let ray = tools.ray;
        if let Some(d) = drag.as_mut() {
            let direction = ray.direction.normalize();
            let t = (d.y - ray.origin.y) / direction.y;
            if direction.y.abs() > 1e-4 && t.is_finite() && t > 0.0 {
                let hit = (ray.origin + direction * t).transform(&d.inverse);
                let snapped = gates::preview_position(map, d.selection.entry, d.selection.gate?, hit, &|i, _| {
                    self.source.entry_world(i) * d.inverse
                })
                .ok()
                .flatten();
                if let Some(position) = snapped.filter(|p| *p != d.last && point(xyz(*p)).is_ok()) {
                    d.last = position;
                    let _ = host.read_project(project, |p| {
                        let session =
                            super::session(p, hook.view).filter(|s| s.version == hook.version).ok_or_else(stale)?;
                        display::set(p, hook.view, LAYER, draw(session, &p.shared.get::<Settings>(), Some(position))?)
                    });
                }
            }
            if !tools.input.is_mouse_down(button) {
                let end = drag.take()?;
                if end.start != end.last {
                    return Some(GateAction::Move { position: xyz(end.last) });
                }
            }
            return None;
        }
        if !tools.can_pick || !tools.input.is_mouse_pressed(button) {
            return None;
        }
        let gate = overlay::pick_gate(map, self.display.set(), ray.origin, ray.direction, &self.source.world)
            .filter(|(entry, _)| self.display.includes(&self.source, *entry));
        let Some((entry, index)) = gate else {
            let entry = picking.hit(ray)?.face.entry;
            return Some(GateAction::Choose { selection: GateSelection { entry, gate: None } });
        };
        let selection = GateSelection { entry, gate: Some(index) };
        if Some(selection) == self.selection {
            let start = map.navmeshes()[entry].gate_nodes[index].position;
            let inverse = self.source.world.invert()?;
            let y = start.transform(&self.source.world).y;
            *drag = Some(Drag { selection, inverse, y, start, last: start });
            None
        } else {
            Some(GateAction::Choose { selection })
        }
    }
}
