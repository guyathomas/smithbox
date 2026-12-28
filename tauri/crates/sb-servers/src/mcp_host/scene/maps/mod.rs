//! The editor's active view owns map selection, loads and history.
//! Pin the project and view instance across long operations.
mod catalog;
mod edit;
mod query;
mod report;

use super::*;
use ed_map::{
    actions,
    session::{self, EntityKind, LoadOptions, MapLoads, MapSession, MapState, MapViews, OpenMap},
};
use edit::{
    change_map_entity_type, create_map_entity, delete_map_entities, duplicate_map_entity, list_map_entity_types,
    set_map_entity_fields,
};
use query::query_maps;
use sb_contract::list::SelectMode;
use sb_maps::read::MapEntry;
use std::time::{Duration, Instant};

pub(super) fn register(r: &mut Registry) {
    r.service::<dyn EditorPart>(Arc::new(Part));
    Group::new("maps", catalog::tools).register(r);
}

struct Part;
impl EditorPart for Part {
    fn name(&self) -> &'static str {
        "maps"
    }
    fn id(&self) -> &'static str {
        session::EDITOR
    }
    fn require(&self, p: &Project) -> ToolResult<()> {
        view(p).map(|_| ())
    }
    fn history(&self, p: &Project, _: &ToolCall) -> ToolResult<HistoryId> {
        Ok(session::history(view(p)?))
    }
    fn words(&self) -> (&'static str, &'static str) {
        ("map", "map(s)")
    }
    fn check(&self, c: &ToolCall) -> ToolResult<Checked> {
        report::check(c)
    }
    fn compare(&self, c: &ToolCall) -> ToolResult<Value> {
        report::compare(c)
    }
    fn revert(&self, c: &ToolCall) -> ToolResult<Value> {
        report::revert(c)
    }
}

fn session(p: &Project) -> ToolResult<&MapSession> {
    p.parts.get().map_err(|_| ToolError::new("The Map Editor is not enabled for this project."))
}

pub(super) fn frame_entity(map: &OpenMap, name: &str) -> ToolResult<(u32, String)> {
    entities(map, "")?
        .find(|e| e.entry.name().eq_ignore_ascii_case(name))
        .map(|found| (found.id, found.entry.name().to_owned()))
        .ok_or_else(|| ToolError::new(format!("{} has no object '{name}'. Use list_map_entities.", map.name())))
}

pub(super) fn view(p: &Project) -> ToolResult<u32> {
    session(p)?;
    let views = p.parts.get::<MapViews>()?;
    let index = views.active();
    views.get(index).map_err(|_| ToolError::new("The Map Editor has no open view."))?;
    Ok(index)
}

fn list_maps(c: &ToolCall) -> ToolResult<Value> {
    let filter = c.trimmed("filter").unwrap_or_default().to_lowercase();
    let loaded_only = c.flag("loadedOnly") == Some(true);
    c.read(|p| {
        let mut all=session::map_items(p,view(p)?)?;
        all.sort_by(|a,b|a.name.cmp(&b.name));
        let maps=all.into_iter().filter_map(|item| {
            let loaded=item.state==MapState::Open;
            if (loaded_only && !loaded)||(!filter.is_empty() && !item.name.to_lowercase().contains(&filter) && !item.alias.to_lowercase().contains(&filter)) {return None}
            let modified=loaded && item.open.is_some_and(|open|!open.unsaved.is_empty());
            let loading=matches!(item.state,MapState::Queued|MapState::Loading);
            Some(json!({"id":item.name,"name":(!item.alias.trim().is_empty()).then_some(item.alias),"loaded":loaded,"loading":loading.then_some(true),"modified":modified.then_some(true)}))
        }).collect::<Vec<_>>();
        Ok(json!({"count":maps.len(),"maps":maps}))
    })
}

fn map_name(text: &str) -> ToolResult<&str> {
    let id = text.trim();
    if id.is_empty() {
        return Err(ToolError::new("A map ID is required (e.g. m10_00_00_00). Use list_maps to see them."));
    }
    Ok(id)
}

