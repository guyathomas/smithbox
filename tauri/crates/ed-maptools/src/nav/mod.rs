//! View-scoped Navigation tool. Full navigation documents, pick trees, previews and drawings
//! live in Rust. The page sends choices and edits against an explicit view revision.

mod brush;
mod check;
mod data;
mod display;
mod extra;
mod faces;
mod gates;
mod generate;
mod input;
mod legacy_parts;
mod links;
mod models;
mod ngp;
mod nvm;
mod page;
mod stitch;
mod topology;

use crate::capture;
use data::{stale, Edited, Source};
use display::{Display, Face, Hit, Legend, Mode, PaintOp, Picking};
use ed_map::{
    scene,
    session::{select, FileKind, MapBank, MapSession, MapSource, Publish},
};
use sb_contract::{
    event::{ViewChange, ViewChanged},
    list::SelectMode,
    AppError, Description, DocId, Event, Part, Project, Registry, Result, TaskContext,
};
use sb_io::Vector3;
use sb_settings::{Localization, Settings};
use sb_viewport::BoundingBox;
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, sync::Arc};
use ts_rs::TS;

const OWNER: &str = "navigation";
const FOCUS: &str = "navigation-focus";

fn operation<T>(cx: &TaskContext, result: sb_navmesh::nav_model::EditResult<T>) -> Result<T> {
    use sb_navmesh::nav_model::EditError;
    result.map_err(|error| match error {
        EditError::Failed(error) => AppError::from(error),
        EditError::Refused(key) => AppError::invalid(cx.shared().get::<Localization>().get(key)),
    })
}

pub fn register(r: &mut Registry) {
    r.service::<dyn MapBank>(Arc::new(Unload));
    r.query("map/navigation/maps", page::maps);
    r.query("map/navigation/page", page::page);
    r.query("map/navigation/sources", generate::list);
    r.query(
        "map/navigation/hover",
        |project, args: View| Ok(session(project, args.view).and_then(|s| *s.hover.read())),
    );
    r.task("map/navigation/load", |cx, args: Load| load(&cx, args.view, DocId(args.map), None));
    r.task("map/navigation/show", show);
    r.task("map/navigation/action", action);
    r.edit("map/navigation/leave", |project, args: View| {
        // The viewport's Navmeshes filter owns the visible layer even with the panel closed.
        // Invalidate the last task and release clicks without losing the overlay or pending edits.
        if session(project, args.view).is_some() {
            project.parts.get_or_default::<Sessions>().requests.remove(&args.view);
            capture::release(project, args.view, OWNER);
            stop(project, args.view);
        } else {
            close(project, args.view);
        }
        Ok(())
    });
    r.edit("map/navigation/hide", |project, args: View| {
        close(project, args.view);
        Ok(())
    });
}

#[derive(Deserialize, TS)]
pub struct View {
    pub view: u32,
}

#[derive(Deserialize, TS)]
struct Load {
    view: u32,
    map: u32,
}

#[derive(Deserialize, TS)]
struct Show {
    view: u32,
    shown: bool,
}

#[derive(Serialize, Deserialize, TS)]
struct Request {
    view: u32,
    version: u32,
    action: Action,
}

#[derive(Serialize, Deserialize, TS)]
#[serde(tag = "kind")]
enum Action {
    Display { display: Display },
    Pick { hit: Option<Hit> },
    ClearFace,
    ClearModel,
    ClearNode,
    Select { entry: usize, frame: bool },
    Choose { entry: usize },
    Inspect { face: Face, frame: bool },
    Stroke { faces: Vec<Face>, last: Option<Hit> },
    Paint { faces: Vec<Face>, op: PaintOp, value: u32 },
    Edge { index: usize, blocked: Option<bool>, value: Option<u32> },
    Model { edit: models::ModelAction },
    Nvm { edit: nvm::NvmAction },
    Ngp { edit: ngp::NgpAction },
    LegacyModel { edit: legacy_parts::LegacyModel },
    Generate { edit: generate::GenerationEdit },
    Gate { edit: gates::GateAction },
    Brush { stroke: brush::BrushStroke },
    CommitBrush,
    DiscardBrush,
    Topology { edit: topology::Topology },
    CancelLink,
    RemoveLink { index: usize },
    FindStitch { search: stitch::Search },
    ApplyStitch { apply: stitch::Apply },
    Check,
    GoTo { issue: usize },
    Redraw,
}

