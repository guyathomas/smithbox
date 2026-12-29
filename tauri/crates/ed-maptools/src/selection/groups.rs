//! Selection groups: sets of objects of a map, by their names, that the project keeps (`SelectionGroupsTool`).

use std::collections::HashSet;
use std::sync::Arc;

use ed_map::actions::change_groups;
use ed_map::page::set_objects_visible;
use ed_map::session::{select, OpenMap, ViewData};
use sb_contract::list::{ListContent, ListSelection, SelectMode};
use sb_contract::{AppError, ListRow, ListSource, Project, Registry, Result};
use sb_core::filter::{Candidate, Filter};
use sb_maps::meta::{MapData, MapGroupEntry};
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use ts_rs::TS;
use uuid::Uuid;

use super::refused;
use super::select::selected;
use crate::query::scope::{shown_map, OfView};

pub(super) fn register(r: &mut Registry) {
    r.list("map/groups", Arc::new(Groups));
    r.query("map/groups/state", |project, args: OfView| state(project, args.view));
    r.edit("map/groups/create", |project, args: OfView| create(project, args.view));
    r.edit("map/groups/deselect", |project, args: OfView| set_current(project, args.view, None));
    r.edit("map/groups/rename", |project, args: Rename| {
        change(project, &args.of, |group| group.name = args.name.clone())
    });
    r.edit("map/groups/delete", |project, args: OfGroup| {
        let map = map_name(project, args.view)?;
        change_groups(project, |groups| {
            groups.remove(&map, &args.group);
        })
    });
    r.edit("map/groups/change-objects", change_objects);
    r.edit("map/groups/select", |project, args: SelectGroup| {
        let objects = objects_of(project, &args.of)?;
        select(project, args.of.view, &objects, if args.add { SelectMode::Add } else { SelectMode::Replace })?;
        Ok(objects)
    });
    r.edit("map/groups/show", |project, args: ShowGroup| {
        let objects = objects_of(project, &args.of)?;
        set_objects_visible(project, args.of.view, &objects, Some(args.visible))
    });
}

/// The group that was picked in a view.
#[derive(Debug, Default)]
struct Current(Option<String>);

/// For the panel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "MapGroupsState")]
pub struct GroupsState {
    pub map: String,
    /// How many groups the map has.
    pub count: usize,
    /// Whether objects of the map are selected.
    pub has_selection: bool,
    pub group: Option<GroupInfo>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "MapGroupInfo")]
pub struct GroupInfo {
    pub id: String,
    pub name: String,
    /// The names of its objects.
    pub objects: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "OfMapGroup")]
pub struct OfGroup {
    pub view: u32,
    pub group: String,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "RenameMapGroup")]
pub struct Rename {
    #[serde(flatten)]
    #[ts(flatten)]
    pub of: OfGroup,
    pub name: String,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "ChangeMapGroup")]
pub struct ChangeObjects {
    #[serde(flatten)]
    #[ts(flatten)]
    pub of: OfGroup,
    /// Adds the selected objects, or else takes them out.
    pub add: bool,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "SelectMapGroup")]
pub struct SelectGroup {
    #[serde(flatten)]
    #[ts(flatten)]
    pub of: OfGroup,
    /// To what is selected already.
    pub add: bool,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "ShowMapGroup")]
pub struct ShowGroup {
    #[serde(flatten)]
    #[ts(flatten)]
    pub of: OfGroup,
    pub visible: bool,
}

fn map_of(project: &Project, view: u32) -> Result<&OpenMap> {
    shown_map(project, view)?.ok_or_else(|| refused(project, "MAPSEL_No_Map"))
}

fn map_name(project: &Project, view: u32) -> Result<String> {
    Ok(map_of(project, view)?.name().to_owned())
}

fn groups<'a>(project: &'a Project, map: &str) -> &'a [MapGroupEntry] {
    project.parts.get::<MapData>().map_or(&[], |data| data.groups.of(map))
}

fn group<'a>(project: &'a Project, of: &OfGroup) -> Result<&'a MapGroupEntry> {
    let map = map_of(project, of.view)?.name();
    let group = groups(project, map).iter().find(|group| group.guid == of.group);
    group.ok_or_else(|| AppError::not_found("The group is gone"))
}

/// One that was picked in another map isn't one of this.
fn current(project: &Project, view: u32) -> Result<Option<&MapGroupEntry>> {
    let picked = ViewData::get::<Current>(project, view)?.and_then(|current| current.0.as_deref());
    let (Some(picked), Some(map)) = (picked, shown_map(project, view)?) else { return Ok(None) };
    Ok(groups(project, map.name()).iter().find(|group| group.guid == picked))
}

fn set_current(project: &mut Project, view: u32, group: Option<String>) -> Result<()> {
    ViewData::get_or_default::<Current>(project, view)?.0 = group;
    ed_map::page::tell(project, view);
    Ok(())
}

