//! Multiplayer forbidden regions in an Elden Ring map. Map-local coordinates stay
//! local in the file, including when several shifted maps share the same view.
mod boxes;
mod edit;
mod input;
mod overlay;

use crate::capture;
use ed_map::{
    companion::mfr,
    entities::Places,
    scene,
    session::{MapSession, MapViews},
};
use parking_lot::Mutex;
use sb_contract::{AppError, DocId, Part, Project, ProjectType, Registry, Result};
use sb_io::{Matrix4x4, Vector3};
use sb_mapfiles::mfr::{Entry, EntryType, Mfr};
use sb_project::project_model::ProjectModel;
use sb_settings::Settings;
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, sync::Arc};
use ts_rs::TS;

const TOOL: &str = "forbidden";

pub fn register(r: &mut Registry) {
    r.query("map/forbidden/supported", |p, _: ()| supported(p));
    r.edit("map/forbidden/page", page);
    r.edit("map/forbidden/edit", edit::action);
    r.edit("map/forbidden/hide", hide);
    r.query("map/forbidden/overlay", show);
    r.query("map/forbidden/hover", hover);
}

fn supported(p: &Project) -> Result<bool> {
    Ok(p.parts.get::<ProjectModel>()?.descriptor.project_type == ProjectType::ER)
}

#[derive(Default)]
struct Views(HashMap<u32, Arc<Hook>>);
impl Part for Views {}

struct Hook {
    view: u32,
    state: Mutex<State>,
}

