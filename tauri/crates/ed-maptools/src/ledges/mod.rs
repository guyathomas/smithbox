//! Sekiro collision authoring. EDGE uses the high collision where available.
//! WALL keys always come from the low collision.
mod edit;
mod input;
mod paint;
mod viewport;

use crate::capture;
use ed_map::{
    companion::sekiro,
    entities::{Places, Role},
    scene::{self, walls::Geometry},
    session::{EntityKind, MapSession, MapViews},
};
use parking_lot::Mutex;
use sb_contract::{AppError, Description, DocId, Part, Project, ProjectType, Registry, Result};
use sb_edit::Edit;
use sb_io::{Matrix4x4, Vector3};
use sb_mapfiles::{
    edge::{Edge, EdgeType},
    edge_edit::{self as edge, Handle, HandleKind, PointRef},
    NoJumpWall, Wall,
};
use sb_project::project_model::ProjectModel;
use sb_settings::Settings;
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, sync::Arc};
use ts_rs::TS;

const TOOL: &str = "ledges";

pub fn register(r: &mut Registry) {
    r.query("map/ledges/supported", |p, _: ()| supported(p));
    r.edit("map/ledges/page", page);
    r.edit("map/ledges/action", edit::action);
    r.edit("map/ledges/hide", hide);
    r.query("map/ledges/hover", viewport::hover);
}

fn supported(p: &Project) -> Result<bool> {
    Ok(p.parts.get::<ProjectModel>()?.descriptor.project_type == ProjectType::SDT)
}
fn stale() -> AppError {
    AppError::conflict("The selected collision or a companion file changed. Refresh the selection and try again.")
}
fn invalid() -> AppError {
    AppError::invalid("Select a valid EDGE entry or point")
}

#[derive(Default)]
struct Hooks(HashMap<u32, Arc<Hook>>);
impl Part for Hooks {}

struct Hook {
    view: u32,
    instance: u32,
    state: Mutex<State>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
enum Mode {
    #[default]
    Off,
    Select,
    AddGrapple,
    DrawHang,
    DrawHug,
    Wall,
    NotWall,
    Remove,
    NoJump,
    AllowJump,
}

impl Mode {
    fn painting(self) -> bool {
        matches!(self, Self::Wall | Self::NotWall | Self::Remove | Self::NoJump | Self::AllowJump)
    }
    fn segment(self) -> Option<EdgeType> {
        match self {
            Self::DrawHang => Some(EdgeType::Hang),
            Self::DrawHug => Some(EdgeType::Hug),
            _ => None,
        }
    }
}

#[derive(Clone)]
struct Collision {
    id: u32,
    map: DocId,
    version: u64,
    name: String,
    map_name: String,
    model: String,
    world: Matrix4x4,
    inverse: Matrix4x4,
    file: Option<Arc<Edge>>,
    handles: Arc<Vec<Handle>>,
    wall: Option<Arc<Wall>>,
    no_jump: Option<Arc<NoJumpWall>>,
    visible: bool,
    geometry: Option<Arc<Geometry>>,
    surfaces: Option<Arc<Vec<Geometry>>>,
}

fn same<T>(a: &Option<Arc<T>>, b: &Option<Arc<T>>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(x), Some(y)) => Arc::ptr_eq(x, y),
        _ => false,
    }
}

impl Collision {
    fn up(&self) -> Vector3 {
        let up = Vector3::UNIT_Y.transform_normal(&self.inverse);
        if up.length_squared() < 1e-12 {
            Vector3::UNIT_Y
        } else {
            up.normalize()
        }
    }
    fn current(&self, p: &Project) -> Result<bool> {
        let map = p.parts.get::<MapSession>()?.map(self.map)?;
        Ok(map.changes() == self.version
            && map.entity(self.id).is_ok()
            && self.visible != ed_map::page::is_hidden(p, self.id)
            && Places::of(p, map).world_matrix(self.id)? == self.world
            && same(&self.file, &sekiro::edge(p, self.map, &self.model)?)
            && same(&self.wall, &sekiro::wall(p, self.map, &self.model)?)
            && same(&self.no_jump, &sekiro::no_jump(p, self.map, &self.model)?))
    }
    fn content(&self) -> Result<&Edge> {
        self.file.as_deref().ok_or_else(invalid)
    }
    fn editable(&self) -> Result<Edge> {
        self.file.as_deref().cloned().or_else(|| edge::create_file(&self.model)).ok_or_else(invalid)
    }
}

#[derive(Clone, Copy)]
enum Drawing {
    Start(Vector3),
    End(PointRef),
}

#[derive(Default)]
struct State {
    revision: u32,
    edges_visible: bool,
    walls_visible: bool,
    next_probe: Option<std::time::Instant>,
    parts: Vec<Collision>,
    last_selected: Option<u32>,
    active: Option<u32>,
    selected: Option<usize>,
    picked: Option<(HandleKind, PointRef)>,
    mode: Mode,
    drawing: Option<Drawing>,
    pressed: Option<input::Press>,
    preview: Option<Edge>,
    stroke: paint::Stroke,
    hover: Option<viewport::Hit>,
    message: Option<String>,
}

