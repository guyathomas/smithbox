use std::collections::BTreeMap;

use sb_contract::{AppError, Part, Project, Result};
use sb_maps::meta::{MapData, MapGroupEntry, MapGroupsList, MapObjectNames, ProjectList, RenamedInGroup};
use sb_project::project_model::ProjectModel;
use sb_project::vfs::{ProjectFiles, VfsPath};
use sb_settings::Localization;

use crate::page::emit_to_all;

/// A change to what the project keeps about the objects of a map, beside the map. Doing it gives its opposite.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum ListChange {
    /// The community name for an object of this name. Empty for none.
    CommunityName {
        object: String,
        name: String,
    },
    /// The names of objects in the groups that the user made, all of a step at once.
    NamesInGroups(Vec<RenamedInGroup>),
    /// A new group for the user.
    AddGroup(MapGroupEntry),
    RemoveGroup {
        guid: String,
    },
}

/// The changes to the lists that aren't written yet. An action can't write files, so they are written with the map they
/// are of, and are taken back when it is closed without saving.
///
/// The C# writes them right away, so that a map that isn't saved then has names for objects it doesn't know.
#[derive(Debug, Default)]
pub struct ChangedLists {
    /// What takes them back, by map, the last one at the end.
    opposites: BTreeMap<String, Vec<ListChange>>,
}

impl Part for ChangedLists {}

/// The files that are written with a map.
#[derive(Debug, Clone, PartialEq)]
pub struct UnsavedLists {
    pub object_names: Option<MapObjectNames>,
    pub groups: Option<MapGroupsList>,
    map: String,
    /// How many of the changes are in them.
    count: usize,
}

impl ListChange {
    fn is_of_groups(&self) -> bool {
        !matches!(self, Self::CommunityName { .. })
    }

    /// Does it and notes it as unsaved. The lists of a project can still be loading. A name in them is nothing that a
    /// step could fail for, a new group is.
    pub(super) fn run(self, project: &mut Project, map: &str) -> Result<Self> {
        let data = match project.parts.get_mut::<MapData>() {
            Ok(data) => data,
            Err(error) if matches!(self, Self::AddGroup(_) | Self::RemoveGroup { .. }) => return Err(error),
            Err(_) => return Ok(self),
        };
        let opposite = self.apply(data, map);
        let changed = project.parts.get_or_default::<ChangedLists>();
        changed.opposites.entry(map.to_owned()).or_default().push(opposite.clone());
        Ok(opposite)
    }

    fn apply(self, data: &mut MapData, map: &str) -> Self {
        match self {
            Self::CommunityName { object, name } => {
                let old = data.object_names.get(map, &object).unwrap_or_default().to_owned();
                data.object_names.set(map, &object, &name);
                Self::CommunityName { object, name: old }
            }
            of_groups => of_groups.apply_to_groups(&mut data.groups, map),
        }
    }

    fn apply_to_groups(self, groups: &mut MapGroupsList, map: &str) -> Self {
        match self {
            Self::CommunityName { .. } => self,
            Self::NamesInGroups(names) => Self::NamesInGroups(groups.rename(map, names)),
            Self::AddGroup(group) => {
                let guid = group.guid.clone();
                groups.add(map, group);
                Self::RemoveGroup { guid }
            }
            Self::RemoveGroup { guid } => match groups.remove(map, &guid) {
                Some(group) => Self::AddGroup(group),
                // The user deleted it since
                None => Self::RemoveGroup { guid },
            },
        }
    }
}

impl ChangedLists {
    /// What has to be written with a map, as it is now. The groups of all maps are in one file: those of the others are
    /// in it as they were when they were saved.
    pub fn unsaved(project: &Project, map: &str) -> Option<UnsavedLists> {
        let changed = &project.parts.get::<Self>().ok()?.opposites;
        let of_map = changed.get(map).filter(|changes| !changes.is_empty())?;
        let data = project.parts.get::<MapData>().ok()?;
        let has_names = of_map.iter().any(|change| !change.is_of_groups());
        let groups = of_map.iter().any(ListChange::is_of_groups).then(|| {
            let mut groups = data.groups.clone();
            for (other, changes) in changed.iter().filter(|(other, _)| *other != map) {
                for change in changes.iter().rev() {
                    change.clone().apply_to_groups(&mut groups, other);
                }
            }
            groups
        });
        Some(UnsavedLists {
            object_names: data.object_names.of(map).filter(|_| has_names).cloned(),
            groups,
            map: map.to_owned(),
            count: of_map.len(),
        })
    }

    /// Before a map is closed: takes back what isn't saved.
    pub fn take_back(project: &mut Project, map: &str) {
        let changes = project.parts.get_or_default::<Self>().opposites.remove(map).unwrap_or_default();
        let Ok(data) = project.parts.get_mut::<MapData>() else { return };
        for change in changes.into_iter().rev() {
            change.apply(data, map);
        }
    }

    /// After [`UnsavedLists::write`]. What was changed since is still unsaved.
    pub fn saved(project: &mut Project, map: &str, count: usize) {
        if let Some(changes) = project.parts.get_or_default::<Self>().opposites.get_mut(map) {
            changes.drain(..count.min(changes.len()));
        }
    }
}

/// Changes the selection groups as the user wants, and writes them. If that fails they are as before.
///
/// The file gets no names and groups of maps that aren't saved: those are written with their map.
pub fn change_groups(project: &mut Project, change: impl FnOnce(&mut MapGroupsList)) -> Result<()> {
    let old = &project.parts.get::<MapData>()?.groups;
    let mut new = old.clone();
    change(&mut new);
    if new == *old {
        return Ok(());
    }
    let mut saved = new.clone();
    if let Ok(changed) = project.parts.get::<ChangedLists>() {
        for (map, changes) in &changed.opposites {
            for change in changes.iter().rev() {
                change.clone().apply_to_groups(&mut saved, map);
            }
        }
    }
    let words = project.shared.get::<Localization>();
    saved.save(&project.parts.get::<ProjectModel>()?.files).map_err(|error| {
        let message = words.format("MAP_Data_Setup_Failed_Write_Map_Object_Selections", &[&MapGroupsList::PATH]);
        AppError { message, ..error.clone().with_details(error.message) }
    })?;
    project.parts.get_mut::<MapData>()?.groups = new;
    emit_to_all(project);
    Ok(())
}

impl UnsavedLists {
    pub fn paths(&self) -> Result<Vec<VfsPath>> {
        let names = self.object_names.as_ref().map(MapObjectNames::path);
        let groups = self.groups.as_ref().map(|_| VfsPath::new(MapGroupsList::PATH));
        names.into_iter().chain(groups).collect()
    }

    /// Writes them into the project. Don't call it while the project is locked.
    pub fn write(&self, files: &ProjectFiles) -> Result<()> {
        self.object_names.as_ref().map_or(Ok(()), |names| names.save(files))?;
        self.groups.as_ref().map_or(Ok(()), |groups| groups.save(files))
    }

    /// Notes in the project that they are written.
    pub fn on_saved(&self) -> impl FnOnce(&mut Project) + Send + 'static {
        let (map, count) = (self.map.clone(), self.count);
        move |project| ChangedLists::saved(project, &map, count)
    }
}