#[derive(Default)]
struct Sessions {
    views: HashMap<u32, Session>,
    requests: HashMap<u32, u32>,
    staged: HashMap<(u32, DocId), Arc<brush::Work>>,
}
impl Part for Sessions {}

#[derive(Clone)]
struct Session {
    version: u32,
    source: Arc<Source>,
    display: Display,
    generation: generate::Generation,
    selected: Option<usize>,
    pick: Option<Hit>,
    link_start: Option<Hit>,
    gates: Option<gates::GateSelection>,
    nvm: nvm::State,
    ngp_gate: Option<usize>,
    work: Option<Arc<brush::Work>>,
    triangle: Option<topology::Triangle>,
    hover: Arc<parking_lot::RwLock<Option<brush::Hover>>>,
    picking: Arc<Picking>,
    legend: Arc<Vec<Legend>>,
    unplaced_links: usize,
    cut_stamp: Option<extra::Stamp>,
    envelope: Option<Arc<Vec<[Vector3; 2]>>>,
    report: Option<Arc<check::Report>>,
    stitch: Option<Arc<stitch::Preview>>,
    message: Option<String>,
    error: Option<String>,
}

impl Session {
    fn new(source: Source) -> Self {
        Self {
            version: 0,
            display: Display::new(source.body.game()),
            generation: generate::Generation::new(source.body.game()),
            source: Arc::new(source),
            selected: None,
            pick: None,
            link_start: None,
            gates: None,
            nvm: nvm::State::default(),
            ngp_gate: None,
            work: None,
            triangle: None,
            hover: Default::default(),
            picking: Default::default(),
            legend: Default::default(),
            unplaced_links: 0,
            cut_stamp: None,
            envelope: None,
            report: None,
            stitch: None,
            message: None,
            error: None,
        }
    }

    fn reload(&mut self, source: Source) -> Result<()> {
        self.gates = self.gates.and_then(|mut selection| {
            selection.entry = source.matching(&self.source, selection.entry)?;
            let entry = source.modern().ok()?.navmeshes().get(selection.entry)?;
            selection.gate = selection.gate.filter(|&g| g < entry.gate_nodes.len());
            Some(selection)
        });
        self.selected = self.selected.and_then(|i| source.matching(&self.source, i));
        self.display.only = self.display.only.and_then(|i| source.matching(&self.source, i));
        self.pick = self.pick.and_then(|mut hit| {
            hit.face.entry = source.matching(&self.source, hit.face.entry)?;
            (hit.face.face < source.face_count(hit.face.entry)).then_some(hit)
        });
        if let Some(report) = &mut self.report {
            Arc::make_mut(report).stale = true;
        }
        self.source = Arc::new(source);
        self.triangle = None;
        if self.work.is_some() {
            self.work = Some(Arc::new(brush::Work::prepare(&self.source, self.work.as_deref())?));
        }
        self.link_start = None;
        self.stitch = None;
        self.cut_stamp = None;
        self.picking = Default::default();
        self.error = None;
        Ok(())
    }

    fn matches(&self, project: &Project) -> bool {
        self.source.body.matches(project)
            && self.cut_stamp.as_ref().is_none_or(|s| s.matches(project))
            && self.stitch.as_ref().is_none_or(|preview| preview.matches(project))
    }

