//! First-person collision for the maps in a view. Readers get immutable trees. Loading assets,
//! decoding Havok and building new trees never hold the project lock.

mod assemble;
mod snapshot;

use assemble::Built;
use ed_map::session::{FileKind, MapBank, MapSession, MapSource, Publish};
use parking_lot::Mutex;
use sb_collision::world::CollisionSet as ViewCollisionSet;
use sb_contract::{AppError, DocId, ErrorCode, Part, Project, Registry, Result, TaskContext};
use serde::{Deserialize, Serialize};
use snapshot::{Snapshot, Stamp};
use std::{collections::HashMap, sync::Arc};
use ts_rs::TS;

/// The map-only collision for Assign Collision Below has its own layer
/// preference and must never replace the active first-person world.
pub(crate) struct GroundQuery {
    stamp: Stamp,
    pub set: Arc<ViewCollisionSet>,
}

impl GroundQuery {
    pub fn check(&self, p: &Project, view: u32, maps: &std::collections::HashSet<DocId>) -> Result<()> {
        if self.stamp != Stamp::ground(p, view, maps)? {
            return Err(AppError::conflict("The map or its collision changed. Try again."));
        }
        Ok(())
    }
}

pub(crate) fn ground(cx: &TaskContext, view: u32, maps: &std::collections::HashSet<DocId>) -> Result<GroundQuery> {
    let snapshot = cx.read(|p| Snapshot::capture(p, Stamp::ground(p, view, maps)?))?;
    let temporary = Claim { slot: Default::default(), previous: None, before: None };
    let built = assemble::run(cx, snapshot, &temporary)?;
    Ok(GroundQuery { stamp: built.stamp, set: built.set })
}

pub fn register(r: &mut Registry) {
    r.service::<dyn MapBank>(Arc::new(Release));
    r.query("map/collision-world/status", |project, view: View| Ok(status(project, view.view)));
    r.task("map/collision-world/build", |cx, args: Build| {
        build_view(&cx, args.view, args.force)?;
        cx.read(|project| Ok(status(project, args.view)))
    });
}

#[derive(Deserialize, TS)]
struct View {
    view: u32,
}

#[derive(Deserialize, TS)]
struct Build {
    view: u32,
    force: bool,
}

#[derive(Debug, Clone, Default, Serialize, TS)]
pub struct Status {
    pub building: bool,
    pub failed: bool,
    pub out_of_date: bool,
    pub maps: usize,
    pub done: usize,
    pub total: usize,
    pub map_parts: usize,
    pub map_parts_fallback: usize,
    pub map_parts_missing: usize,
    pub map_parts_filtered: usize,
    pub map_triangles: usize,
    pub asset_placements: usize,
    pub asset_models: usize,
    pub asset_models_missing: usize,
    pub asset_triangles: usize,
    pub memory_bytes: usize,
    pub milliseconds: usize,
    pub errors: Vec<String>,
}

#[derive(Default)]
struct Worlds(HashMap<u32, Arc<Mutex<Slot>>>);
impl Part for Worlds {}

#[derive(Default)]
struct Slot {
    last: Option<Arc<Built>>,
    status: Status,
}

struct Release;
impl MapBank for Release {
    fn kind(&self) -> FileKind {
        FileKind::MSB
    }
    fn read(&self, _: &TaskContext, _: &MapSource) -> Result<Option<Publish>> {
        Ok(None)
    }
    fn unload(&self, project: &mut Project, map: DocId) {
        let view = project.parts.get::<MapSession>().and_then(|s| s.map(map)).map(|m| m.view());
        if let (Ok(view), Ok(worlds)) = (view, project.parts.get_mut::<Worlds>()) {
            worlds.0.remove(&view);
        }
    }
}

fn slot(project: &Project, view: u32) -> Option<&Arc<Mutex<Slot>>> {
    project.parts.get::<Worlds>().ok()?.0.get(&view)
}

/// Cheap enough for the camera's input hook. The first stale frame must stop using the old collision,
/// including after Undo, a map placement change or switching between low and high collision.
pub fn current(project: &Project, view: u32) -> Option<Arc<ViewCollisionSet>> {
    current_and_building(project, view).0
}

