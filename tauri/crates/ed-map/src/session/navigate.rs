//! Links into the Map Editor (`MapCommandQueue`).

use std::time::{Duration, Instant};

use sb_contract::list::SelectMode;
use sb_contract::{AppError, Project, Result};
use sb_maps::read::entity_id_u32;
use serde::de::value::{Error, StrDeserializer};
use serde::de::IntoDeserializer;
use serde::Deserialize;

use super::loading::{load_map, remove_dead, LoadOptions, MapLoads};
use super::selection::select;
use super::{EntityKind, MapSession, MapViews, OpenMap};
use crate::placement_rules::show_base;

/// A link isn't followed any more when its map took longer than this.
const LONGEST_WAIT: Duration = Duration::from_secs(2 * 60);

/// What a link selects once its map is open. There is one at a time: a newer link replaces it.
#[derive(Debug, Clone)]
pub(super) struct PendingLink {
    /// Where the map is loaded.
    view: u32,
    map: String,
    target: LinkTarget,
    requested: Instant,
    /// The link loaded the map. It doesn't try that twice.
    was_loaded: bool,
}

#[derive(Debug, Clone, PartialEq)]
enum LinkTarget {
    Name { name: String, kind: Option<EntityKind> },
    Id { id: u32, prefers: Prefers },
}

/// Which object a link means when several have the id.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Prefers {
    Enemy,
    Region,
    First,
}

impl LinkTarget {
    fn find(&self, map: &OpenMap) -> Option<u32> {
        let objects = || map.objects().iter().copied();
        let kind_of = |id: u32| map.entity(id).map(|entity| entity.kind()).ok();
        match self {
            Self::Name { name, kind } => {
                objects().find(|id| map.name_of(*id) == *name && kind.is_none_or(|kind| kind_of(*id) == Some(kind)))
            }
            Self::Id { id: wanted, prefers } => {
                let has_id = |id: &u32| map.fields(*id).is_some_and(|object| entity_id_u32(object) == *wanted);
                let found: Vec<_> = objects().filter(has_id).collect();
                let is_preferred = |id: &&u32| match prefers {
                    Prefers::Enemy => is_enemy(map, **id),
                    Prefers::Region => kind_of(**id) == Some(EntityKind::Region),
                    Prefers::First => true,
                };
                found.iter().find(is_preferred).or(found.first()).copied()
            }
        }
    }
}

impl std::fmt::Display for LinkTarget {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Self::Name { name, .. } => write!(f, "\"{name}\""),
            Self::Id { id, .. } => write!(f, "entity ID {id}"),
        }
    }
}

/// An enemy part, also one that the map has switched off.
fn is_enemy(map: &OpenMap, id: u32) -> bool {
    let entry = map.entity(id).ok().filter(|entity| entity.kind() == EntityKind::Part).and_then(|e| e.entry());
    entry.is_some_and(|entry| matches!(entry.kind().name, "Enemy" | "DummyEnemy"))
}

/// Links that only need the maps: `load/{map}`, `select/{map}[/{name}[/{kind}]]`,
/// `idselect/{enemy|region|..}/{map}/{id}`, `placebase/{base}/{map}/{region}` and `sessionpreview/{map}/{variation}`.
pub fn navigate(project: &mut Project, command: &[&str]) -> Result<()> {
    let view = project.parts.get::<MapViews>()?.active();
    match command {
        ["load"] | ["load", "", ..] => Err(AppError::invalid("The map load command needs a map ID.")),
        ["load", map, ..] => match select_root(project, map)? {
            true => Ok(()),
            false => load_map(project, view, map, LoadOptions { select: true, at_once: false }),
        },
        ["select", map] => select_root(project, map).map(drop),
        ["select", map, name, rest @ ..] => {
            // Typed links emitted by the other editors have the kind at the
            // end. Slashes before it are part of the object's display name.
            let target = match rest.last().and_then(|kind| kind_named(kind)) {
                Some(kind) => LinkTarget::Name { name: command[2..command.len() - 1].join("/"), kind: Some(kind) },
                None => LinkTarget::Name { name: (*name).to_owned(), kind: rest.first().and_then(|k| kind_named(k)) },
            };
            select_when_open(project, view, map, target)
        }
        ["propsearch", field, rest @ ..] if !field.is_empty() => {
            if rest.contains(&"selectFirstResult") {
                let value = rest.first().filter(|v| **v != "selectFirstResult").copied().unwrap_or_default();
                select_first_match(project, view, field, value)?;
            }
            Ok(())
        }
        ["idselect", rest @ ..] => {
            let target = match rest {
                [prefers, map, id, ..] => id.trim().parse().ok().filter(|id| *id != 0).map(|id| {
                    let prefers = match *prefers {
                        "enemy" => Prefers::Enemy,
                        "region" => Prefers::Region,
                        _ => Prefers::First,
                    };
                    (*map, LinkTarget::Id { id, prefers })
                }),
                _ => None,
            };
            let (map, target) = target.ok_or_else(|| {
                let command = command.join("/");
                AppError::invalid(format!(
                    "The map idselect command needs a kind, a map ID and an entity ID: {command}"
                ))
            })?;
            select_when_open(project, view, map, target)
        }
        ["placebase", base, map, region @ ..] if !region.is_empty() => {
            // The name of a region can have a slash
            show_base(project, view, base, map, &region.join("/"))
        }
        ["placebase", ..] => Err(AppError::invalid(format!(
            "The map placebase command needs a base map, an attach map and a region name: {}",
            command.join("/")
        ))),
        ["sessionpreview", map, variation, ..] if !map.is_empty() => {
            if project.parts.get::<sb_project::project_model::ProjectModel>()?.descriptor.project_type
                != sb_contract::ProjectType::NR
            {
                return Err(AppError::unsupported("Session preview is available in Nightreign"));
            }
            let variation = variation.parse::<i32>().map_err(|_| AppError::invalid("Invalid map variation"))?;
            let target = project.parts.get::<MapSession>()?.find(map).map(OpenMap::view);
            if target.is_none() {
                load_map(project, view, map, LoadOptions { select: true, at_once: false })?;
            }
            let view = target.unwrap_or(view);
            let mut info = crate::visibility::info(project, view)?;
            info.options.enabled = true;
            info.options.variations.insert(map.to_ascii_lowercase(), variation);
            crate::visibility::preview(project, view, info.instance, info.options)
        }
        ["sessionpreview", ..] => Err(AppError::invalid(format!(
            "The map sessionpreview command needs a map ID and a variation: {}",
            command.join("/")
        ))),
        _ => Err(AppError::unsupported(format!("There is no \"map/{}\"", command.join("/")))),
    }
}

