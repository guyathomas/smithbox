//! The working copy belongs to one view. It never enters the map or its history
//! until a copy is placed. A new template invalidates any open field editor.
use super::*;
use sb_contract::{Action, Changes, HistoryId, Part, PropertyEdit, PropertyProvider, PropertyRow, Target};
use sb_core::filter::{Candidate, Filter};
use sb_core::props::{rows_of, FieldChange, FieldOfRow, RowOptions};
use sb_fields::Field;
use sb_maps::meta::MapData;
use sb_settings::{Localization, Settings};
use std::collections::HashMap;

const SOURCE: &str = "map/template";
/// Map views are indexed from zero. Give each template its own history at
/// the other end of that namespace, under the same editor and edit guards.
fn history(id: u32) -> HistoryId {
    HistoryId { editor: "map", view: u32::MAX - id }
}

pub(super) fn register(r: &mut Registry) {
    r.provider(SOURCE, Arc::new(Fields));
    r.edit("map/create/template", prepare);
    r.query("map/create/template-status", page);
    r.edit("map/create/shape", shape);
    r.edit("map/create/filter", filter);
    r.edit("map/create/hide", hide);
}

#[derive(Default)]
struct Templates(HashMap<u32, Template>);
impl Part for Templates {}

pub(super) struct Template {
    pub target: CreationTarget,
    pub id: u32,
    pub kind: EntityKind,
    pub class: String,
    pub entry: Arc<dyn MapEntry>,
    pub placement: point::Placement,
    filter: Filter,
}

#[derive(Deserialize, TS)]
struct Prepare {
    target: CreationTarget,
    kind: EntityKind,
    class: String,
    copy: Option<u32>,
}

#[derive(Serialize, TS)]
struct TemplatePage {
    id: u32,
    history: HistoryId,
    map: DocId,
    kind: EntityKind,
    class: String,
    shape: Option<String>,
    shapes: Vec<String>,
    selection: Option<u32>,
    placement: point::PointStatus,
}

pub(super) fn get(p: &Project, view: u32) -> Result<&Template> {
    let t = p.parts.get::<Templates>()?.0.get(&view).ok_or_else(stale)?;
    if p.parts.get::<MapViews>()?.get(view)?.instance() != t.target.instance
        || p.parts.get::<MapSession>()?.map(t.target.map)?.view() != view
    {
        return Err(stale());
    }
    Ok(t)
}

pub(super) fn current(p: &mut Project, view: u32, id: u32) -> Result<&mut Template> {
    if get(p, view)?.id != id {
        return Err(stale());
    }
    p.parts.get_mut::<Templates>()?.0.get_mut(&view).ok_or_else(stale)
}

fn selection(p: &Project, view: u32, kind: EntityKind, class: &str) -> Option<u32> {
    let maps = p.parts.get::<MapSession>().ok()?;
    let ui = p.parts.get::<MapViews>().ok()?.get(view).ok()?;
    ui.objects().iter().copied().find(|&id| {
        maps.entity(id).is_ok_and(|e| e.kind() == kind && e.entry().is_some_and(|entry| entry.kind().name == class))
    })
}

fn page(p: &Project, view: u32) -> Result<Option<TemplatePage>> {
    let Ok(t) = get(p, view) else { return Ok(None) };
    let shape = t.entry.shape().map(|s| s.name().to_string());
    let shapes = if shape.is_some() {
        ed_map::properties::shapes(p)?.map(|s| s.name().to_owned()).collect()
    } else {
        Vec::new()
    };
    Ok(Some(TemplatePage {
        id: t.id,
        history: history(t.id),
        map: t.target.map,
        kind: t.kind,
        class: t.class.clone(),
        shape,
        shapes,
        selection: selection(p, view, t.kind, &t.class),
        placement: t.placement.status(),
    }))
}

fn prepare(p: &mut Project, req: Prepare) -> Result<u32> {
    let Prepare { target, kind, class, copy } = req;
    if !matches!(kind, EntityKind::Part | EntityKind::Region) {
        return Err(AppError::invalid("Templates support parts and regions"));
    }
    p.take_back()?;
    let map = target.check(p)?;
    let view = target.view;
    let mut entry = blank(map, kind, &class)?;
    if let Some(id) = copy {
        if selection(p, view, kind, &class) != Some(id) {
            return Err(stale());
        }
        let source = p.parts.get::<MapSession>()?.entity(id)?.entry().ok_or_else(stale)?;
        entry = source.copy_entry();
    }
    let id = p.new_id();
    let mut placement = point::Placement::new(view, id);
    let mut filter = Filter::default();
    if let Ok(old) = get(p, view) {
        if old.target.map == target.map {
            placement.inherit(&old.placement);
            filter = old.filter.clone();
        }
    }
    let hook = placement.hook.clone();
    drop_template(p, view)?;
    if placement.status().armed {
        crate::capture::take(p, view, point::TOOL, point::stop);
    }
    p.parts
        .get_or_default::<Templates>()
        .0
        .insert(view, Template { target, id, kind, class, entry, placement, filter });
    scene::set_tools(p, view, &point::key(view), hook);
    point::draw(p, view);
    point::changed(p, view);
    Ok(id)
}

#[derive(Deserialize, TS)]
struct CloseTemplate {
    view: u32,
    id: u32,
}

fn hide(p: &mut Project, req: CloseTemplate) -> Result<()> {
    let current = p.parts.get::<Templates>().ok().and_then(|all| all.0.get(&req.view));
    if current.is_some_and(|t| t.id == req.id) {
        drop_template(p, req.view)?;
    }
    Ok(())
}

