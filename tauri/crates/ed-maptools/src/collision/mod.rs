//! Collision Editor, one session per Map view. A pending brush is a copy-on-write
//! mesh. Rebuilds publish as ordinary map edits once every file is ready.
mod brush;
mod cleanup;
pub(crate) mod create;
mod data;
mod display;
mod input;
mod merge;
mod page;
mod subtract;
mod write;

use crate::capture;
use brush::{Cast, Mode, Pick, Stroke};
use data::{stale, Stamp, Work};
use display::{Display, Preview, Tab};
use ed_map::{
    havok_banks::Layer,
    scene,
    session::{select, FileKind, MapBank, MapSession, MapSource, Publish},
};
use parking_lot::{Mutex, RwLock};
use sb_collision::brush::material_color;
use sb_contract::{
    event::{SettingsChanged, ViewChange, ViewChanged},
    list::SelectMode,
    AppError, DocId, Event, Part, Project, Registry, Result, TaskContext,
};
use sb_io::Vector3;
use sb_settings::Settings;
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, sync::Arc};
use ts_rs::TS;

const OWNER: &str = "collision";

fn xyz(p: Vector3) -> [f32; 3] {
    [p.x, p.y, p.z]
}
fn finite(v: Vector3) -> bool {
    v.x.is_finite() && v.y.is_finite() && v.z.is_finite()
}
fn point(p: [f32; 3]) -> Result<Vector3> {
    let v = Vector3::new(p[0], p[1], p[2]);
    if !finite(v) {
        return Err(AppError::invalid("Invalid collision point"));
    }
    Ok(v)
}

pub fn register(r: &mut Registry) {
    create::register(r);
    r.service::<dyn MapBank>(Arc::new(Unload));
    r.query("map/collision/page", page::page);
    r.query("map/collision/scan", cleanup::scan);
    r.query("map/collision/merge", merge::summary);
    r.task("map/collision/subtract", subtract::preview);
    r.query("map/collision/hover", |p, v: View| Ok(session(p, v.view).and_then(|s| s.hover.read().clone())));
    r.task("map/collision/action", action);
    r.edit("map/collision/hide", |project, v: View| {
        capture::release(project, v.view, OWNER);
        stop(project, v.view);
        create::close(project, v.view);
        Ok(())
    });
}

#[derive(Deserialize, TS)]
struct View {
    view: u32,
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
    Refresh,
    Pick { ray: Cast },
    Material { material: u32 },
    Stroke { stroke: Stroke },
    ClearSelection,
    Frame { object: u32 },
    Merge { parts: Vec<u32> },
    Cleanup { cleanup: cleanup::Cleanup },
    SetBox { cutter: subtract::Cutter },
    PlaceBox { ray: Option<Cast> },
    Subtract,
    Commit,
    Discard,
}

#[derive(Default)]
struct Sessions {
    views: HashMap<u32, Session>,
    requests: HashMap<u32, u32>,
}
impl Part for Sessions {}

#[derive(Clone)]
struct Session {
    version: u32,
    work: Arc<Work>,
    display: Display,
    cutter: subtract::Cutter,
    selected: Option<Pick>,
    hover: Arc<RwLock<Option<input::Hover>>>,
    preview: Arc<Mutex<Preview>>,
}

impl Session {
    fn empty(stamp: Stamp) -> Self {
        Self {
            version: 0,
            display: Display::default(),
            cutter: Default::default(),
            selected: None,
            work: Arc::new(Work { stamp, pieces: vec![], files: vec![], warnings: vec![] }),
            hover: Default::default(),
            preview: Default::default(),
        }
    }

    fn check_brush(&self) -> Result<()> {
        if !self.work.stamp.layers.contains(&self.display.layer) {
            return Err(AppError::refused("Show the collision layer before editing it"));
        }
        Ok(())
    }

    fn load(&mut self, cx: &TaskContext, stamp: Stamp, discard: bool) -> Result<()> {
        self.display.validate()?;
        if !page::supported_layers(stamp.game).contains(&self.display.layer) {
            return Err(AppError::unsupported("This game has no such collision layer"));
        }
        let active = self.display.mode != Mode::Off
            || self.display.show_material()
            || matches!(self.display.tab, Tab::Merge | Tab::Subtract);
        let before = (!discard).then_some(&*self.work);
        let needed = active || before.is_some_and(|w| w.dirty()) || self.selected.is_some();
        let work = if needed {
            Work::read(cx, stamp, &Layer::ALL, before)?
        } else {
            Work { stamp, files: vec![], pieces: vec![], warnings: vec![] }
        };
        // The face survives tab switches, unless a rebuild replaced its HKX.
        self.selected = self.selected.and_then(|pick| {
            let old = self.work.pieces.get(pick.piece)?;
            let original = &self.work.files.get(old.file)?.source;
            let piece = work
                .pieces
                .iter()
                .position(|p| p.object == old.object && Arc::ptr_eq(&work.files[p.file].source, original))?;
            Some(Pick { piece, ..pick })
        });
        self.work = Arc::new(work);
        Ok(())
    }