    fn set_display(&mut self, mut display: Display) -> Result<()> {
        display.check(&self.source)?;
        if !display.shown {
            display.mode = Mode::Off;
        }
        if display.mode != Mode::Links || self.display.o_set != display.o_set || self.display.only != display.only {
            self.link_start = None;
        }
        if self.pick.is_some_and(|hit| !display.includes(&self.source, hit.face.entry)) {
            self.pick = None;
        }
        if self.display.o_set != display.o_set || self.display.only != display.only {
            self.picking = Default::default();
            self.triangle = None;
        }
        if display.mode != Mode::FaceAdd {
            self.triangle = None;
        }
        if display.mode.is_edit() && self.display.mode != display.mode {
            self.pick = None;
        }
        self.gates = self.gates.filter(|g| g.validate(&self.source, &display).is_ok());
        self.display = display;
        Ok(())
    }

    fn picked(&self) -> Result<Hit> {
        self.pick.ok_or_else(|| AppError::invalid("Pick a navigation face"))
    }

    fn pick(&mut self, hit: Option<Hit>) -> Result<()> {
        if let Some(hit) = hit {
            display::point(hit.point)?;
            if !self.display.includes(&self.source, hit.face.entry)
                || hit.face.face >= self.source.face_count(hit.face.entry)
            {
                return Err(AppError::invalid("The picked face is outside the current selection"));
            }
            self.selected = Some(hit.face.entry);
        }
        self.pick = hit;
        Ok(())
    }

    fn choose(&mut self, entry: usize, face: Option<usize>) -> Result<()> {
        if entry >= self.source.entries.len() {
            return Err(AppError::invalid("Unknown navigation mesh"));
        }
        let filter = (self.display.o_set, self.display.only);
        self.display.shown = true;
        self.display.o_set = self.source.in_set(entry, sb_navmesh::nav_model::NavmeshSet::O)
            && self.source.body.game() == data::Game::Havok;
        if self.display.only.is_some() {
            self.display.only = Some(entry);
        }
        if filter != (self.display.o_set, self.display.only) {
            self.picking = Default::default();
        }
        self.selected = Some(entry);
        self.gates = self.gates.filter(|g| g.validate(&self.source, &self.display).is_ok());
        self.link_start = None;
        self.pick = match face {
            Some(face) => {
                let corners = self.source.corners(entry, face)?;
                let centre = corners.iter().fold(Vector3::ZERO, |a, b| a + *b) / corners.len().max(1) as f32;
                Some(Hit { face: Face { entry, face }, point: display::xyz(centre) })
            }
            None => None,
        };
        Ok(())
    }
}

fn session(project: &Project, view: u32) -> Option<&Session> {
    project.parts.get::<Sessions>().ok()?.views.get(&view)
}

fn notify(project: &Project, view: u32) {
    project.emit(Event::ViewChanged(ViewChanged {
        project: project.id,
        editor: "map".into(),
        view,
        change: ViewChange::Filter,
    }));
}

fn hook(view: u32) -> String {
    format!("navigation/{view}")
}

fn stop(project: &mut Project, view: u32) {
    scene::remove_tools(project, view, &hook(view));
    let _ = display::set(project, view, brush::CURSOR, Default::default());
    let version = project.new_id();
    if let Some(session) = project.parts.get_or_default::<Sessions>().views.get_mut(&view) {
        session.version = version;
        session.display.mode = Mode::Off;
        session.link_start = None;
        session.triangle = None;
        session.hover = Default::default();
        notify(project, view);
    }
}

fn close(project: &mut Project, view: u32) {
    let sessions = project.parts.get_or_default::<Sessions>();
    sessions.views.remove(&view);
    sessions.requests.remove(&view);
    capture::release(project, view, OWNER);
    scene::remove_tools(project, view, &hook(view));
    let _ = display::set(project, view, OWNER, Default::default());
    let _ = display::set(project, view, FOCUS, Default::default());
    let _ = display::set(project, view, gates::LAYER, Default::default());
    let _ = display::set(project, view, brush::CURSOR, Default::default());
    notify(project, view);
}

