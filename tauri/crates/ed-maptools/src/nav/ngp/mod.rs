//! DS2/S navmesh tools. The NGP's mesh indices pair with MSB parts in file order.
//! Gate identities are valid until the next topology rebuild.
pub(super) mod models;
mod strips;
mod targets;
use super::{
    data::{stale, Edited},
    display::{self, Face, Mode, PaintOp},
    faces, legacy_parts, Session,
};
use sb_contract::{AppError, Project, Result, TaskContext};
use sb_io::{SoulsFile, Vector3};
use sb_nav::ngp::ids;
use sb_navmesh::nav_ngp::{self as ngp, NgpMap};
use sb_settings::Localization;
use sb_viewport::BoundingBox;
use serde::{Deserialize, Serialize};
pub use targets::Stamp;
use targets::Targets;
use ts_rs::TS;

#[derive(Serialize, Deserialize, TS)]
#[serde(tag = "kind")]
pub enum NgpAction {
    Gate { gate: Option<usize>, frame: bool },
    Rebuild { picked: bool },
    Steep { picked: bool, slope: f32 },
    Under { selection: Vec<u32>, margin: f32 },
    Ladders { selection: Vec<u32> },
    Drop { run: f32, highest: f32 },
}

#[derive(Serialize, TS)]
pub struct NgpGate {
    pub id: u32,
    pub a: u32,
    pub b: u32,
    pub edges: i32,
    pub links: i16,
}

#[derive(Serialize, TS)]
pub struct NgpInfo {
    gates: Vec<NgpGate>,
    selected: Option<usize>,
    links: Vec<(i32, u32)>,
    selection: Vec<u32>,
    bounds: usize,
    ladders: Vec<targets::LadderInfo>,
    ledge: Option<(usize, usize, usize, f32)>,
}

fn ledge(s: &Session, map: &NgpMap) -> Option<(usize, usize, usize, f32)> {
    let pick = s.pick?;
    let i = pick.face.entry;
    let p = display::point(pick.point).ok()?.transform(&map.world.invert()?);
    let (a, b) = ngp::strips::nearest_open_edge(&map.ngp, i, p, 3.)?;
    let vertices = &map.ngp.meshes.get(i)?.vertices;
    let length = vertices.get(a)?.distance(*vertices.get(b)?);
    length.is_finite().then_some((i, a, b, length))
}

pub fn page(p: &Project, view: u32, s: &Session) -> Result<Option<NgpInfo>> {
    let Ok(map) = s.source.ngp() else { return Ok(None) };
    let ngp = &map.ngp;
    let gates = ngp
        .gates
        .iter()
        .map(|g| NgpGate {
            id: g.id,
            a: ids::mesh_of(g.mesh_a_id),
            b: ids::mesh_of(g.mesh_b_id),
            edges: g.edge_count,
            links: g.link_count,
        })
        .collect();
    let mut links = Vec::new();
    if let Some(gate) = s.ngp_gate.and_then(|i| ngp.gates.get(i)) {
        for offset in 0..i32::from(gate.link_count) {
            let i = i32::from(gate.link_start) + offset;
            let Some(link) = ngp.gate_links.get(i as usize) else { continue };
            links.push((link.target_gate, ids::mesh_of(link.edge_ref)));
        }
    }
    let targets = Targets::read(p, view, s)?;
    Ok(Some(NgpInfo {
        gates,
        selected: s.ngp_gate,
        links,
        selection: targets.stamp.selection,
        bounds: targets.bounds.len(),
        ladders: targets.ladders.into_iter().map(|l| l.info).collect(),
        ledge: ledge(s, map),
    }))
}

pub fn select(s: &mut Session, index: Option<usize>, frame: bool) -> Result<Option<BoundingBox>> {
    let map = s.source.ngp()?;
    let mut bounds = None;
    if let Some(i) = index {
        let gate = map.ngp.gates.get(i).ok_or_else(stale)?;
        if frame {
            let position = gate.position.transform(&map.world);
            let lines = ngp::overlay::gate_edge_lines(map, i, Vector3::ZERO);
            let points = std::iter::once(position).chain(lines.into_iter().flatten());
            bounds = BoundingBox::from_points(points.filter(|p| display::point(display::xyz(*p)).is_ok()));
        }
    }
    s.ngp_gate = index;
    Ok(bounds)
}

