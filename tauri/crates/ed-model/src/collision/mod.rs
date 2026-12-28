//! The Model Editor's collision tool. Each view keeps brushes and shape
//! previews separate from the model until Commit, Create or Material Remap.
pub mod brush;
pub mod create;
pub mod export;
pub mod files;
pub mod page;
pub mod preview;
pub(crate) mod save;
mod template;
pub mod work;

use brush::Mode;
use create::{Geometry, Kind, LayerTarget, MeshOptions, Source};
use files::{stale, Layer};
use page::{Hover, Page};
use parking_lot::RwLock;
use preview::Convex;
use sb_contract::{
    event::{SettingsChanged, ViewChange, ViewChanged},
    AppError, Description, DocId, Event, Part, Project, Registry, Result, TaskContext,
};
use sb_settings::Settings;
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, sync::Arc};
use ts_rs::TS;
use work::{Pick, Work};

use crate::model_core::{self, ModelDoc};

#[derive(Default)]
struct Sessions {
    views: HashMap<u32, Arc<Session>>,
    version: u32,
}
impl Part for Sessions {}

#[derive(Serialize, Deserialize, TS, Debug, Clone, PartialEq)]
pub struct Display {
    pub layer: Layer,
    pub mode: Mode,
    pub materials: bool,
    pub hidden: Vec<u32>,
    pub create: bool,
}

#[derive(Clone)]
pub struct Session {
    pub id: DocId,
    pub version: u32,
    pub display: Display,
    pub work: Work,
    pub selected: Option<Pick>,
    pub hover: Arc<RwLock<Option<Hover>>>,
    source: Option<Arc<Source>>,
    geometry: Option<Arc<Geometry>>,
    pub convex: Arc<Vec<Convex>>,
}
impl Session {
    fn matches(&self, doc: &ModelDoc) -> bool {
        doc.collision_files.as_ref().is_some_and(|f| self.work.matches(f))
            && self.source.as_ref().is_none_or(|s| Arc::ptr_eq(doc.flver(), &s.flver))
    }
    fn reset_preview(&mut self) {
        self.geometry = None;
        self.convex = Arc::default()
    }
    fn build(&self, options: MeshOptions) -> Result<Arc<Geometry>> {
        if let Some(g) = self.geometry.as_ref().filter(|g| g.options == options) {
            return Ok(g.clone());
        }
        Ok(Arc::new(self.source.as_ref().ok_or_else(stale)?.build(options)?))
    }
}

fn raw(p: &Project, view: u32) -> Option<&Arc<Session>> {
    p.parts.get::<Sessions>().ok()?.views.get(&view)
}
pub fn current(p: &Project, view: u32) -> Option<&Arc<Session>> {
    let s = raw(p, view)?;
    s.matches(files::model(p, view, s.id).ok()?).then_some(s)
}
fn notify(p: &Project, view: u32) {
    p.emit(Event::ViewChanged(ViewChanged {
        project: p.id,
        editor: model_core::EDITOR.into(),
        view,
        change: ViewChange::Filter,
    }))
}
pub(crate) fn close(p: &mut Project, view: u32) {
    if let Ok(sessions) = p.parts.get_mut::<Sessions>() {
        sessions.views.remove(&view);
    }
}
fn insert(p: &mut Project, view: u32, mut next: Session) {
    let sessions = p.parts.get_or_default::<Sessions>();
    sessions.version = sessions.version.wrapping_add(1).max(1);
    next.version = sessions.version;
    next.hover = Arc::default();
    sessions.views.insert(view, Arc::new(next));
    notify(p, view)
}

pub fn set_material(p: &Project, material: u32) -> Result<()> {
    let material =
        i32::try_from(material).map_err(|_| AppError::invalid("This material is outside the paint range"))?;
    p.shared.update(|s: &mut Settings| s.map_editor.MapEditor_CollisionEditor_Paint_Material = material);
    p.emit(Event::SettingsChanged(SettingsChanged { keys: vec!["MapEditor_CollisionEditor_Paint_Material".into()] }));
    Ok(())
}
pub fn publish(p: &mut Project, view: u32, mut next: Session, paint: Option<u32>) -> Result<()> {
    if current(p, view).is_none_or(|s| s.version != next.version || s.id != next.id) {
        return Err(stale());
    }
    if let Some(material) = paint {
        set_material(p, material)?;
        next.display.mode = Mode::Paint
    }
    insert(p, view, next);
    Ok(())
}

#[derive(Deserialize, TS)]
struct View {
    view: u32,
}
#[derive(Deserialize, TS)]
struct Open {
    view: u32,
    id: DocId,
    layer: Layer,
}

fn open(cx: TaskContext, args: Open) -> Result<()> {
    let Open { view, id, layer } = args;
    let previous = cx.read(|p| Ok(raw(p, view).cloned()))?;
    let files = files::load(&cx, view, id)?;
    let old = previous.as_ref().filter(|s| s.id == id);
    let work = Work::load(files, old.map(|s| &s.work));
    let display = old.map_or_else(
        || Display {
            layer: if work.layers.len() == 1 { Layer::Low } else { layer },
            mode: Mode::Off,
            materials: false,
            hidden: Vec::new(),
            create: false,
        },
        |s| s.display.clone(),
    );
    let selected = old.and_then(|s| {
        s.selected.filter(|pick| {
            work.layer(pick.layer).ok().zip(s.work.layer(pick.layer).ok()).is_some_and(|(now, before)| {
                now.source.as_ref().zip(before.source.as_ref()).is_some_and(|(a, b)| Arc::ptr_eq(a, b))
            })
        })
    });
    let next = Session {
        id,
        version: 0,
        display,
        work,
        selected,
        hover: Arc::default(),
        source: None,
        geometry: None,
        convex: Arc::default(),
    };
    cx.edit(|p| {
        if !next.matches(files::model(p, view, id)?)
            || previous.as_ref().map(|s| s.version) != raw(p, view).map(|s| s.version)
        {
            return Err(stale());
        }
        insert(p, view, next);
        Ok(())
    })
}