fn item(p: &Project, view: u32, text: &str) -> ToolResult<session::MapItem> {
    let wanted = map_name(text)?;
    session::map_items(p, view)?
        .into_iter()
        .find(|m| m.name.eq_ignore_ascii_case(wanted))
        .ok_or_else(|| ToolError::new(format!("Map '{wanted}' not found. Use list_maps to see the IDs.")))
}

fn loading(p: &Project, v: u32) -> ToolResult<bool> {
    Ok(p.parts.get::<MapLoads>()?.pending(&p.shared).iter().any(|(_, owner, _)| *owner == v))
}

fn editable(p: &Project, v: u32) -> ToolResult<()> {
    if loading(p, v)? {
        return Err(ToolError::new(
            "A map is still loading. The Map Editor makes no edits until it finishes. Try again in a moment.",
        ));
    }
    Ok(())
}

pub(super) fn loaded<'a>(p: &'a Project, name: &str) -> ToolResult<&'a OpenMap> {
    let v = view(p)?;
    let wanted = map_name(name)?;
    if let Some(map) = session(p)?.maps().iter().find(|map| map.name().eq_ignore_ascii_case(wanted)) {
        if map.view() != v {
            return Err(ToolError::new(format!("{} is open in another Map Editor view.", map.name())));
        }
        return Ok(map);
    }
    let info = item(p, v, wanted)?;
    Err(if matches!(info.state, MapState::Queued | MapState::Loading) {
        ToolError::new(format!("{} is still loading. Try again in a moment.", info.name))
    } else {
        ToolError::new(format!("{} is not loaded. Call load_map first.", info.name))
    })
}

fn load_map(c: &ToolCall) -> ToolResult<Value> {
    let start = Instant::now();
    let (project, v, instance, name) = c.navigate(|p| {
        let v = view(p)?;
        let instance = p.parts.get::<MapViews>()?.get(v)?.instance();
        let map = item(p, v, c.text("map"))?;
        if map.view.is_some_and(|other| other != v) {
            return Err(ToolError::new(format!("{} belongs to another Map Editor view.", map.name)));
        }
        if map.state == MapState::Closed {
            session::load_map(p, v, &map.name, LoadOptions { select: false, at_once: false }).map_err(refused)?;
        }
        Ok((p.id, v, instance, map.name))
    })?;
    let mut previous = None;
    loop {
        if c.is_cancelled() {
            return Err(ToolError::new("Map load cancelled."));
        }
        let queued = c.read_at(project, |p| {
            if view(p)? != v || p.parts.get::<MapViews>()?.get(v)?.instance() != instance {
                return Err(ToolError::new("The active Map Editor view changed during the load."));
            }
            let loaded = session(p)?.find(&name).is_some_and(|map| map.view() == v);
            if loaded && !loading(p, v)? {
                return Ok(None);
            }
            let pending = p.parts.get::<MapLoads>()?.pending(&p.shared);
            let job = pending.iter().find(|(map, owner, _)| *map == name && *owner == v);
            if !loaded && job.is_none() {
                return Err(ToolError::new(format!("{name} could not be loaded. Check the Smithbox log.")));
            }
            Ok(Some(job.is_some_and(|(_, _, q)| *q)))
        })?;
        let Some(queued) = queued else {
            return Ok(json!({"map":name,"loaded":true,"seconds":start.elapsed().as_secs()}));
        };
        if start.elapsed() >= Duration::from_secs(120) {
            return Err(ToolError::new(format!("{name} is still loading after 2 minutes. Check list_maps later.")));
        }
        if previous != Some(queued) {
            let progress = if queued { format!("{name} is queued") } else { format!("Loading {name}") };
            c.progress(&progress, None);
            previous = Some(queued);
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

const KINDS: [(EntityKind, &str); 3] =
    [(EntityKind::Part, "part"), (EntityKind::Region, "region"), (EntityKind::Event, "event")];
fn kinds(text: &str) -> ToolResult<Vec<(EntityKind, &'static str)>> {
    let key = text.trim().to_ascii_lowercase();
    Ok(match key.as_str() {
        "" | "all" => KINDS.to_vec(),
        "part" | "parts" => vec![KINDS[0]],
        "region" | "regions" => vec![KINDS[1]],
        "event" | "events" => vec![KINDS[2]],
        _ => return Err(ToolError::new("kind must be 'parts', 'regions', 'events' or 'all'.")),
    })
}

struct Entity<'a> {
    id: u32,
    kind: EntityKind,
    label: &'static str,
    entry: &'a dyn MapEntry,
}

fn entities<'a>(map: &'a OpenMap, kind: &str) -> ToolResult<impl Iterator<Item = Entity<'a>> + 'a> {
    Ok(kinds(kind)?.into_iter().flat_map(move |(kind, label)| {
        map.of_kind(kind).filter_map(move |(id, e)| Some(Entity { id, kind, label, entry: e.entry()? }))
    }))
}

fn entity<'a>(map: &'a OpenMap, name: &str, kind: &str) -> ToolResult<Entity<'a>> {
    if name.trim().is_empty() {
        return Err(ToolError::new("An object name is required. Use list_map_entities to see them."));
    }
    let mut matches = entities(map, kind)?.filter(|e| e.entry.name() == name.trim());
    let found =
        matches.next().ok_or_else(|| ToolError::new(format!("{} has no object named '{name}'.", map.name())))?;
    if let Some(other) = matches.next() {
        let help = if other.kind != found.kind { "Pass kind." } else { "Choose the object in the Map Editor." };
        return Err(ToolError::new(format!("'{name}' is ambiguous. {help}")));
    }
    Ok(found)
}

