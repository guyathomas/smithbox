//! Shared point editor for collision meshes and light shells. The two tools
//! keep separate point lists, and only the visible one can own the viewport.
mod geometry;
mod viewport;
use crate::capture;
use ed_map::{scene, session::MapViews};
use geometry::{finite, Mesh, Mode};
use sb_contract::{
    event::{ViewChange, ViewChanged},
    AppError, Event, Part, Project, Registry, Result,
};
use sb_io::Vector3;
use sb_settings::Localization;
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    sync::{atomic::AtomicBool, Arc},
};
use ts_rs::TS;

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum Owner {
    Collision,
    LightShell,
}

impl Owner {
    fn key(self) -> &'static str {
        match self {
            Self::Collision => "collision/points",
            Self::LightShell => "light-shell/points",
        }
    }
    fn stop(self) -> fn(&mut Project, u32) {
        match self {
            Self::Collision => |p, v| stop(p, PointTarget { view: v, owner: Owner::Collision }),
            Self::LightShell => |p, v| stop(p, PointTarget { view: v, owner: Owner::LightShell }),
        }
    }
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, Serialize, Deserialize, TS)]
struct PointTarget {
    view: u32,
    owner: Owner,
}
impl PointTarget {
    fn hook(self) -> String {
        format!("{}/{}", self.owner.key(), self.view)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
struct PointOptions {
    mode: Mode,
    up: bool,
    height: f32,
    closed: bool,
    flip: bool,
    point_size: f32,
    preview: bool,
    gizmo: bool,
    spacing: f32,
}
impl PointOptions {
    fn checked(mut self, owner: Owner) -> Result<Self> {
        if ![self.height, self.point_size, self.spacing].into_iter().all(f32::is_finite)
            || self.height < 0.01
            || self.point_size < 0.01
            || self.spacing < 0.
        {
            return Err(AppError::invalid("Invalid point dimensions"));
        }
        if owner == Owner::LightShell {
            self.mode = Mode::Box;
            self.up = true;
            self.closed = false;
            self.flip = false;
        }
        Ok(self)
    }
}

#[derive(Clone)]
pub struct Snapshot {
    target: PointTarget,
    instance: u32,
    pub version: u32,
    pub points: Vec<Vector3>,
    options: PointOptions,
}

impl Snapshot {
    pub fn geometry(&self) -> Result<Mesh> {
        let o = self.options;
        geometry::build(&self.points, o.mode, o.height, o.up, o.closed, o.flip)
            .map_err(|_| AppError::invalid("The point outline does not make a mesh"))
    }
    pub fn verify(&self, p: &Project) -> Result<()> {
        let current = active(p, self.target)?;
        if current.shape.instance != self.instance || current.shape.version != self.version {
            return Err(stale());
        }
        Ok(())
    }
}

pub fn snapshot(p: &Project, view: u32, owner: Owner) -> Result<Snapshot> {
    Ok(active(p, PointTarget { view, owner })?.shape.clone())
}

#[derive(Clone)]
struct Session {
    shape: Snapshot,
    selected: Option<usize>,
    placing: bool,
    missed: bool,
    swallow: Arc<AtomicBool>,
}
#[derive(Default)]
struct Sessions {
    items: HashMap<PointTarget, Arc<Session>>,
}
impl Part for Sessions {}

fn stale() -> AppError {
    AppError::refused("The point list changed. Check the current shape and try again.")
}
fn instance(p: &Project, view: u32) -> Result<u32> {
    Ok(p.parts.get::<MapViews>()?.get(view)?.instance())
}
fn current(p: &Project, target: PointTarget) -> Option<&Arc<Session>> {
    let id = instance(p, target.view).ok()?;
    p.parts.get::<Sessions>().ok()?.items.get(&target).filter(|s| s.shape.instance == id)
}
fn active(p: &Project, target: PointTarget) -> Result<&Arc<Session>> {
    if capture::current(p, target.view) != Some(target.owner.key()) {
        return Err(stale());
    }
    current(p, target).ok_or_else(stale)
}
fn notify(p: &Project, view: u32) {
    p.emit(Event::ViewChanged(ViewChanged { project: p.id, editor: "map".into(), view, change: ViewChange::Filter }));
}

#[derive(Serialize, TS)]
struct Page {
    version: u32,
    active: bool,
    points: Vec<[f32; 3]>,
    selected: Option<usize>,
    placing: bool,
    missed: bool,
    problem: Option<String>,
}

fn page(p: &Project, target: PointTarget) -> Result<Option<Page>> {
    instance(p, target.view)?;
    let Some(session) = current(p, target) else {
        return Ok(None);
    };
    let shape = &session.shape;
    let o = shape.options;
    let issue = geometry::build(&shape.points, o.mode, o.height, o.up, o.closed, o.flip).err();
    let words = p.shared.get::<Localization>();
    Ok(Some(Page {
        version: shape.version,
        active: capture::current(p, target.view) == Some(target.owner.key()),
        points: shape.points.iter().map(|p| [p.x, p.y, p.z]).collect(),
        selected: session.selected,
        placing: session.placing,
        missed: session.missed,
        problem: issue.map(|p| p.message(&words)),
    }))
}

#[derive(Deserialize, TS)]
struct Request {
    target: PointTarget,
    version: u32,
    action: Action,
}

#[derive(Deserialize, TS)]
#[serde(tag = "kind")]
enum Action {
    Show { options: PointOptions },
    Place { on: bool },
    Add,
    Select { index: Option<usize> },
    Move { index: usize, point: [f32; 3] },
    Remove { index: usize },
    Clear,
}

impl Session {
    fn new(p: &Project, target: PointTarget, options: PointOptions) -> Result<Self> {
        Ok(Self {
            shape: Snapshot { target, instance: instance(p, target.view)?, version: 0, points: vec![], options },
            selected: None,
            placing: false,
            missed: false,
            swallow: Default::default(),
        })
    }
    fn edit(&mut self, p: &Project, action: Action) -> Result<()> {
        let options = self.shape.options;
        let target = self.shape.target;
        let points = &mut self.shape.points;
        self.missed = false;
        match action {
            Action::Show { options } => {
                self.shape.options = options.checked(target.owner)?;
                if options.gizmo {
                    self.placing = false;
                }
            }
            Action::Place { on } => {
                if on && options.gizmo {
                    return Err(stale());
                }
                self.placing = on;
                if on {
                    self.selected = None;
                }
            }
            Action::Add => {
                let i = self.selected.map(|i| i + 1).unwrap_or(points.len());
                let point = if i == 0 {
                    if scene::stage(p, target.view).is_ok() {
                        crate::transfer::placement(p, target.view)?
                    } else {
                        Vector3::ZERO
                    }
                } else {
                    points[i - 1] + Vector3::UNIT_X * options.spacing
                };
                if !finite(point) {
                    return Err(stale());
                }
                points.insert(i, point);
                self.selected = Some(i);
                self.placing = false;
            }
            Action::Select { index } => {
                if index.is_some_and(|i| i >= points.len()) {
                    return Err(stale());
                }
                self.selected = index;
                self.placing = false;
            }
            Action::Move { index, point: [x, y, z] } => {
                let v = Vector3::new(x, y, z);
                if !finite(v) {
                    return Err(AppError::invalid("Invalid point coordinates"));
                }
                *points.get_mut(index).ok_or_else(stale)? = v;
            }
            Action::Remove { index } => {
                if index >= points.len() {
                    return Err(stale());
                }
                points.remove(index);
                self.selected = self.selected.filter(|i| *i != index).map(|i| if i > index { i - 1 } else { i });
            }
            Action::Clear => {
                points.clear();
                self.selected = None;
                self.placing = false;
            }
        }
        Ok(())
    }
}

fn publish(p: &mut Project, mut next: Session) -> Result<()> {
    let target = next.shape.target;
    next.shape.version = p.new_id();
    next.draw(p)?;
    capture::take(p, target.view, target.owner.key(), target.owner.stop());
    let session = Arc::new(next);
    scene::set_tools(p, target.view, &target.hook(), session.clone());
    p.parts.get_or_default::<Sessions>().items.insert(target, session);
    notify(p, target.view);
    Ok(())
}
fn action(p: &mut Project, req: Request) -> Result<Option<Page>> {
    let previous = current(p, req.target);
    let mut next = match (previous, &req.action) {
        (None, Action::Show { options }) if req.version == 0 => Session::new(p, req.target, *options)?,
        (Some(s), _) if s.shape.version == req.version => s.as_ref().clone(),
        _ => return Err(stale()),
    };
    if !matches!(req.action, Action::Show { .. }) {
        active(p, req.target)?;
    }
    next.edit(p, req.action)?;
    publish(p, next)?;
    page(p, req.target)
}

fn stop(p: &mut Project, target: PointTarget) {
    let Some(old) = current(p, target).cloned() else {
        return;
    };
    scene::remove_tools(p, target.view, &target.hook());
    let _ = scene::set_overlay(p, target.view, target.owner.key(), Default::default());
    let mut s = old.as_ref().clone();
    s.placing = false;
    s.selected = None;
    s.missed = false;
    s.swallow = Default::default();
    s.shape.version = p.new_id();
    p.parts.get_or_default::<Sessions>().items.insert(target, Arc::new(s));
    notify(p, target.view);
}

pub fn register(r: &mut Registry) {
    r.query("map/point-shape/page", page);
    r.edit("map/point-shape/action", action);
    r.edit("map/point-shape/hide", |p, target: PointTarget| {
        if capture::current(p, target.view) == Some(target.owner.key()) {
            capture::release(p, target.view, target.owner.key());
            stop(p, target);
        }
        Ok(())
    });
}