    fn draw(&self, project: &Project) -> Result<()> {
        let view = self.work.stamp.view;
        self.preview.lock().draw(project, &self.work, &self.display)?;
        self.box_overlay(project)?;
        display::focus(project, &self.work, self.selected.filter(|_| self.display.tab == Tab::Material))?;
        display::set(project, view, display::CURSOR, Default::default())
    }
}

fn session(project: &Project, view: u32) -> Option<&Session> {
    project.parts.get::<Sessions>().ok()?.views.get(&view)
}
fn hook(view: u32) -> String {
    format!("collision/{view}")
}
fn notify(project: &Project, view: u32) {
    project.emit(Event::ViewChanged(ViewChanged {
        project: project.id,
        editor: "map".into(),
        view,
        change: ViewChange::Filter,
    }));
}

fn stop(project: &mut Project, view: u32) {
    scene::remove_tools(project, view, &hook(view));
    let version = project.new_id();
    let sessions = project.parts.get_or_default::<Sessions>();
    sessions.requests.remove(&view);
    let Some(s) = sessions.views.get_mut(&view) else {
        return;
    };
    s.version = version;
    s.display.mode = Mode::Off;
    s.display.tab = Tab::Edit;
    s.hover = Default::default();
    s.selected = None;
    Arc::make_mut(&mut s.work).keep_staged();
    // Pending geometry stays visible when another tool takes the mouse.
    let session = s.clone();
    if let Err(e) = session.draw(project) {
        tracing::debug!("Stopping collision editing: {e}");
    }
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
        create::unload(project, map);
        let Ok(sessions) = project.parts.get_mut::<Sessions>() else {
            return;
        };
        let views: Vec<_> = sessions
            .views
            .iter()
            .filter_map(|(&v, s)| s.work.stamp.maps.iter().any(|m| m.id == map).then_some(v))
            .collect();
        for view in views {
            capture::release(project, view, OWNER);
            scene::remove_tools(project, view, &hook(view));
            let sessions = project.parts.get_or_default::<Sessions>();
            sessions.requests.remove(&view);
            let Some(mut s) = sessions.views.remove(&view) else {
                continue;
            };
            s.preview.lock().clear(project, view);
            let work = Arc::make_mut(&mut s.work);
            work.files.retain(|f| f.map != map && f.dirty());
            work.pieces.clear();
            if !work.files.is_empty() {
                // Reload placements for the surviving staged edits on reentry.
                s.selected = None;
                s.hover = Default::default();
                s.version = project.new_id();
                s.display.mode = Mode::Off;
                project.parts.get_or_default::<Sessions>().views.insert(view, s);
            }
            notify(project, view);
        }
    }
}

#[derive(Clone, Copy)]
struct Claim {
    view: u32,
    ticket: u32,
    version: u32,
}

impl Claim {
    fn begin(cx: &TaskContext, view: u32, version: u32) -> Result<(Self, Session, Stamp)> {
        cx.edit(|p| {
            let stamp = Stamp::read(p, view)?;
            let current = session(p, view).cloned().unwrap_or_else(|| Session::empty(stamp.clone()));
            if current.version != version {
                return Err(stale());
            }
            let ticket = p.new_id();
            p.parts.get_or_default::<Sessions>().requests.insert(view, ticket);
            Ok((Self { view, ticket, version }, current, stamp))
        })
    }
    fn check(self, project: &Project) -> Result<()> {
        if project.parts.get::<Sessions>()?.requests.get(&self.view) != Some(&self.ticket)
            || session(project, self.view).map_or(0, |s| s.version) != self.version
        {
            return Err(stale());
        }
        Ok(())
    }
}

fn publish(cx: &TaskContext, guard: Claim, mut next: Session, paint: Option<u32>) -> Result<()> {
    let view = guard.view;
    cx.edit(|project| {
        guard.check(project)?;
        next.work.stamp.verify(project)?;
        if next.work.visibility_changed(project) {
            return Err(stale());
        }
        next.version = project.new_id();
        next.hover = Default::default();
        next.draw(project)?;
        if let Some(material) = paint {
            let value =
                i32::try_from(material).map_err(|_| AppError::invalid("Material is outside the settings range"))?;
            project.shared.update(|cfg: &mut Settings| cfg.map_editor.MapEditor_CollisionEditor_Paint_Material = value);
            project.emit(Event::SettingsChanged(SettingsChanged {
                keys: vec!["MapEditor_CollisionEditor_Paint_Material".into()],
            }));
        }
        if next.display.mode != Mode::Off || next.has_box_gizmo() {
            capture::take(project, view, OWNER, stop);
            scene::set_tools(project, view, &hook(view), Arc::new(input::Hook::new(cx.host(), &next)));
        } else {
            capture::release(project, view, OWNER);
            scene::remove_tools(project, view, &hook(view));
        }
        let sessions = project.parts.get_or_default::<Sessions>();
        sessions.requests.remove(&view);
        sessions.views.insert(view, next);
        notify(project, view);
        Ok(())
    })
}

