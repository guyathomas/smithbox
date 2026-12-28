//! Scene-only state. Neither focus nor the Nightreign session preview alters
//! the eye icons, the saved objects or the view's edit history.
use crate::{
    placement_rules::variations::{self, Appearance, RandomAppear},
    session::{emit, MapSession, MapViews, OpenMap},
};
use sb_contract::{event::ViewChange, AppError, DocId, Part, Project, ProjectType, Result};
use sb_project::project_model::ProjectModel;
use sb_settings::Settings;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use ts_rs::TS;

#[derive(Default)]
struct State {
    focus: HashSet<DocId>,
    views: HashMap<u32, (u32, Preview)>,
}
impl Part for State {}

/// Focus is shared by the loaded map collection. A closed map no longer
/// suppresses the rest even if all of the old views have since been reused.
pub fn focus(project: &mut Project, maps: HashSet<DocId>) -> Result<()> {
    let session = project.parts.get::<MapSession>()?;
    for &id in &maps {
        session.map(id)?;
    }
    project.parts.get_or_default::<State>().focus = maps;
    for (view, _) in project.parts.get::<MapViews>()?.open_views() {
        emit(project, view, ViewChange::Filter);
    }
    Ok(())
}

pub(crate) fn closed(project: &mut Project, map: DocId) {
    if project.parts.get_mut::<State>().is_ok_and(|s| s.focus.remove(&map)) {
        if let Ok(views) = project.parts.get::<MapViews>() {
            for (id, _) in views.open_views() {
                emit(project, id, ViewChange::Filter);
            }
        }
    }
}

pub fn focused(project: &Project) -> Vec<String> {
    let (Ok(state), Ok(session)) = (project.parts.get::<State>(), project.parts.get::<MapSession>()) else {
        return Vec::new();
    };
    session.maps().iter().filter(|m| state.focus.contains(&m.id())).map(|m| m.name().to_owned()).collect()
}

#[derive(Clone, Default, PartialEq, Deserialize, Serialize, TS)]
pub struct Preview {
    pub enabled: bool,
    pub slot: Option<usize>,
    pub pattern: Option<i32>,
    pub variations: BTreeMap<String, i32>,
}

#[derive(Serialize, TS)]
pub struct Variation {
    pub value: i32,
    pub parts: usize,
    pub lots: Option<usize>,
}

#[derive(Serialize, TS)]
pub struct Summary {
    pub map: String,
    pub total: usize,
    pub absent: usize,
    pub variations: Vec<Variation>,
}

#[derive(Serialize, TS)]
pub struct PreviewInfo {
    pub instance: u32,
    pub options: Preview,
    pub random: bool,
    pub maps: Vec<Summary>,
    pub bases: Vec<String>,
    pub selection: Vec<u32>,
    pub eligible: usize,
    pub plus: bool,
}

fn options(project: &Project, view: u32, instance: u32) -> Option<&Preview> {
    let (owner, options) = project.parts.get::<State>().ok()?.views.get(&view)?;
    (instance == *owner).then_some(options)
}

#[derive(Default)]
struct Parts(Vec<(u32, Appearance)>);

impl Parts {
    fn of(map: &OpenMap) -> Self {
        Self(map.entries().filter_map(|(id, _, e)| Some((id, Appearance::of(e)?))).collect())
    }
}

pub fn info(project: &Project, view: u32) -> Result<PreviewInfo> {
    let ui = project.parts.get::<MapViews>()?.get(view)?;
    let instance = ui.instance();
    let selection = ui.objects().to_vec();
    let session = project.parts.get::<MapSession>()?;
    let mut eligible = 0;
    let mut plus = false;
    for &id in &selection {
        let map = session.map_of(id)?;
        let entity = map.entity(id)?;
        if let crate::session::EntityData::Entry(entry) = entity.data() {
            if entity.kind() == crate::session::EntityKind::Part && Appearance::of(&**entry).is_some() {
                eligible += 1;
                plus |= entry.kind().name == "Asset" && variations::allows_plus_10(map.name());
            }
        }
    }
    let sites = crate::placement_rules::pattern_sites(project)?;
    let known: HashSet<_> = sites.iter().flat_map(|s| s.iter().filter_map(|item| item.base.as_deref())).collect();
    let mut bases = Vec::new();
    let options = options(project, view, instance).cloned().unwrap_or_default();
    let table = RandomAppear::of(project);
    let lots = variations::lot_counts(project);
    let mut maps = Vec::new();
    for map in session.maps().iter().filter(|m| m.view() == view) {
        if known.contains(map.name()) {
            bases.push(map.name().to_owned());
        }
        let parts = map.derived(Parts::of);
        if parts.0.is_empty() {
            continue;
        }
        let variation = options.variations.get(map.name()).copied();
        let mut counts = BTreeMap::new();
        let mut absent = 0;
        for (_, part) in &parts.0 {
            for value in part.variations(map.name()) {
                *counts.entry(value).or_default() += 1;
            }
            if options.enabled && !part.is_there(map.name(), variation, options.slot, table.as_ref()) {
                absent += 1;
            }
        }
        let base = variations::small_base_id(map.name());
        let variations = counts
            .into_iter()
            .map(|(value, parts)| Variation {
                value,
                parts,
                lots: base.zip(lots.as_ref()).map(|(base, lots)| lots.get(&(base, value)).copied().unwrap_or_default()),
            })
            .collect();
        maps.push(Summary { map: map.name().to_owned(), total: parts.0.len(), absent, variations });
    }
    Ok(PreviewInfo { instance, options, random: table.is_some(), maps, bases, selection, eligible, plus })
}