struct Unload;
impl MapBank for Unload {
    fn kind(&self) -> FileKind {
        FileKind::MSB
    }
    fn read(&self, _: &TaskContext, _: &MapSource) -> Result<Option<Publish>> {
        Ok(None)
    }
    fn unload(&self, project: &mut Project, map: DocId) {
        let Ok(sessions) = project.parts.get_mut::<Sessions>() else { return };
        sessions.staged.retain(|(_, id), _| *id != map);
        let views: Vec<_> =
            sessions.views.iter().filter_map(|(view, s)| (s.source.id == map).then_some(*view)).collect();
        for view in views {
            close(project, view);
        }
    }
}

fn show(cx: TaskContext, args: Show) -> Result<()> {
    // Use the same display state as the tool, including the selected set, opacity and layers.
    let active =
        cx.read(|p| Ok(session(p, args.view).filter(|s| s.matches(p)).map(|s| (s.version, s.display.clone()))))?;
    if let Some((version, mut display)) = active {
        display.shown = args.shown;
        return run(&cx, Request { view: args.view, version, action: Action::Display { display } });
    }
    if !args.shown {
        return cx.edit(|p| {
            close(p, args.view);
            Ok(())
        });
    }
    let map = cx.read(|p| {
        if let Some(s) = session(p, args.view) {
            return Ok(s.source.id);
        }
        let (_, maps) = data::maps(p, args.view)?;
        maps.iter()
            .filter(|m| m.available)
            .min_by_key(|m| (!m.active, m.view != args.view))
            .map(|m| DocId(m.id))
            .ok_or_else(|| AppError::not_found("No loaded map with navigation"))
    })?;
    load(&cx, args.view, map, Some(true))
}

/// The caller's request ID changes on each new load and disappears when the panel closes.
fn load(cx: &TaskContext, view: u32, map: DocId, shown: Option<bool>) -> Result<()> {
    let (ticket, previous, staged, generation) = cx.edit(|p| {
        let (_, maps) = data::maps(p, view)?;
        if !maps.iter().any(|m| m.id == map.0 && m.available) {
            return Err(AppError::not_found("The map has no navigation data"));
        }
        let ticket = p.new_id();
        let previous = session(p, view).filter(|s| s.source.id == map).cloned();
        let generation = session(p, view).map(|s| s.generation.clone());
        let sessions = p.parts.get_or_default::<Sessions>();
        sessions.requests.insert(view, ticket);
        Ok((ticket, previous, sessions.staged.get(&(view, map)).cloned(), generation))
    })?;
    let result = (|| {
        let source = Source::read(cx, map)?;
        let mut next = if let Some(mut prior) = previous {
            prior.reload(source)?;
            prior
        } else {
            let mut fresh = Session::new(source);
            if let Some(generation) = generation {
                fresh.generation = generation;
            }
            if let Some(staged) = staged {
                fresh.work = Some(Arc::new(brush::Work::prepare(&fresh.source, Some(&staged))?));
            }
            fresh
        };
        if let Some(show) = shown {
            next.display.shown = show;
        }
        publish(cx, view, Guard::Load(ticket), next, true, None)
    })();
    if result.is_err() {
        let _ = cx.uncancellable().edit(|p| {
            let requests = &mut p.parts.get_or_default::<Sessions>().requests;
            if requests.get(&view) == Some(&ticket) {
                requests.remove(&view);
                notify(p, view);
            }
            Ok(())
        });
    }
    result
}

#[derive(Clone, Copy)]
enum Guard {
    Load(u32),
    Action(u32),
}

impl Guard {
    fn check(self, project: &Project, view: u32) -> Result<()> {
        let sessions = project.parts.get::<Sessions>()?;
        let valid = match self {
            Self::Load(ticket) => sessions.requests.get(&view) == Some(&ticket),
            Self::Action(v) => {
                !sessions.requests.contains_key(&view) && session(project, view).is_some_and(|s| s.version == v)
            }
        };
        if !valid {
            return Err(stale());
        }
        Ok(())
    }
}

