use std::collections::HashSet;

use ed_map::actions::replace_selection_groups;
use ed_map::entities::Places;
use ed_map::session::{MapSession, MapViews};
use sb_contract::{AppError, Changes, DocId, Project, ProjectType, Result};
use sb_edit::Edit;
use sb_maps::meta::{MapData, MapGroupEntry};
use sb_project::project_model::ProjectModel;
use sb_settings::Localization;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Deserialize, TS)]
pub(super) struct OfView {
    view: u32,
}

#[derive(Serialize, TS)]
pub(super) struct GroupList {
    map: DocId,
    name: String,
    game: ProjectType,
    groups: Vec<SelectionGroup>,
    selected: Vec<u32>,
}

#[derive(Serialize, TS)]
struct SelectionGroup {
    guid: String,
    name: String,
    objects: Vec<u32>,
    missing: Vec<String>,
}

pub(super) fn groups(project: &Project, args: OfView) -> Result<Option<GroupList>> {
    let view = project.parts.get::<MapViews>()?.get(args.view)?;
    let session = project.parts.get::<MapSession>()?;
    let Some(map) = view.map().and_then(|s| session.find(s)) else { return Ok(None) };
    let list = project.parts.get::<MapData>()?.groups.of(map.name());
    let places = Places::of(project, map);
    let mut names = std::collections::HashMap::<String, Vec<(usize, u32)>>::new();
    if !list.is_empty() {
        for (i, &id) in map.objects().iter().enumerate() {
            names.entry(places.name(id).into_owned()).or_default().push((i, id));
        }
    }
    let groups = list
        .iter()
        .map(|g| {
            let mut objects = Vec::new();
            let mut missing = Vec::new();
            for name in &g.objects {
                if let Some(ids) = names.get(name) {
                    objects.extend_from_slice(ids)
                } else {
                    missing.push(name.clone())
                }
            }
            objects.sort_unstable();
            objects.dedup();
            let objects = objects.into_iter().map(|(_, id)| id).collect();
            SelectionGroup { guid: g.guid.clone(), name: g.name.clone(), objects, missing }
        })
        .collect();
    let selected = view
        .objects()
        .iter()
        .copied()
        .filter(|&id| map.entity(id).is_ok() && id != map.root() && id != map.offset())
        .collect();
    let game = project.parts.get::<ProjectModel>()?.descriptor.project_type;
    Ok(Some(GroupList { map: map.id(), name: map.name().to_owned(), game, groups, selected }))
}

#[derive(Deserialize, TS)]
pub(super) struct GroupEdit {
    view: u32,
    map: DocId,
    guid: String,
    name: String,
    objects: Vec<u32>,
    action: GroupAction,
    #[serde(default)]
    clear: bool,
}
#[derive(Deserialize, TS, PartialEq, Eq)]
enum GroupAction {
    Create,
    Rename,
    Add,
    Remove,
    Delete,
    DeleteWithObjects,
}

pub(super) fn edit(project: &mut Project, args: GroupEdit) -> Result<Option<Changes>> {
    project.take_back()?;
    let map = super::of_view(project, args.view, args.map)?;
    let places = Places::of(project, map);
    let mut deletion = None;
    let mut groups = project.parts.get::<MapData>()?.groups.of(map.name()).to_vec();
    let mut objects = Vec::new();
    let mut seen = HashSet::new();
    let valid: HashSet<_> = map.objects().iter().copied().collect();
    for &id in &args.objects {
        if !valid.contains(&id) {
            return Err(AppError::invalid("Select objects in the target map"));
        }
        let name = places.name(id).into_owned();
        if !name.is_empty() && seen.insert(name.clone()) {
            objects.push(name)
        }
    }
    let name = args.name.trim();
    use GroupAction::*;
    if matches!(args.action, Create | Rename) && name.is_empty() {
        return Err(AppError::invalid("Enter a group name"));
    }
    if args.action == Create {
        groups.push(MapGroupEntry {
            guid: uuid::Uuid::new_v4().to_string(),
            name: name.to_owned(),
            objects,
            ..Default::default()
        })
    } else {
        let index =
            groups.iter().position(|g| g.guid == args.guid).ok_or_else(|| AppError::not_found("Selection group"))?;
        let group = &mut groups[index];
        match args.action {
            Create => unreachable!(),
            Rename => group.name = name.to_owned(),
            Add => {
                let mut known: HashSet<_> = group.objects.iter().cloned().collect();
                group.objects.extend(objects.into_iter().filter(|s| known.insert(s.clone())))
            }
            Remove => group.objects.retain(|s| !seen.contains(s)),
            Delete | DeleteWithObjects => {
                if args.action == DeleteWithObjects {
                    let members: HashSet<_> = group.objects.iter().map(String::as_str).collect();
                    let current: Vec<_> =
                        map.objects().iter().copied().filter(|&id| members.contains(&*places.name(id))).collect();
                    if current != args.objects {
                        return Err(AppError::invalid("The selection group changed"));
                    }
                    deletion = ed_map::actions::delete(project, &current, args.clear)?;
                }
                groups.remove(index);
            }
        }
    }
    let title = project.shared.get::<Localization>().format("MAP_Select_Groups", &[]);
    replace_selection_groups(project, map, groups, title, deletion)?.map(|step| step.run(project)).transpose()
}