pub fn apply(
    cx: &TaskContext,
    view: u32,
    s: &mut Session,
    action: NgpAction,
    frame: &mut Option<BoundingBox>,
    stamp: &mut Option<Stamp>,
) -> Result<Option<Edited>> {
    let map = s.source.ngp()?;
    let file = &map.ngp;
    let loc = &cx.shared().get::<Localization>();
    let picked = s.pick.map(|p| p.face.entry);
    let target = |selection: Vec<u32>| {
        let targets = cx.read(|p| Targets::read(p, view, s))?;
        if targets.stamp.selection != selection {
            return Err(stale());
        }
        Ok(targets)
    };
    let (after, message) = match action {
        NgpAction::Gate { gate, frame: look } => {
            *frame = select(s, gate, look)?;
            return Ok(None);
        }
        NgpAction::Steep { picked: only, slope } => {
            if !(20.0..=89.).contains(&slope) || only && picked.is_none() {
                return Err(stale());
            }
            let faces: Vec<_> = ngp::steep_faces(map, slope, 0, |i| !only || Some(i) == picked)
                .into_iter()
                .map(|(entry, face)| Face { entry, face })
                .collect();
            if faces.is_empty() {
                s.message = Some(loc.format("MAP_Navigation_Ngp_Steep_None", &[&format!("{slope:.0}")]));
            }
            return faces::paint(&s.source, &faces, PaintOp::Type, 0x40);
        }
        NgpAction::Under { selection, margin } => {
            if !(0.0..=10.).contains(&margin) {
                return Err(stale());
            }
            let targets = target(selection)?;
            *stamp = Some(targets.stamp);
            let faces: Vec<_> = ngp::faces_in_boxes(map, targets.bounds, margin)
                .into_iter()
                .map(|(entry, face)| Face { entry, face })
                .collect();
            if faces.is_empty() {
                s.message = Some(loc.get("MAP_Navigation_Ngp_Under_None").to_owned());
            }
            return faces::paint(&s.source, &faces, s.display.paint_op, s.display.paint_value);
        }
        NgpAction::Rebuild { picked: only } => {
            legacy_parts::ready(cx, s)?;
            let changed = if only { vec![picked.ok_or_else(stale)?] } else { (0..file.meshes.len()).collect() };
            let after = ngp::rebuild(file, &changed, false)?;
            if file.to_bytes()? == after.to_bytes()? {
                s.message = Some(loc.get("MAP_Navigation_Ngp_Rebuild_Same").to_owned());
                return Ok(None);
            }
            let message =
                loc.format("MAP_Navigation_Ngp_Rebuilt", &[&changed.len(), &file.gates.len(), &after.gates.len()]);
            (after, message)
        }
        NgpAction::Ladders { selection } => {
            legacy_parts::ready(cx, s)?;
            let targets = target(selection)?;
            *stamp = Some(targets.stamp);
            strips::ladders(cx, file, targets.ladders, picked)?
        }
        NgpAction::Drop { run, highest } => {
            legacy_parts::ready(cx, s)?;
            if !(0.0..=5.).contains(&run) || !(1.0..=200.).contains(&highest) {
                return Err(AppError::invalid("Invalid drop distance"));
            }
            let (mesh, a, b, _) = ledge(s, map).ok_or_else(stale)?;
            strips::drop(loc, file, mesh, a, b, run, highest)?
        }
    };
    let mut next = map.clone();
    next.ngp = after;
    s.ngp_gate = None;
    s.pick = None;
    if s.display.mode == Mode::NgpGate {
        s.display.mode = Mode::Off
    }
    s.message = Some(message);
    Ok(Some(Edited::Ngp(Box::new(next))))
}