fn publish(
    cx: &TaskContext,
    view: u32,
    guard: Guard,
    mut next: Session,
    redraw: bool,
    frame: Option<BoundingBox>,
) -> Result<()> {
    cx.check()?;
    let settings = cx.shared().get::<Settings>();
    if next.stitch.as_ref().is_some_and(|p| !p.is_selected(&next)) {
        next.stitch = None;
    }
    next.hover = Default::default();
    if next.display.mode.is_edit() && next.work.is_none() {
        next.work = Some(Arc::new(brush::Work::prepare(&next.source, None)?));
    } else if !next.display.mode.is_edit() && next.work.as_ref().is_some_and(|w| !w.has_edits()) {
        next.work = None;
    }
    nvm::prune(&mut next);
    let drawing = if redraw {
        let mut drawing = display::build(&next, &settings)?;
        extra::draw(cx, &mut next, &mut drawing.overlay)?;
        generate::draw(cx, view, &mut next, &mut drawing.overlay)?;
        next.legend = Arc::new(drawing.legend);
        next.unplaced_links = drawing.unplaced_links;
        if !next.display.shown {
            next.picking = Default::default();
        } else if next.picking.is_empty() {
            next.picking = Arc::new(Picking::build(&next.source, &next.display, next.work.as_deref())?);
        }
        Some(drawing.overlay)
    } else {
        None
    };
    let focus = display::highlight(&next.source, next.pick.filter(|_| next.display.shown), &settings)?;
    let gate_overlay = gates::draw(&next, &settings, None)?;
    cx.check()?;
    cx.edit(|project| {
        guard.check(project, view)?;
        if !next.matches(project) {
            return Err(stale());
        }
        next.version = project.new_id();
        if let Some(drawing) = drawing {
            display::set(project, view, OWNER, drawing)?;
        }
        display::set(project, view, FOCUS, focus)?;
        display::set(project, view, gates::LAYER, gate_overlay)?;
        display::set(project, view, brush::CURSOR, Default::default())?;
        if let (Some(bounds), Ok(stage)) = (frame, scene::stage(project, view)) {
            sb_render::editor::frame(&stage.viewport, bounds);
        }
        if next.display.shown && next.display.mode != Mode::Off {
            capture::take(project, view, OWNER, stop);
            scene::set_tools(project, view, &hook(view), Arc::new(input::Hook::new(cx.host(), view, &next)));
        } else {
            capture::release(project, view, OWNER);
            scene::remove_tools(project, view, &hook(view));
        }
        let sessions = project.parts.get_or_default::<Sessions>();
        sessions.requests.remove(&view);
        let key = (view, next.source.id);
        if let Some(work) = next.work.as_ref().filter(|w| w.has_edits()) {
            sessions.staged.insert(key, work.clone());
        } else {
            sessions.staged.remove(&key);
        }
        sessions.views.insert(view, next);
        notify(project, view);
        Ok(())
    })
}

fn action(cx: TaskContext, args: Request) -> Result<()> {
    let view = args.view;
    let version = args.version;
    let result = run(&cx, args);
    if let Err(error) = &result {
        let _ = cx.uncancellable().edit(|p| {
            if let Some(s) = p.parts.get_or_default::<Sessions>().views.get_mut(&view).filter(|s| s.version == version)
            {
                s.error = Some(error.message.clone());
                // A failed or cancelled stroke must leave a usable input hook and
                // restore the last accepted preview, including a dragged gate.
                if s.display.mode.is_edit() || s.display.mode == Mode::Gates {
                    s.hover = Default::default();
                    let hook_state = Arc::new(input::Hook::new(cx.host(), view, s));
                    let drawing = gates::draw(s, &cx.shared().get::<Settings>(), None)?;
                    display::set(p, view, gates::LAYER, drawing)?;
                    display::set(p, view, brush::CURSOR, Default::default())?;
                    scene::set_tools(p, view, &hook(view), hook_state);
                }
                notify(p, view);
            }
            Ok(())
        });
    }
    result
}