impl State {
    fn change(&mut self) {
        self.revision = self.revision.wrapping_add(1);
        self.message = None;
    }
    fn part(&self, id: u32) -> Result<&Collision> {
        self.parts.iter().find(|p| p.id == id).ok_or_else(stale)
    }
    fn active(&self) -> Result<&Collision> {
        self.part(self.active.ok_or_else(invalid)?)
    }
    fn picked(&self) -> Option<&Handle> {
        let (kind, point) = self.picked?;
        edge::find(&self.active().ok()?.handles, kind, point)
    }
    fn clear_gesture(&mut self) {
        self.hover = None;
        self.drawing = None;
        self.pressed = None;
        self.preview = None;
        self.stroke = Default::default();
    }
    fn switch(&mut self, id: Option<u32>) {
        if self.active != id {
            self.clear_gesture();
            self.active = id;
            self.selected = None;
            self.picked = None;
            self.change();
        }
    }
    fn select(&mut self, index: Option<usize>) {
        self.selected = index;
        self.picked = None;
        self.pressed = None;
        self.preview = None;
        self.change();
    }
    fn mode(&mut self, mode: Mode) {
        self.clear_gesture();
        self.mode = mode;
        self.change();
    }
    fn enabled(&self) -> bool {
        self.mode != Mode::Off && if self.mode.painting() { self.walls_visible } else { self.edges_visible }
    }
    fn filters(&mut self, p: &Project) -> bool {
        let before = self.enabled();
        let settings = p.shared.get::<Settings>();
        self.edges_visible = settings.map_editor.MapEditor_BasicFilter_EdgePoint;
        self.walls_visible = settings.map_editor.MapEditor_BasicFilter_Wall;
        before != self.enabled()
    }
    fn invalidate_pick(&mut self) {
        let editing = self.drawing.is_some() || self.preview.is_some() || self.stroke.dirty();
        self.clear_gesture();
        self.picked = None;
        self.change();
        if editing {
            self.message = Some("The collision or its visibility changed. The pending gesture was cancelled.".into());
        }
    }
    fn probe(&mut self, p: &Project, view: u32) -> bool {
        let mut changed = self.filters(p);
        let mut streamed = false;
        for c in &mut self.parts {
            let geometry = scene::walls::geometry(p, view, c.id);
            let surfaces = scene::walls::edge_surfaces(p, view, c.id);
            let visible = !ed_map::page::is_hidden(p, c.id);
            let wall_changed = !same(&geometry, &c.geometry);
            let edge_changed = !same(&surfaces, &c.surfaces);
            let visibility_changed = visible != c.visible;
            streamed |= wall_changed || edge_changed || visibility_changed;
            changed |= (visibility_changed || wall_changed) && self.stroke.touches(c.id)
                || (visibility_changed || edge_changed) && !self.mode.painting() && self.active == Some(c.id);
            c.geometry = geometry;
            c.surfaces = surfaces;
            c.visible = visible;
        }
        if changed {
            self.invalidate_pick();
        } else if streamed {
            // A newly streamed neighbour may be under the pointer, but shouldn't
            // interrupt a chain or release a stroke on a different collision.
            self.hover = None;
            input::changed(p, view);
        }
        changed
    }
    fn refresh(&mut self, p: &Project, view: u32) -> Result<()> {
        let selected = p.parts.get::<MapViews>()?.get(view)?.objects();
        let mut parts = Vec::new();
        let mut cache = HashMap::new();
        let mut errors = Vec::new();
        for map in p.parts.get::<MapSession>()?.maps().iter().filter(|m| m.view() == view) {
            let places = Places::of(p, map);
            for (id, _) in map.of_kind(EntityKind::Part).filter(|(_, e)| e.role() == Some(Role::Collision)) {
                let model = map.value(id, "ModelName")?.as_str().unwrap_or("").to_owned();
                if !model.starts_with(['h', 'H', 'l', 'L']) || model.len() < 2 {
                    continue;
                }
                let world = places.world_matrix(id)?;
                let Some(inverse) = world.invert() else { continue };
                let data = (|| {
                    Ok::<_, AppError>((
                        sekiro::edge(p, map.id(), &model)?,
                        sekiro::wall(p, map.id(), &model)?,
                        sekiro::no_jump(p, map.id(), &model)?,
                    ))
                })();
                let (file, wall, no_jump) = match data {
                    Ok(data) => data,
                    Err(e) => {
                        errors.push(format!("{model}: {e}"));
                        continue;
                    }
                };
                let handles = cache
                    .entry((map.id(), model.clone()))
                    .or_insert_with(|| {
                        self.parts
                            .iter()
                            .find(|c| c.id == id && same(&c.file, &file))
                            .map(|c| c.handles.clone())
                            .unwrap_or_else(|| Arc::new(file.as_deref().map(edge::handles).unwrap_or_default()))
                    })
                    .clone();
                parts.push(Collision {
                    id,
                    map: map.id(),
                    version: map.changes(),
                    name: map.name_of(id).into_owned(),
                    model,
                    map_name: map.name().to_owned(),
                    world,
                    inverse,
                    file,
                    handles,
                    wall,
                    no_jump,
                    visible: !ed_map::page::is_hidden(p, id),
                    geometry: scene::walls::geometry(p, view, id),
                    surfaces: scene::walls::edge_surfaces(p, view, id),
                });
            }
        }
        let selection = selected.iter().copied().find(|id| parts.iter().any(|c| c.id == *id));
        let changed = self.filters(p)
            || parts.len() != self.parts.len()
            || parts.iter().zip(&self.parts).any(|(a, b)| {
                a.id != b.id
                    || a.map != b.map
                    || a.version != b.version
                    || a.world != b.world
                    || (a.visible != b.visible || !same(&a.geometry, &b.geometry)) && self.stroke.touches(a.id)
                    || (a.visible != b.visible || !same(&a.surfaces, &b.surfaces))
                        && !self.mode.painting()
                        && self.active == Some(a.id)
                    || !same(&a.file, &b.file)
                    || !same(&a.wall, &b.wall)
                    || !same(&a.no_jump, &b.no_jump)
            });
        self.parts = parts;
        if changed {
            self.invalidate_pick();
        }
        if self.active.is_some_and(|id| self.part(id).is_err())
            || (self.last_selected != selection && selection.is_some())
        {
            self.switch(selection);
        }
        self.last_selected = selection;
        if let Some(index) = self.selected {
            self.selected = self
                .active()
                .ok()
                .and_then(|c| c.file.as_ref())
                .and_then(|e| e.edges.len().checked_sub(1))
                .map(|last| last.min(index));
        }
        if !errors.is_empty() {
            self.message = Some(errors.join("\n"));
        }
        if self.mode != Mode::Off && capture::current(p, view) != Some(TOOL) {
            self.mode(Mode::Off);
        }
        Ok(())
    }
}