fn kind_named(name: &str) -> Option<EntityKind> {
    let name: StrDeserializer<Error> = name.into_deserializer();
    EntityKind::deserialize(name).ok()
}

/// `false` when the map isn't open.
fn select_root(project: &mut Project, map: &str) -> Result<bool> {
    let Some(map) = project.parts.get::<MapSession>()?.find(map) else { return Ok(false) };
    let (view, root) = (map.view(), map.root());
    select(project, view, &[root], SelectMode::Replace)?;
    Ok(true)
}

/// Selects something now, or when nothing is loading any more. Loads the map if nothing else is loading.
fn select_when_open(project: &mut Project, view: u32, map: &str, target: LinkTarget) -> Result<()> {
    remove_dead(project)?;
    let is_open = project.parts.get::<MapSession>()?.find(map).is_some();
    let is_busy = project.parts.get::<MapLoads>()?.is_busy();
    if is_open && !is_busy {
        project.parts.get_mut::<MapLoads>()?.link = None;
        return select_in(project, map, &target);
    }
    if !is_busy {
        load_map(project, view, map, LoadOptions::default())?;
    }
    let (map, requested) = (map.to_owned(), Instant::now());
    let link = PendingLink { view, map, target, requested, was_loaded: !is_busy };
    project.parts.get_mut::<MapLoads>()?.link = Some(link);
    Ok(())
}

fn select_in(project: &mut Project, name: &str, target: &LinkTarget) -> Result<()> {
    let session = project.parts.get::<MapSession>()?;
    let not_open = || AppError::not_found(format!("Could not select {target}: map {name} is not loaded."));
    let map = session.find(name).ok_or_else(not_open)?;
    let missing = || AppError::not_found(format!("Could not find {target} in {name}."));
    let (view, object) = (map.view(), target.find(map).ok_or_else(missing)?);
    MapViews::update(project, view, |view| view.show_map(Some(name)))?;
    select(project, view, &[object], SelectMode::Replace)
}

/// Nothing is loading any more: does what the last link waits for (`UpdatePendingSelection`).
pub(super) fn follow_link(project: &mut Project) {
    let Some(link) = project.parts.get_mut::<MapLoads>().ok().and_then(|loads| loads.link.take()) else { return };
    if link.requested.elapsed() > LONGEST_WAIT {
        let PendingLink { map, target, .. } = link;
        tracing::error!("Gave up selecting {target} in {map}: the map did not finish loading.");
        return;
    }
    let is_open = project.parts.get::<MapSession>().is_ok_and(|session| session.find(&link.map).is_some());
    let result = if is_open || link.was_loaded {
        select_in(project, &link.map, &link.target)
    } else {
        // Another map was loading when the link came
        load_map(project, link.view, &link.map, LoadOptions::default()).and_then(|()| {
            let link = PendingLink { requested: Instant::now(), was_loaded: true, ..link };
            project.parts.get_mut::<MapLoads>()?.link = Some(link);
            Ok(())
        })
    };
    if let Err(error) = result {
        tracing::error!("{error}");
    }
}

/// The local search tool opens on the navigation event. A jump also works in a headless editor.
fn select_first_match(project: &mut Project, view: u32, field: &str, value: &str) -> Result<()> {
    use sb_maps::meta::MapData;
    use sb_maps::query_core::{open_sources, search, Comparison, MapAccess, Query};
    use sb_project::project_model::ProjectModel;
    use sb_settings::Settings;
    let model = project.parts.get::<ProjectModel>()?;
    let editor = super::HeldMaps::new(project.parts.get::<MapSession>()?, Some(view));
    let options = sb_maps::read::read_options(model.descriptor.project_type, &project.shared.get::<Settings>());
    let text = sb_core::app_host::text(&project.shared);
    let access = MapAccess {
        project: model,
        names: &*project.parts.get::<MapData>()?.meta,
        editor: Some(&editor),
        options: &options,
        text: &text,
    };
    let query = Query {
        field: field.to_owned(),
        value: value.to_owned(),
        comparison: Comparison::Equals,
        exact: true,
        ..Query::default()
    };
    let mut first = None;
    search(&access, &*query.filter(), &open_sources(&editor), 1, &(), &mut |found| first = found.entry.id)?;
    if let Some(id) = first {
        select(project, view, &[id], SelectMode::Replace)?;
    }
    Ok(())
}
