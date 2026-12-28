//! Sekiro object EDGE files and read-only map-piece placements.
//!
//! An edit starts from an immutable revision of the active model. Changes
//! replace the sidecar through the view's normal document history. Only
//! the in-progress point, selection and gesture mode belong to the view.
mod actions;
mod draw;
pub mod fields;

use crate::model_core::{self, can_have_edge, ModelBank, ModelDoc, ModelViews, ObjectKind, Source};
use fields::{problems, wire, Problem, Row};
use parking_lot::RwLock;
use sb_contract::{
    event::{ViewChange, ViewChanged},
    AppError, DocId, Event, Part, Project, ProjectType, Registry, Result,
};
use sb_edit::Edit;
use sb_io::{Matrix4x4, Vector3};
use sb_mapfiles::{
    edge::{Edge, EdgeType},
    edge_edit::{self as edit, Handle, HandleKind, PointRef},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    sync::{atomic::AtomicBool, Arc},
};
use ts_rs::TS;

pub(crate) use actions::{apply, Command};
pub(crate) use draw::Target;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub(crate) enum Mode {
    #[default]
    Off,
    Select,
    AddGrapple,
    DrawHang,
    DrawHug,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub(crate) struct Stamp {
    view: u32,
    id: DocId,
    revision: u32,
    sequence: u32,
}

#[derive(Clone, Copy)]
enum Draw {
    First(Vector3),
    End(PointRef),
}

#[derive(Clone, Copy, Default, Serialize, TS)]
pub(crate) struct Hover {
    pub entry: Option<usize>,
    pub handle: Option<u8>,
    pub target: Option<[f32; 3]>,
}

#[derive(Clone)]
pub(crate) struct Session {
    pub stamp: Stamp,
    pub mode: Mode,
    pub selected: Option<usize>,
    pub picked: Option<(HandleKind, PointRef)>,
    pub focus: Arc<AtomicBool>,
    pub hover: Arc<RwLock<Hover>>,
    draw: Option<Draw>,
    message: Option<String>,
}

#[derive(Default)]
struct Sessions {
    views: HashMap<u32, Arc<Session>>,
    sequence: u32,
}
impl Part for Sessions {}

#[derive(Serialize, TS)]
#[serde(rename_all = "camelCase")]
struct Page {
    stamp: Stamp,
    name: String,
    file: String,
    id: Option<i32>,
    collision: Option<String>,
    editable: bool,
    created: bool,
    mode: Mode,
    drawing: bool,
    first: bool,
    entries: Vec<Row>,
    selected: Option<usize>,
    picked: Option<(String, u8, usize)>,
    wire: Option<String>,
    params: bool,
    issues: Vec<Problem>,
    message: Option<String>,
}

fn stale() -> AppError {
    AppError::conflict("The model or EDGE selection changed. Try again.")
}

fn invalid() -> AppError {
    AppError::invalid("Choose a valid EDGE entry or point")
}

fn model(p: &Project, view: u32, id: DocId) -> Result<&ModelDoc> {
    let active = p.parts.get::<ModelViews>()?.get(view)?;
    if active.loading().is_some() || active.model() != Some(id) || Source::of(p)?.game() != ProjectType::SDT {
        return Err(stale());
    }
    p.parts.get::<ModelBank>()?.open(id)
}

fn editable(p: &Project, doc: &ModelDoc) -> Result<bool> {
    let container = p.parts.get::<ModelBank>()?.container(doc.container)?;
    Ok(!doc.is_edge_of_map() && can_have_edge(container, Source::of(p)?.game()))
}

pub(crate) fn current(p: &Project, view: u32) -> Option<&Arc<Session>> {
    let session = p.parts.get::<Sessions>().ok()?.views.get(&view)?;
    let Stamp { id, revision, .. } = session.stamp;
    model(p, view, id).ok()?;
    (p.documents().version(id) == Some(revision)).then_some(session)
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

fn publish(p: &mut Project, mut session: Session) {
    let sessions = p.parts.get_or_default::<Sessions>();
    sessions.sequence = sessions.sequence.wrapping_add(1).max(1);
    session.stamp.sequence = sessions.sequence;
    session.hover = Arc::default();
    let view = session.stamp.view;
    sessions.views.insert(view, Arc::new(session));
    notify(p, view);
}

impl Session {
    fn page(&self, p: &Project) -> Result<Page> {
        let Stamp { view, id, .. } = self.stamp;
        let doc = model(p, view, id)?;
        let attached = doc.edge();
        let edge = attached.map(|s| s.data.as_ref());
        let file = attached
            .and_then(|s| s.file())
            .and_then(|s| s.rsplit(['/', '\\']).next().map(String::from))
            .unwrap_or_else(|| edit::object_file_name(&doc.name));
        let number = doc.name.rsplit('_').next().unwrap_or(&doc.name);
        let (params, wire) = wire(p, self.selected.and_then(|i| edge?.edges.get(i)));
        let picked = self.picked.and_then(|(kind, point)| {
            let handles = edit::handles(edge?);
            let handle = edit::find(&handles, kind, point)?;
            Some((format!("{kind:?}"), point.point, handle.points.len()))
        });
        Ok(Page {
            stamp: self.stamp,
            name: doc.name.clone(),
            file,
            id: edge.map(|e| e.id),
            collision: doc.is_edge_of_map().then(|| format!("h{number}")),
            editable: editable(p, doc)?,
            created: attached.is_some_and(|s| s.is_new()),
            mode: self.mode,
            drawing: self.draw.is_some(),
            first: matches!(self.draw, Some(Draw::First(_))),
            entries: edge.map(|e| e.edges.iter().map(Row::from).collect()).unwrap_or_default(),
            selected: self.selected,
            picked,
            wire,
            params,
            issues: problems(edge),
            message: self.message.clone(),
        })
    }

    pub(crate) fn anchor(&self, handles: &[Handle]) -> Option<Vector3> {
        match self.draw? {
            Draw::First(start) => Some(start),
            Draw::End(point) => edit::find(handles, HandleKind::Vertex, point).map(|h| h.position),
        }
    }
}

#[derive(Deserialize, TS)]
struct Open {
    view: u32,
    id: DocId,
}

fn new_session(p: &Project, view: u32, id: DocId) -> Result<Session> {
    let doc = model(p, view, id)?;
    let revision = p.documents().version(id).ok_or_else(stale)?;
    let previous = p.parts.get::<Sessions>().ok().and_then(|s| s.views.get(&view)).filter(|s| s.stamp.id == id);
    // A history step can remove or reorder points. Keep the row in view
    // but never carry a captured handle or a chain across that boundary.
    let mode = previous.map_or(Mode::Off, |s| s.mode);
    let selected = previous
        .and_then(|s| s.selected)
        .and_then(|index| doc.edge()?.data.edges.len().checked_sub(1).map(|last| index.min(last)));
    Ok(Session {
        stamp: Stamp { view, id, revision, sequence: 0 },
        mode,
        selected,
        picked: None,
        focus: Arc::default(),
        hover: Arc::default(),
        draw: None,
        message: None,
    })
}

fn page(p: &mut Project, Open { view, id }: Open) -> Result<Page> {
    if let Some(session) = current(p, view).filter(|s| s.stamp.id == id) {
        return session.page(p);
    }
    let session = new_session(p, view, id)?;
    publish(p, session);
    current(p, view).ok_or_else(stale)?.page(p)
}

#[derive(Deserialize, Serialize, TS)]
pub(crate) struct FrameEntry {
    pub view: u32,
    pub id: DocId,
    pub revision: u32,
    pub object: u32,
    pub index: usize,
}

// ModelPropertyView's eye works without an open EDGE panel, including for read-only map
// pieces. An index is meaningful only in the revision and sidecar the grid actually showed.
fn frame_entry(p: &mut Project, FrameEntry { view, id, revision, object, index }: FrameEntry) -> Result<()> {
    let doc = model(p, view, id)?;
    if p.documents().version(id) != Some(revision)
        || p.parts.get::<ModelViews>()?.get(view)?.selection() != [object]
        || doc.index(ObjectKind::Edge, object).is_none()
    {
        return Err(stale());
    }
    doc.edge().and_then(|file| file.data.edges.get(index)).ok_or_else(invalid)?;
    let mut session = match current(p, view) {
        Some(session) => session.as_ref().clone(),
        None => new_session(p, view, id)?,
    };
    session.select(Some(index));
    session.message = None;
    session.focus = Arc::new(AtomicBool::new(true));
    publish(p, session);
    Ok(())
}

#[derive(Deserialize, TS)]
struct View {
    view: u32,
}

pub fn register(r: &mut Registry) {
    r.query("model/edge/supported", |p, (): ()| Ok(Source::of(p)?.game() == ProjectType::SDT));
    r.edit("model/edge/page", page);
    r.edit("model/edge/action", actions::action);
    r.edit("model/edge/frame-entry", frame_entry);
    r.query("model/edge/hover", |p, args: View| Ok(current(p, args.view).map(|s| *s.hover.read())));
    r.edit("model/edge/hide", |p, args: View| {
        if p.parts.get::<Sessions>().ok().is_some_and(|s| s.views.contains_key(&args.view)) {
            close(p, args.view);
            notify(p, args.view);
        }
        Ok(())
    });
}