fn existing(p: &Project, view: u32) -> Option<Arc<Hook>> {
    let hook = p.parts.get::<Hooks>().ok()?.0.get(&view)?;
    (hook.instance == p.parts.get::<MapViews>().ok()?.get(view).ok()?.instance()).then(|| hook.clone())
}

fn stop(p: &mut Project, view: u32) {
    if let Some(hook) = existing(p, view) {
        let mut s = hook.state.lock();
        s.mode(Mode::Off);
        s.redraw(p, view);
    }
}

fn hide(p: &mut Project, view: u32) -> Result<()> {
    capture::release(p, view, TOOL);
    scene::remove_tools(p, view, &format!("{TOOL}/{view}"));
    let hook = p.parts.get_mut::<Hooks>().ok().and_then(|h| h.0.remove(&view));
    if let Some(hook) = hook {
        let mut s = hook.state.lock();
        s.mode(Mode::Off);
        s.switch(None);
        s.redraw(p, view);
    }
    Ok(())
}

fn page(p: &mut Project, view: u32) -> Result<edit::Page> {
    if !supported(p)? {
        return Err(AppError::unsupported("EDGE and WALL require Sekiro"));
    }
    let instance = p.parts.get::<MapViews>()?.get(view)?.instance();
    let hook = existing(p, view).unwrap_or_else(|| {
        let hook = Arc::new(Hook { view, instance, state: Mutex::default() });
        p.parts.get_or_default::<Hooks>().0.insert(view, hook.clone());
        scene::set_tools(p, view, &format!("{TOOL}/{view}"), hook.clone());
        hook
    });
    let mut s = hook.state.lock();
    s.refresh(p, view)?;
    s.redraw(p, view);
    s.page(p, view, instance)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sb_mapfiles::wall::CellType;

    #[test]
    fn bindings() {
        sb_contract::assert_bindings("ed-maptools/ledges", super::register);
    }

    #[test]
    fn wall_and_jump_edits_are_independent_and_repeated_hits_are_idempotent() {
        let mut m = sekiro::Marks::default();
        for mode in [Mode::Wall, Mode::NoJump, Mode::NoJump] {
            paint::set(&mut m, "h000123", 42, mode).unwrap();
        }
        assert_eq!(m.triangles.len(), 1);
        assert_eq!(m.triangles[0].cell.collision_id, 123);
        assert_eq!(m.no_jump, [42]);
        paint::set(&mut m, "h000123", 42, Mode::NotWall).unwrap();
        assert_eq!(m.triangles[0].cell.r#type, CellType::None);
        assert_eq!(m.triangles[0].cell.collision_id, 0);
        paint::set(&mut m, "h000123", 42, Mode::Remove).unwrap();
        assert!(m.triangles.is_empty());
        assert_eq!(m.no_jump, [42]);
        paint::set(&mut m, "h000123", 42, Mode::AllowJump).unwrap();
        assert_eq!(m, sekiro::Marks::default());
    }
}