fn run(cx: &TaskContext, Request { view, version, action }: Request) -> Result<()> {
    let guard = Guard::Action(version);
    let mut next = cx.read(|project| {
        guard.check(project, view)?;
        session(project, view).filter(|s| s.source.body.matches(project)).cloned().ok_or_else(stale)
    })?;
    next.error = None;
    next.message = None;
    let mut redraw = false;
    let mut frame = None;
    let mut hand_off = None;
    let mut edited: Option<Edited> = None;
    let mut generation = None;
    let mut part_step = None;
    let mut targets = None;
    let mut history = "MAP_History_Navigation_Faces";
    match action {
        Action::Display { display } => {
            next.set_display(display)?;
            redraw = true;
        }
        Action::ClearFace => {
            next.pick = None;
            next.link_start = None;
            redraw = next.nvm.selection.entity.is_some();
            if next.source.body.game() != data::Game::Havok && next.display.only.is_some() {
                let mut display = next.display.clone();
                display.only = None;
                next.set_display(display)?;
                redraw = true;
            }
        }
        Action::ClearModel => {
            next.selected = None;
            if next.display.only.is_some() {
                let mut display = next.display.clone();
                display.only = None;
                next.set_display(display)?;
                redraw = true;
            }
        }
        Action::ClearNode => {
            next.source.nvm()?;
            next.nvm.selection.node = None;
            next.nvm.selection.edge = None;
            redraw = true;
        }
        Action::Pick { hit } if next.display.mode == Mode::Links => {
            if let Some(hit) = hit {
                next.pick(Some(hit))?;
                if let Some(start) = next.link_start.take() {
                    edited = Some(links::add(cx, &next.source, start, hit, next.display.link)?);
                    next.pick(Some(start))?;
                    history = "MAP_History_Navigation_Links";
                } else {
                    next.link_start = Some(hit);
                }
            }
        }
        Action::Pick { hit } if next.display.mode == Mode::Entity => {
            if let Some(hit) = hit {
                edited = nvm::membership(cx, &mut next, hit)?;
            }
        }
        Action::Pick { hit } => {
            redraw = next.nvm.selection.entity.is_some();
            next.pick(hit)?;
        }
        Action::Ngp { edit } => {
            edited = ngp::apply(cx, view, &mut next, edit, &mut frame, &mut targets)?;
            redraw = true;
        }
        Action::Nvm { edit } => {
            edited = nvm::apply(cx, &mut next, edit, &mut frame)?;
            redraw = true;
        }
        Action::CancelLink => {
            next.link_start = None;
            next.pick = None;
        }
        Action::RemoveLink { index } => {
            edited = Some(links::remove(cx, &next.source, next.picked()?, index)?);
            history = "MAP_History_Navigation_Links";
        }
        Action::FindStitch { search } => next.stitch = Some(stitch::find(cx, &next, search)?),
        Action::Choose { entry } => {
            let pick = next.pick;
            next.choose(entry, None)?;
            next.pick = pick.filter(|hit| next.display.includes(&next.source, hit.face.entry));
            redraw = true;
        }
        Action::ApplyStitch { apply } => {
            let (edit, message) = stitch::apply(cx, &next, &apply)?;
            edited = edit;
            next.message = Some(message);
            history = "MAP_History_Navigation_Stitch";
        }
        Action::Select { entry, frame: look } => {
            next.choose(entry, None)?;
            if look {
                frame = bounds(&next.source, entry, None)?;
            }
            if let Some(id) = next.source.entries[entry].object {
                cx.edit(|project| {
                    guard.check(project, view)?;
                    let owner = project.parts.get::<MapSession>()?.map(next.source.id)?.view();
                    select(project, owner, &[id], SelectMode::Replace)
                })?;
            }
            redraw = true;
        }
        Action::Inspect { face, frame: look } => {
            next.choose(face.entry, Some(face.face))?;
            if look {
                frame = bounds(&next.source, face.entry, Some(face.face))?;
            }
            redraw = true;
        }
        Action::Stroke { faces: stroke, last } => {
            if next.display.mode != Mode::Paint
                || !next.display.shown
                || stroke.iter().any(|face| !next.display.includes(&next.source, face.entry))
            {
                return Err(stale());
            }
            next.pick(last)?;
            edited = faces::paint(&next.source, &stroke, next.display.paint_op, next.display.paint_value)?;
        }
        Action::Paint { faces: stroke, op, value } => edited = faces::paint(&next.source, &stroke, op, value)?,
        Action::Edge { index, blocked, value } => {
            edited = faces::edit_edge(&next.source, next.picked()?, index, blocked, value)?
        }
        Action::Model { edit } => {
            let change = models::apply(cx, &next.source, edit)?;
            edited = Some(change.data);
            history = "MAP_History_Navigation_Mesh";
            next.message = Some(change.message);
            hand_off = Some(change.n);
        }
        Action::Generate { edit } => {
            if let Some(change) = generate::apply(cx, view, &mut next, edit)? {
                edited = Some(change.data);
                part_step = change.step;
                next.ngp_gate = None;
                history = "MAP_History_Navigation_Mesh";
                hand_off = change.entry;
                generation = Some(change.stamp);
            } else {
                redraw = true;
            }
        }
        Action::Gate { edit } => {
            edited = gates::apply(cx, &mut next, edit)?;
            history = "MAP_History_Navigation_Gates";
        }
        Action::LegacyModel { edit } => {
            legacy_parts::ready(cx, &next)?;
            let change = match next.source.body.game() {
                data::Game::Nvm => nvm::models::edit(cx, &next, edit)?,
                data::Game::Ngp => ngp::models::edit(cx, &next, edit)?,
                _ => return Err(stale()),
            };
            next.nvm = Default::default();
            next.ngp_gate = None;
            next.pick = None;
            next.selected = None;
            next.message = Some(change.message);
            edited = Some(change.data);
            part_step = change.step;
            hand_off = change.entry;
        }
        Action::Brush { stroke } => {
            let work = Arc::make_mut(next.work.as_mut().ok_or_else(stale)?);
            work.stroke(cx, &next.source, &next.display, &stroke)?;
            next.picking = Default::default();
            redraw = true;
        }
        Action::CommitBrush => {
            let work = next.work.as_ref().ok_or_else(stale)?;
            let (data, message) = brush::commit(cx, &next.source, work)?;
            edited = Some(data);
            next.message = Some(message);
            next.work = None;
            history = "MAP_History_Navigation_Vertices";
        }
        Action::DiscardBrush => {
            next.work = None;
            next.picking = Default::default();
            next.message = Some(cx.shared().get::<Localization>().get("MAP_Navigation_Edit_Discarded").to_owned());
            redraw = true;
        }
        Action::Topology { edit } => {
            use topology::{Edit, Topology, Triangle};
            let check = |entry: usize, mode| {
                if next.display.mode != mode || !next.display.includes(&next.source, entry) {
                    return Err(stale());
                }
                if let Some(work) = next.work.as_ref() {
                    if work.changed(entry).is_some() {
                        let name = work.name(entry)?;
                        return Err(AppError::invalid(
                            cx.shared().get::<Localization>().format("MAP_Navigation_Face_Error_Pending", &[&name]),
                        ));
                    }
                }
                Ok(())
            };
            let change = match edit {
                Topology::Place { entry, corner } => {
                    check(entry, Mode::FaceAdd)?;
                    Triangle::push(&mut next.triangle, &next.source, entry, corner)?.map(|c| (entry, Edit::Add(c)))
                }
                Topology::Back => {
                    if let Some(t) = &mut next.triangle {
                        t.corners.pop();
                        if t.corners.is_empty() {
                            next.triangle = None;
                        }
                    }
                    None
                }
                Topology::Clear => {
                    next.triangle = None;
                    None
                }
                Topology::Remove { face } => {
                    check(face.entry, Mode::FaceRemove)?;
                    if face.face >= next.source.face_count(face.entry) {
                        return Err(stale());
                    }
                    Some((face.entry, Edit::Remove(face.face)))
                }
            };
            if let Some((entry, action)) = change {
                let (data, message) = topology::apply(cx, &next.source, entry, action)?;
                next.message = Some(message);
                next.pick = None;
                edited = Some(data);
                history = "MAP_History_Navigation_Mesh";
            }
        }
        Action::Check => next.report = Some(Arc::new(check::run(cx, &next.source)?)),
        Action::GoTo { issue } => {
            let issue =
                next.report.as_ref().filter(|r| !r.stale).and_then(|r| r.issues.get(issue)).ok_or_else(stale)?;
            let entry = issue.entry.ok_or_else(|| AppError::invalid("The issue has no navigation mesh"))?;
            let face = issue.face.filter(|&f| f < next.source.face_count(entry));
            let gate = issue.gate;
            next.choose(entry, face)?;
            let gate = gate
                .map(|index| gates::GateSelection { entry, gate: Some(index) })
                .filter(|selection| selection.validate(&next.source, &next.display).is_ok());
            if let Some(selection) = gate {
                next.gates = Some(selection);
            }
            if let Ok(map) = next.source.modern() {
                let mesh = &map.navmeshes()[entry];
                let id = mesh.name_id as u32;
                let text = cx.shared().get::<Localization>();
                next.message = Some(if let Some(index) = gate.and_then(|s| s.gate) {
                    // A large mesh can span the whole tile. Centre the camera on the failing gate.
                    let p = mesh.gate_nodes[index].position.transform(&next.source.world);
                    display::point(display::xyz(p))?;
                    frame = Some(BoundingBox::new(p - Vector3::ONE, p + Vector3::ONE));
                    text.format("MAP_Navigation_Issue_Go_To_Gate", &[&index, &id])
                } else if let Some(face) = face {
                    text.format("MAP_Navigation_Issue_Go_To_Face", &[&face, &map.file_name_of(mesh)])
                } else {
                    text.format("MAP_Navigation_Issue_Go_To_Navmesh", &[&id, &mesh.model_id])
                });
            }
            if frame.is_none() {
                frame = bounds(&next.source, entry, face)?;
            }
            redraw = true;
        }
        Action::Redraw => redraw = true,
    }
    if let Some(change) = edited {
        if next.source.body.game() != data::Game::Havok {
            history = "MAP_History_Navigation_Mesh";
        }
        let description = Description::new(cx.shared().get::<Localization>().get(history));
        cx.check()?;
        cx.edit(|project| {
            guard.check(project, view)?;
            if !next.matches(project) {
                return Err(stale());
            }
            if let Some(stamp) = generation {
                stamp.check(project, view)?;
            }
            if let Some(stamp) = targets {
                stamp.check(project, view)?;
            }
            if let Some(step) = part_step {
                use sb_edit::Edit;
                project
                    .group(ed_map::session::history(view), description.clone(), |project| {
                        next.source.body.replace(project, change, description)?;
                        step.run(project)?;
                        Ok(())
                    })
                    .map(|_| ())
            } else {
                next.source.body.replace(project, change, description)
            }
        })?;
        let post = cx.uncancellable();
        next.reload(Source::read(&post, next.source.id)?)?;
        if let Some(entry) = hand_off {
            next.choose(entry, None)?;
        }
        publish(&post, view, guard, next, true, frame)
    } else {
        publish(cx, view, guard, next, redraw, frame)
    }
}

fn bounds(source: &Source, entry: usize, face: Option<usize>) -> Result<Option<BoundingBox>> {
    if let Some(face) = face {
        return Ok(BoundingBox::from_points(source.corners(entry, face)?));
    }
    let mut volume: Option<BoundingBox> = None;
    for index in 0..source.face_count(entry) {
        if let Some(bounds) = BoundingBox::from_points(source.corners(entry, index)?) {
            volume = Some(volume.map_or(bounds, |stored| stored.combine(bounds)));
        }
    }
    Ok(volume)
}