/// The names of the selected objects that are in the map, each once.
fn selected_names(project: &Project, view: u32, map: &OpenMap) -> Result<Vec<String>> {
    let mut names: Vec<String> = Vec::new();
    let mut known = HashSet::new();
    for (of, object) in selected(project, view)? {
        let name = of.name_of(object);
        if of.id() == map.id() && !name.is_empty() && known.insert(name.to_string()) {
            names.push(name.into_owned());
        }
    }
    Ok(names)
}

fn state(project: &Project, view: u32) -> Result<Option<GroupsState>> {
    let Some(map) = shown_map(project, view)? else { return Ok(None) };
    Ok(Some(GroupsState {
        map: map.name().to_owned(),
        count: groups(project, map.name()).len(),
        has_selection: !selected_names(project, view, map)?.is_empty(),
        group: current(project, view)?.map(|group| GroupInfo {
            id: group.guid.clone(),
            name: group.name.clone(),
            objects: group.objects.clone(),
        }),
    }))
}

/// Of the selected objects. The new one is picked.
fn create(project: &mut Project, view: u32) -> Result<()> {
    let map = map_of(project, view)?;
    let objects = selected_names(project, view, map)?;
    if objects.is_empty() {
        return Err(refused(project, "MAPSEL_No_Selection"));
    }
    let map = map.name().to_owned();
    let guid = Uuid::new_v4().hyphenated().to_string();
    let name = "Untitled".to_owned();
    let group = MapGroupEntry { guid: guid.clone(), name, objects, ..MapGroupEntry::default() };
    change_groups(project, |groups| groups.add(&map, group))?;
    set_current(project, view, Some(guid))
}

fn change(project: &mut Project, of: &OfGroup, change: impl FnOnce(&mut MapGroupEntry)) -> Result<()> {
    group(project, of)?;
    let map = map_name(project, of.view)?;
    change_groups(project, |groups| {
        let of_map = groups.maps.get_mut(&map).map(|map| &mut map.groups).into_iter().flatten();
        if let Some(group) = of_map.into_iter().find(|group| group.guid == of.group) {
            change(group);
        }
    })
}

fn change_objects(project: &mut Project, args: ChangeObjects) -> Result<()> {
    let names = selected_names(project, args.of.view, map_of(project, args.of.view)?)?;
    change(project, &args.of, |group| {
        if args.add {
            let new = names.into_iter().filter(|name| !group.objects.contains(name)).collect::<Vec<_>>();
            group.objects.extend(new);
        } else {
            group.objects.retain(|name| !names.contains(name));
        }
    })
}

fn objects_of(project: &Project, of: &OfGroup) -> Result<Vec<u32>> {
    let map = map_of(project, of.view)?;
    let names: HashSet<&str> = group(project, of)?.objects.iter().map(String::as_str).collect();
    Ok(map.objects().iter().copied().filter(|object| names.contains(&*map.name_of(*object))).collect())
}

/// `map/groups`: the groups of the shown map. A click picks one.
struct Groups;

#[derive(Debug, Clone, Deserialize)]
struct ListArgs {
    view: u32,
    search: String,
    exact: bool,
}

impl ListArgs {
    fn groups<'a>(&self, project: &'a Project) -> Result<&'a [MapGroupEntry]> {
        Ok(shown_map(project, self.view)?.map_or(&[], |map| groups(project, map.name())))
    }
}

fn parsed(args: &Json) -> Result<ListArgs> {
    serde_json::from_value(args.clone()).map_err(|error| AppError::invalid(error.to_string()))
}

impl ListSource for Groups {
    fn build(&self, project: &Project, args: &Json) -> Result<ListContent> {
        let args = parsed(args)?;
        let filter = (!args.search.is_empty()).then(|| Filter::parse(&args.search, args.exact));
        let is_match =
            |group: &MapGroupEntry| filter.as_ref().is_none_or(|filter| filter.matches(&Candidate::new(&group.name)));
        let groups = (0..).zip(args.groups(project)?);
        Ok(ListContent {
            rows: groups.filter(|(_, group)| is_match(group)).map(|(row, _)| row).collect(),
            docs: Vec::new(),
        })
    }

    fn rows(&self, project: &Project, args: &Json, ids: &[u32]) -> Result<Vec<ListRow>> {
        let args = parsed(args)?;
        let groups = args.groups(project)?;
        let picked = current(project, args.view)?.map(|group| group.guid.as_str());
        let row = |id: &u32| match groups.get(*id as usize) {
            Some(group) => ListRow {
                selected: picked == Some(&group.guid),
                ..ListRow::new(*id, vec![group.name.clone(), group.objects.len().to_string(), group.guid.clone()])
            },
            None => ListRow::gone(*id),
        };
        Ok(ids.iter().map(row).collect())
    }

    fn select(&self, project: &mut Project, args: &Json, selection: ListSelection) -> Result<()> {
        let args = parsed(args)?;
        let row = selection.active.or(selection.ids.first().copied());
        let group = match row {
            Some(row) => args.groups(project)?.get(row as usize).map(|group| group.guid.clone()),
            None => None,
        };
        set_current(project, args.view, group)
    }
}