/// Take one snapshot so a completed build cannot pair its ready flag with
/// the previous set. Picking checks this every frame without cloning errors.
pub(crate) fn current_and_building(project: &Project, view: u32) -> (Option<Arc<ViewCollisionSet>>, bool) {
    let Some(slot) = slot(project, view) else { return (None, false) };
    let (last, building) = {
        let slot = slot.lock();
        (slot.last.clone(), slot.status.building)
    };
    (last.filter(|last| last.stamp.matches(project, view)).map(|last| last.set.clone()), building)
}

pub fn status(project: &Project, view: u32) -> Status {
    let Some(slot) = slot(project, view) else { return Status { out_of_date: true, ..Default::default() } };
    let slot = slot.lock();
    let mut status = slot.status.clone();
    status.out_of_date = slot.last.as_ref().is_none_or(|b| !b.stamp.matches(project, view));
    status
}

/// Releases the build claim on cancellation, worker panic and project closure as well.
struct Claim {
    slot: Arc<Mutex<Slot>>,
    previous: Option<Arc<Built>>,
    before: Option<Status>,
}

impl Drop for Claim {
    fn drop(&mut self) {
        if let Some(before) = self.before.take() {
            self.slot.lock().status = before;
        }
    }
}

impl Claim {
    fn progress(&self, status: &Status) {
        let mut slot = self.slot.lock();
        slot.status.done = status.done;
        slot.status.total = status.total;
        slot.status.map_parts_filtered = status.map_parts_filtered;
    }

    fn publish(&mut self, project: &Project, view: u32, built: Built) -> Result<Arc<ViewCollisionSet>> {
        if !slot(project, view).is_some_and(|s| Arc::ptr_eq(s, &self.slot)) || !built.stamp.matches(project, view) {
            return Err(AppError::conflict("The loaded maps or collision settings changed during the build"));
        }
        let set = built.set.clone();
        let mut target = self.slot.lock();
        target.status = built.status.clone();
        target.last = Some(Arc::new(built));
        self.before = None;
        Ok(set)
    }

    fn fail(&mut self, error: &AppError) {
        if error.code != ErrorCode::Cancelled {
            let mut slot = self.slot.lock();
            slot.status.building = false;
            slot.status.failed = true;
            slot.status.errors.push(error.message.clone());
            self.before = None;
        }
    }
}

/// Build for first person or another tool. With `force`, also reread unchanged on-disk sources.
/// A concurrent build gives a conflict. Callers needing an already published world can use `current`.
pub fn build_view(cx: &TaskContext, view: u32, force: bool) -> Result<Arc<ViewCollisionSet>> {
    if !force {
        if let Some(hit) = cx.read(|p| Ok(current(p, view)))? {
            return Ok(hit);
        }
    }
    let (mut claim, snapshot) = cx.edit(|project| {
        let stamp = Stamp::of(project, view)?;
        let slot = project.parts.get_or_default::<Worlds>().0.entry(view).or_default().clone();
        let (before, previous) = {
            let mut state = slot.lock();
            if state.status.building {
                return Err(AppError::conflict("Collision is already being built for this view"));
            }
            let start = Status { building: true, maps: stamp.maps.len(), ..Default::default() };
            let before = std::mem::replace(&mut state.status, start);
            let previous = state.last.clone().filter(|last| !force && last.stamp.same_reader(&stamp));
            (before, previous)
        };
        let claim = Claim { slot, previous, before: Some(before) };
        Ok((claim, Snapshot::capture(project, stamp)?))
    })?;
    let result = assemble::run(cx, snapshot, &claim).and_then(|built| cx.read(|p| claim.publish(p, view, built)));
    if let Err(e) = &result {
        claim.fail(e)
    }
    result
}
mod capsule;
mod controller;
pub mod reader;
mod set;
mod tree;
mod world;

pub use capsule::{Capsule, Contact, Contacts};
pub use controller::{find_standing_spot, Controller, Ground, Input, MoveSettings, StandingSpot, STEP_TIME};
pub use reader::NO_MATERIAL;
pub use set::{CollisionMesh, CollisionSet, Hit, MeshKind};
pub use tree::{TreeHit, TriangleTree};
pub use world::{build, is_out_of_date, BuildStatus, CollisionWorld};