fn drop_template(p: &mut Project, view: u32) -> Result<()> {
    if let Some(id) = p.parts.get::<Templates>().ok().and_then(|all| all.0.get(&view)).map(|t| t.id) {
        p.forget(history(id))?;
    }
    point::stop(p, view);
    scene::remove_tools(p, view, &point::key(view));
    if let Ok(all) = p.parts.get_mut::<Templates>() {
        all.0.remove(&view);
    }
    Ok(())
}

#[derive(Deserialize, TS)]
struct FilterTemplate {
    view: u32,
    id: u32,
    query: String,
    exact: bool,
}
fn filter(p: &mut Project, req: FilterTemplate) -> Result<()> {
    let t = current(p, req.view, req.id)?;
    t.filter = Filter::parse(&req.query, req.exact);
    point::changed(p, history(req.id).view);
    Ok(())
}

struct Fields;

fn identify(p: &Project, target: &Target) -> Result<(u32, u32)> {
    let (Some(view), [id]) = (target.view, target.objects.as_slice()) else { return Err(stale()) };
    if get(p, view)?.id != *id {
        return Err(stale());
    }
    Ok((view, *id))
}

impl PropertyProvider for Fields {
    fn docs(&self, p: &Project, target: &Target) -> Result<Vec<DocId>> {
        identify(p, target)?;
        Ok(Vec::new())
    }
    fn rows(&self, p: &Project, target: &Target, open: &[String]) -> Result<Vec<PropertyRow>> {
        let (view, _) = identify(p, target)?;
        let t = get(p, view)?;
        let words = p.shared.get::<Localization>();
        let mut options = RowOptions::new(&words, open);
        let top = t.entry.object_type();
        let settings = p.shared.get::<Settings>();
        let cfg = &settings.map_editor;
        let data = p.parts.get::<MapData>()?;
        let hide = |owner: &dyn sb_fields::Object, field: &sb_fields::FieldDesc| {
            let ty = owner.object_type();
            let meta = data.meta.field(&ty.name, &field.name);
            let alias = meta.and_then(|m| m.alt_name.as_deref()).unwrap_or("");
            meta.is_some_and(|m| m.is_hidden || m.is_index)
                || (!cfg.MapEditor_Properties_Display_Unknown_Properties
                    && (field.name.get(..3).is_some_and(|s| s.eq_ignore_ascii_case("unk"))
                        || meta.is_some_and(|m| m.is_unknown)))
                || (ty == top
                    && (matches!(field.name.as_ref(), "Name" | "Position")
                        || !t.filter.matches(&Candidate::new(&field.name).alias(alias))))
        };
        let dress = |of: &FieldOfRow, row: &mut PropertyRow| {
            if let Some(meta) = data.meta.field(&of.owner.object_type().name, &of.field.name) {
                row.help.clone_from(&meta.wiki);
                if let Some(alias) = meta.alt_name.as_ref().filter(|_| cfg.MapEditor_Properties_Enable_Commmunity_Names)
                {
                    row.label = of.index.map_or_else(|| alias.clone(), |i| format!("{alias}[{i}]"));
                }
            }
        };
        options.hidden = Some(&hide);
        options.each = Some(&dress);
        Ok(rows_of(t.entry.as_ref(), &options))
    }
    fn action(&self, p: &Project, target: &Target, edit: &PropertyEdit) -> Result<Option<Box<dyn Action>>> {
        let (view, id) = identify(p, target)?;
        let t = get(p, view)?;
        let words = p.shared.get::<Localization>();
        if matches!(edit.path(), "Position" | "Name") || edit.path().starts_with("Position.") {
            return Err(AppError::invalid("Position and name are assigned on placement"));
        }
        let Some(mut change) = FieldChange::of(t.entry.as_ref(), edit, None, &words)? else { return Ok(None) };
        let mut next = t.entry.copy_entry();
        change.swap(writable(&mut next)?)?;
        Ok(Some(Box::new(Replace { view, id, expected: t.entry.clone(), next })))
    }
}

struct Replace {
    view: u32,
    id: u32,
    expected: Arc<dyn MapEntry>,
    next: Arc<dyn MapEntry>,
}

impl Action for Replace {
    fn apply(&mut self, p: &mut Project, _redo: bool) -> Result<Changes> {
        let t = current(p, self.view, self.id)?;
        if !Arc::ptr_eq(&self.expected, &t.entry) {
            return Err(stale());
        }
        std::mem::swap(&mut self.next, &mut t.entry);
        self.expected = t.entry.clone();
        Ok(Changes::default())
    }
    fn undo(&mut self, p: &mut Project) -> Result<Changes> {
        self.apply(p, false)
    }
    fn describe(&self) -> Description {
        Description::new("MAP_CreateAtPoint_Properties_Header")
    }
}

#[derive(Deserialize, TS)]
struct ShapeRequest {
    view: u32,
    id: u32,
    shape: String,
}
fn shape(p: &mut Project, req: ShapeRequest) -> Result<()> {
    p.take_back()?;
    let ShapeRequest { view, id, shape } = req;
    let t = get(p, view)?;
    if t.id != id {
        return Err(stale());
    }
    let old = t.entry.shape().ok_or_else(stale)?;
    if old.name() == shape {
        return Ok(());
    }
    let new = ed_map::properties::shapes(p)?.find(|s| s.name() == shape).ok_or_else(stale)?;
    let mut next = t.entry.copy_entry();
    sb_fields::set(writable(&mut next)?, "Shape", Field::get(&new))?;
    let action = Replace { view, id, expected: t.entry.clone(), next };
    p.execute(history(id), Box::new(action))?;
    Ok(())
}