/// A save error still leaves an ordinary undo step. Clear the committed draft
/// before attempting to write. A box or a merge can leave unrelated drafts.
fn after_write(project: &mut Project, view: u32, next: &Session, brush: bool) {
    next.preview.lock().clear(project, view);
    capture::release(project, view, OWNER);
    scene::remove_tools(project, view, &hook(view));
    let version = project.new_id();
    let sessions = project.parts.get_or_default::<Sessions>();
    sessions.requests.remove(&view);
    sessions.views.remove(&view);
    if !brush && next.work.dirty() {
        let mut keep = next.clone();
        keep.display.mode = Mode::Off;
        keep.selected = None;
        keep.version = version;
        keep.hover = Default::default();
        sessions.views.insert(view, keep);
    }
    notify(project, view);
}

fn action(cx: TaskContext, args: Request) -> Result<Vec<String>> {
    let (guard, next, stamp) = Claim::begin(&cx, args.view, args.version)?;
    let result = apply(&cx, args, guard, next, stamp);
    if result.is_err() {
        // The old tool paused when it handed off its stroke. A failed or
        // cancelled replay must neither leave its preview in the scene nor
        // leave a live session permanently unable to accept the next stroke.
        let _ = cx.uncancellable().edit(|project| {
            guard.check(project)?;
            let view = guard.view;
            project.parts.get_or_default::<Sessions>().requests.remove(&view);
            let Some(s) = session(project, view).cloned() else {
                return Ok(());
            };
            if capture::current(project, view) == Some(OWNER) {
                scene::set_tools(project, view, &hook(view), Arc::new(input::Hook::new(cx.host(), &s)));
                s.draw(project)?;
            }
            notify(project, view);
            Ok(())
        });
    }
    result
}

fn apply(cx: &TaskContext, args: Request, guard: Claim, mut next: Session, stamp: Stamp) -> Result<Vec<String>> {
    let view = args.view;
    let mut paint = None;
    match args.action {
        Action::Display { display } => {
            next.display = display;
            next.load(cx, stamp, false)?;
        }
        Action::Refresh => next.load(cx, stamp, false)?,
        Action::Discard => {
            next.load(cx, stamp, true)?;
        }
        _ if next.work.stamp != stamp => return Err(stale()),
        Action::Stroke { stroke } => {
            next.check_brush()?;
            let mode = if stroke.options.mode == brush::Brush::Paint { Mode::Paint } else { Mode::Edit };
            if next.display.mode != mode {
                return Err(stale());
            }
            next.work = Arc::new(brush::replay(cx, &next.work, next.display.layer, stroke)?);
        }
        Action::Pick { ray } => {
            next.check_brush()?;
            let picked = next.work.cast(ray.ray()?, &[next.display.layer]);
            match next.display.mode {
                Mode::Select => next.selected = picked,
                Mode::Pick => {
                    let pick = picked.ok_or_else(stale)?;
                    paint = Some(next.work.mesh(pick.piece, pick.body).materials()[pick.hit.triangle]);
                    next.display.mode = Mode::Paint;
                }
                _ => return Err(stale()),
            }
        }
        Action::Material { material } => {
            Arc::make_mut(&mut next.work).set_material(next.selected.ok_or_else(stale)?, material)?;
        }
        Action::ClearSelection => next.selected = None,
        Action::Frame { object } => {
            cx.edit(|project| {
                guard.check(project)?;
                next.work.stamp.verify(project)?;
                let map = project.parts.get::<MapSession>()?.map_of(object)?;
                if map.view() != view {
                    return Err(stale());
                }
                let id = map.id();
                select(project, view, &[object], SelectMode::Replace)?;
                if scene::stage(project, view).is_ok() {
                    scene::frame(project, view, id, &[object])?;
                }
                Ok(())
            })?;
        }
        Action::Merge { parts } => return merge::apply(cx, guard, &next, parts),
        Action::Cleanup { cleanup } => return cleanup.apply(cx, guard, &next),
        Action::SetBox { cutter } => {
            if next.display.tab != Tab::Subtract {
                return Err(stale());
            }
            cutter.transform()?;
            next.cutter = cutter;
        }
        Action::PlaceBox { ray } => next.place_box(cx, ray)?,
        Action::Subtract => return subtract::apply(cx, guard, &next),
        Action::Commit => {
            let changes = write::edited(cx, &next.work)?;
            return write::save(cx, |project| {
                guard.check(project)?;
                let changed = write::apply(project, &stamp, changes, None, |_| Ok(()))?;
                after_write(project, view, &next, true);
                Ok(changed)
            });
        }
    }
    publish(cx, guard, next, paint)?;
    Ok(vec![])
}