fn model(map: &OpenMap, id: u32) -> Option<String> {
    match map.value(id, "ModelName").ok()? {
        Plain::String(name) => Some(name),
        _ => None,
    }
}

fn list_map_entities(c: &ToolCall) -> ToolResult<Value> {
    let offset = c.integer("offset").max(0) as usize;
    let limit = c.limit("limit", 500);
    let name = c.trimmed("nameFilter").unwrap_or_default().to_lowercase();
    let class = c.trimmed("type");
    c.read(|p|{
        let map=loaded(p,c.text("map"))?;
        let mut total=0usize;
        let mut rows=Vec::new();
        for found in entities(map,c.text("kind"))? {
            let entry=found.entry;
            if class.is_some_and(|ty|!ty.eq_ignore_ascii_case(entry.kind().name)) {continue}
            let model=model(map,found.id).filter(|s|!s.trim().is_empty());
            if !name.is_empty()&&!entry.name().to_lowercase().contains(&name)&&!model.as_ref().is_some_and(|m|m.to_lowercase().contains(&name)) {continue}
            if total>=offset&&rows.len()<limit {
                let id=map.value(found.id,"EntityID").ok().map(|v|v.to_string()).filter(|s|s!="0"&&s!="-1");
                rows.push(json!({"name":entry.name(),"kind":found.label,"type":entry.kind().name,"model":model,"entityId":id}));
            }
            total+=1;
        }
        Ok(json!({"map":map.name(),"total":total,"offset":offset,"entities":rows}))
    })
}

fn get_map_entity(c: &ToolCall) -> ToolResult<Value> {
    c.read(|p|{
        let map=loaded(p,c.text("map"))?;
        let found=entity(map,c.text("name"),c.text("kind"))?;
        Ok(json!({"map":map.name(),"name":found.entry.name(),"kind":found.label,"type":found.entry.kind().name,"fields":fields::describe(found.entry,0)}))
    })
}

fn select_map_entity(c: &ToolCall) -> ToolResult<Value> {
    c.navigate(|p| {
        let map = loaded(p, c.text("map"))?;
        let found = entity(map, c.text("name"), c.text("kind"))?;
        let (v, doc, id, name, entity) =
            (map.view(), map.id(), found.id, map.name().to_owned(), found.entry.name().to_owned());
        session::select(p, v, &[id], SelectMode::Replace)?;
        let framed = ed_map::scene::frame(p, v, doc, &[id]).is_ok();
        let note = if framed {
            "Shown in the Map Editor's viewport."
        } else {
            "Selected in the Map Editor. Its viewport is not ready to frame this object."
        };
        Ok(json!({"selected":entity,"map":name,"note":note}))
    })
}