#[derive(Deserialize, TS)]
#[serde(rename_all = "camelCase")]
struct Request {
    view: u32,
    version: u32,
    action: Action,
}

#[derive(Deserialize, TS)]
#[serde(tag = "kind", rename_all_fields = "camelCase")]
enum Action {
    Display { display: Display },
    Select { pick: Option<Pick> },
    Assign { pick: Pick, material: Option<u32> },
    Discard,
    Commit,
    Remap { from: u32, to: u32, layers: Vec<Layer> },
    Source,
    Preview { options: MeshOptions, kinds: Vec<Kind> },
    Create { options: MeshOptions, targets: Vec<LayerTarget>, allow_dynamic: bool },
}

#[derive(Serialize, TS, Default)]
struct Report {
    faces: usize,
    template: Option<String>,
}

fn action(cx: TaskContext, args: Request) -> Result<Report> {
    let Request { view, version, action } = args;
    let mut report = Report::default();
    let mut next =
        cx.read(|p| current(p, view).filter(|s| s.version == version).map(|s| s.as_ref().clone()).ok_or_else(stale))?;
    let before = next.work.files.clone();
    let mut write = None;
    match action {
        Action::Display { display } => {
            let entry = next.work.layer(display.layer)?;
            if display.mode != Mode::Off && (entry.bodies.is_empty() || display.create) {
                return Err(AppError::refused("No editable collision layer"));
            }
            if display.layer != next.display.layer {
                next.selected = None
            }
            if !display.create {
                next.reset_preview()
            }
            next.display = display;
        }
        Action::Select { pick } => {
            if let Some(pick) = pick {
                next.work.body(pick)?;
                if pick.layer != next.display.layer {
                    return Err(stale());
                }
            }
            next.selected = pick;
        }
        Action::Assign { pick, material } => {
            if next.selected != Some(pick) {
                return Err(stale());
            }
            let material = material.unwrap_or(next.work.body(pick)?.original_materials()[pick.triangle]);
            report.faces = usize::from(next.work.assign(pick, material)?)
        }
        Action::Discard => next.work.discard(),
        Action::Commit => {
            let after = next.work.commit(&cx)?;
            let description = cx.read(|p| Ok(model_core::text(p, "MODEL_CollisionTool_History_Commit", &[])))?;
            write = Some((after, description))
        }
        Action::Remap { from, to, layers } => {
            report.faces = next.work.remap(from, to, &layers)?;
            let after = next.work.commit(&cx)?;
            let description =
                cx.read(|p| Ok(model_core::text(p, "MODEL_CollisionTool_History_Remap", &[&from, &to])))?;
            write = Some((after, description))
        }
        Action::Source => {
            let (game, flver) =
                cx.read(|p| Ok((model_core::Source::of(p)?.game(), files::model(p, view, next.id)?.flver().clone())))?;
            next.source = Some(Arc::new(Source::new(game, flver)?));
            next.reset_preview()
        }
        Action::Preview { options, kinds } => {
            if !next.display.create || kinds.len() > 2 {
                return Err(stale());
            }
            if options.meshes.is_empty() {
                next.reset_preview();
            } else {
                let geometry = next.build(options)?;
                next.convex = Arc::new(Convex::new(&geometry, &kinds)?);
                next.geometry = Some(geometry)
            }
        }
        Action::Create { options, targets, allow_dynamic } => {
            if !next.display.create {
                return Err(stale());
            }
            let geometry = next.build(options)?;
            let (after, template) = geometry.apply(&cx, &before, &targets, allow_dynamic)?;
            report.template = template;
            report.faces = geometry.triangles.len();
            let description = cx.read(|p| Ok(model_core::text(p, "MODEL_CollisionTool_History_Create", &[])))?;
            write = Some((Arc::new(after), description))
        }
    }
    if let Some((after, description)) = write {
        next.work = Work::load(after.clone(), Some(&next.work));
        next.selected = None;
        let edit = files::Replace { id: next.id, before, after, description: Description::new(description) };
        cx.edit(|p| {
            if current(p, view).is_none_or(|s| s.version != version) {
                return Err(stale());
            }
            edit.execute(p, view)?;
            insert(p, view, next);
            Ok(())
        })?
    } else {
        cx.edit(|p| {
            if !next.matches(files::model(p, view, next.id)?) {
                return Err(stale());
            }
            publish(p, view, next, None)
        })?
    }
    Ok(report)
}
pub fn register(r: &mut Registry) {
    r.edit("model/collision/hide", |p, v: View| {
        if raw(p, v.view).is_some() {
            close(p, v.view);
            notify(p, v.view)
        }
        Ok(())
    });
    r.task("model/collision/open", open);
    r.query("model/collision/page", |p, v: View| -> Result<Option<Page>> {
        current(p, v.view).map(|s| s.page()).transpose()
    });
    r.query("model/collision/hover", |p, v: View| Ok(current(p, v.view).and_then(|s| s.hover.read().clone())));
    r.task("model/collision/action", action);
}