#[derive(Clone)]
struct Map {
    id: DocId,
    name: String,
    root: Matrix4x4,
    data: Option<Arc<Mfr>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Pick {
    id: DocId,
    index: usize,
}

#[derive(Default)]
struct State {
    maps: Vec<Map>,
    current: Option<DocId>,
    follow: Option<DocId>,
    selected: Option<usize>,
    hover: Option<Pick>,
    editing: bool,
    placing: bool,
    multi: bool,
    swallow: bool,
    revision: u32,
    preview: Option<Entry>,
    missed: bool,
}

impl State {
    fn change(&mut self) {
        self.preview = None;
        self.revision = self.revision.wrapping_add(1);
    }
    fn map(&self) -> Option<&Map> {
        self.current.and_then(|id| self.maps.iter().find(|m| m.id == id))
    }
    fn entry(&self) -> Option<&Entry> {
        self.map()?.data.as_ref()?.entries.get(self.selected?)
    }
    fn new_type(&self) -> EntryType {
        if self.multi {
            EntryType::MULTIPLAY_LIMIT
        } else {
            EntryType::SAVE_LIMIT
        }
    }
    fn select(&mut self, id: DocId, index: Option<usize>) {
        self.current = Some(id);
        self.selected = index;
        self.change();
    }
    fn refresh(&mut self, p: &Project, view: u32) -> Result<()> {
        let visible = maps(p, view)?;
        let active = p.parts.get::<MapViews>()?.get(view)?.map();
        let focus = visible.iter().find(|m| Some(m.name.as_str()) == active).map(|m| m.id);
        let mut current = self.current.filter(|id| visible.iter().any(|m| m.id == *id));
        if focus != self.follow {
            self.follow = focus;
            current = focus.or(current);
        }
        let next = current.or_else(|| visible.first().map(|m| m.id));
        if next != self.current {
            self.current = next;
            self.selected = None;
            self.placing = false;
            self.change();
        }
        if self.maps.len() != visible.len()
            || !self.maps.iter().zip(&visible).all(|(a, b)| a.id == b.id && a.root == b.root && same(&a.data, &b.data))
        {
            self.maps = visible;
            self.hover = None;
            self.change();
        }
        if self.entry().is_none() {
            self.selected = None;
        }
        Ok(())
    }
    fn stop(&mut self) {
        self.editing = false;
        self.placing = false;
        self.hover = None;
        self.swallow = false;
        self.change();
    }
}

fn maps(p: &Project, view: u32) -> Result<Vec<Map>> {
    let mut maps = p
        .parts
        .get::<MapSession>()?
        .maps()
        .iter()
        .filter(|m| m.view() == view)
        .map(|m| {
            Ok(Map {
                id: m.id(),
                name: m.name().to_owned(),
                root: Places::of(p, m).world_matrix(m.root())?,
                data: mfr::get(p, m.id())?,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    maps.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(maps)
}

fn same(a: &Option<Arc<Mfr>>, b: &Option<Arc<Mfr>>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => Arc::ptr_eq(a, b),
        (None, None) => true,
        _ => false,
    }
}

fn existing(p: &Project, view: u32) -> Option<Arc<Hook>> {
    p.parts.get::<Views>().ok()?.0.get(&view).cloned()
}

fn stop(p: &mut Project, view: u32) {
    if let Some(hook) = existing(p, view) {
        let mut state = hook.state.lock();
        state.stop();
        state.redraw(p, view);
    }
}

fn hide(p: &mut Project, view: u32) -> Result<()> {
    capture::release(p, view, TOOL);
    scene::remove_tools(p, view, &format!("{TOOL}/{view}"));
    if let Ok(v) = p.parts.get_mut::<Views>() {
        if let Some(h) = v.0.remove(&view) {
            h.state.lock().stop();
        }
    }
    show(p, view)
}

fn show(p: &Project, view: u32) -> Result<()> {
    if !supported(p)? || scene::stage(p, view).is_err() {
        return Ok(());
    }
    if let Some(hook) = existing(p, view) {
        let mut state = hook.state.lock();
        state.refresh(p, view)?;
        state.redraw(p, view);
    } else {
        let maps = if p.shared.get::<Settings>().map_editor.MapEditor_Display_Forbidden_Regions {
            maps(p, view)?
        } else {
            Vec::new()
        };
        State { maps, ..Default::default() }.redraw(p, view);
    }
    Ok(())
}

#[derive(Serialize, TS)]
struct Hover {
    map: String,
    index: usize,
}
fn hover(p: &Project, view: u32) -> Result<Option<Hover>> {
    let Some(hook) = existing(p, view) else { return Ok(None) };
    let state = hook.state.lock();
    Ok(state
        .hover
        .and_then(|h| state.maps.iter().find(|m| m.id == h.id).map(|m| Hover { map: m.name.clone(), index: h.index })))
}

#[derive(Serialize, TS)]
struct Info {
    view: u32,
    revision: u32,
    maps: Vec<(DocId, String)>,
    current: Option<DocId>,
    document: Option<Document>,
    selected: Option<usize>,
    editing: bool,
    placing: bool,
    multi: bool,
    missed: bool,
    viewport: bool,
    can_fit: bool,
}

#[derive(Serialize, TS)]
struct Document {
    origin: [f32; 3],
    depth: i32,
    size: f32,
    modified: bool,
    entries: Vec<BoxInfo>,
}

#[derive(Serialize, TS)]
struct BoxInfo {
    kind: u8,
    cell: u32,
    center: [f32; 3],
    size: [f32; 3],
    rotation: [f32; 3],
    mirrored: bool,
    outside: bool,
}

fn xyz(v: Vector3) -> [f32; 3] {
    [v.x, v.y, v.z]
}

fn page(p: &mut Project, view: u32) -> Result<Info> {
    if !supported(p)? {
        return Err(AppError::unsupported("Forbidden regions require Elden Ring"));
    }
    p.parts.get::<MapViews>()?.get(view)?;
    let hook = p
        .parts
        .get_or_default::<Views>()
        .0
        .entry(view)
        .or_insert_with(|| Arc::new(Hook { view, state: Mutex::default() }))
        .clone();
    scene::set_tools(p, view, &format!("{TOOL}/{view}"), hook.clone());
    let mut state = hook.state.lock();
    state.refresh(p, view)?;
    if state.editing && capture::current(p, view) != Some(TOOL) {
        state.stop();
    }
    state.redraw(p, view);
    let mut document = None;
    let mut can_fit = false;
    if let Some(map) = state.map() {
        can_fit = edit::bounds(p, view, map).is_some();
        if let Some(m) = &map.data {
            let entries = m
                .entries
                .iter()
                .map(|e| BoxInfo {
                    kind: e.r#type.0,
                    cell: e.cell,
                    center: xyz(e.center),
                    size: xyz(e.half_extents * 2.),
                    rotation: xyz(boxes::euler(e)),
                    mirrored: boxes::mirrored(e),
                    outside: !boxes::inside(m, e),
                })
                .collect();
            document = Some(Document {
                origin: xyz(m.origin),
                depth: m.grid_depth,
                size: m.grid_size,
                entries,
                modified: mfr::modified(p, map.id)?,
            });
        }
    }
    Ok(Info {
        view,
        revision: state.revision,
        maps: state.maps.iter().map(|m| (m.id, m.name.clone())).collect(),
        current: state.current,
        document,
        selected: state.selected,
        editing: state.editing,
        placing: state.placing,
        multi: state.multi,
        viewport: scene::stage(p, view).is_ok(),
        can_fit,
        missed: state.missed,
    })
}

#[cfg(test)]
mod tests;