pub fn preview(project: &mut Project, view: u32, instance: u32, options: Preview) -> Result<()> {
    if project.parts.get::<MapViews>()?.get(view)?.instance() != instance {
        return Err(AppError::conflict("The map view is closed"));
    }
    if project.parts.get::<ProjectModel>()?.descriptor.project_type != ProjectType::NR {
        return Err(AppError::unsupported("Session preview is available in Nightreign"));
    }
    if options.slot.is_some_and(|n| n >= variations::SLOTS) {
        return Err(AppError::invalid("The random appearance slot must be between 0 and 99"));
    }
    project.parts.get_or_default::<State>().views.insert(view, (instance, options));
    emit(project, view, ViewChange::Filter);
    Ok(())
}

#[derive(Default)]
pub(crate) struct Mask {
    pub other_maps: HashSet<DocId>,
    pub labels: HashMap<u32, String>,
    pub ghosts: HashSet<u32>,
    pub absent: HashSet<u32>,
    pub reveal: bool,
}

pub(crate) fn mask(p: &Project, view: u32) -> Result<Mask> {
    let settings = p.shared.get::<Settings>();
    let mut mask =
        Mask { reveal: settings.map_editor.MapEditor_MapContentList_Show_Hidden_Selection, ..Default::default() };
    let Ok(state) = p.parts.get::<State>() else { return Ok(mask) };
    let session = p.parts.get::<MapSession>()?;
    let current = p.parts.get::<MapViews>()?.get(view)?;
    let controls = options(p, view, current.instance());
    if let Some(id) =
        controls.and_then(|o| o.pattern).filter(|_| settings.map_editor.MapEditor_SessionPreview_Pattern_Labels)
    {
        let loc = p.shared.get::<sb_settings::Localization>();
        for site in loaded_sites(p, view, id)? {
            let alias = if site.alias.trim().is_empty() { String::new() } else { format!(" {}", site.alias) };
            let name =
                loc.format("MAP_Pattern_Label", &[&site.base.unwrap_or_default(), &alias, &site.variation.to_string()]);
            mask.labels.insert(site.object, name);
        }
    }
    let preview = controls.filter(|o| o.enabled);
    let table = preview.and_then(|_| RandomAppear::of(p));
    for map in session.maps().iter().filter(|m| m.view() == view) {
        if !state.focus.is_empty() && !state.focus.contains(&map.id()) {
            mask.other_maps.insert(map.id());
        }
        if let Some(o) = preview {
            let variation = o.variations.get(map.name()).copied();
            for &(id, part) in &map.derived(Parts::of).0 {
                if !part.is_there(map.name(), variation, o.slot, table.as_ref()) {
                    if settings.map_editor.MapEditor_SessionPreview_Ghost {
                        mask.ghosts.insert(id);
                    } else {
                        mask.absent.insert(id);
                    }
                }
            }
        }
    }
    Ok(mask)
}

#[derive(Serialize, TS)]
pub struct LoadedSite {
    pub object: u32,
    pub map: String,
    pub region: String,
    pub base: Option<String>,
    pub alias: String,
    pub variation: i32,
    pub row: i32,
}

/// The first site for each attach entity, ordered by loaded map and region.
pub fn loaded_sites(p: &Project, view: u32, pattern: i32) -> Result<Vec<LoadedSite>> {
    use crate::{
        placement_rules::{sites_of, SitesOf},
        session::EntityKind,
    };
    let mut sites = HashMap::new();
    for site in sites_of(p, &SitesOf::Pattern(pattern))?.unwrap_or_default() {
        if site.region != 0 {
            sites.entry(site.region).or_insert(site);
        }
    }
    let mut loaded = Vec::new();
    for map in p.parts.get::<MapSession>()?.maps().iter().filter(|m| m.view() == view) {
        for (id, kind, entry) in map.entries() {
            if kind != EntityKind::Region {
                continue;
            }
            let Some(site) = sites.get(&sb_maps::read::entity_id_u32(entry)) else { continue };
            loaded.push(LoadedSite {
                object: id,
                map: map.name().to_owned(),
                region: entry.name().to_owned(),
                base: site.base.clone(),
                alias: site.base_name.clone(),
                variation: site.variation,
                row: site.row,
            });
        }
    }
    Ok(loaded)
}
