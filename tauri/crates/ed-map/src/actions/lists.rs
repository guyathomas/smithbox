use std::collections::BTreeMap;
use std::sync::{Arc, Weak};

use sb_contract::{AppError, Part, Project, Result};
use sb_edit::{Edit, PendingFile};
use sb_maps::meta::{MapData, MapGroupEntry, MapGroupsList, MapObjectNames, ProjectList, RenamedInGroup};
use sb_project::vfs::{ProjectFiles, VfsPath};
use sb_settings::Localization;

use crate::session::MapSession;

/// A change to what the project keeps about the objects of a map, beside the map. Doing it gives its opposite.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum ListChange {
    /// The community name for an object of this name. Empty for none.
    CommunityName {
        object: String,
        name: String,
        /// A separate edit after a pending rename. A rename itself already touches the document.
        owner: Option<u32>,
    },
    /// These entries had no community name to move, but their new keys are not on disk yet.
    RenamedWithoutAlias(Vec<u32>),
    /// The names of objects in the groups that the user made, all of a step at once.
    NamesInGroups(Vec<RenamedInGroup>),
    /// A new group for the user.
    AddGroup(MapGroupEntry),
    /// Members, labels and ordering. Keeps unknown JSON fields through edits and undo.
    SetGroups(Vec<MapGroupEntry>),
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
    /// A move can add IDs or overwrite duplicates. Keep the exact file until those moves are saved.
    saved_names: BTreeMap<String, MapObjectNames>,
    /// Only one save runs at a time. Dropping its callback on failure also releases the key.
    writing: Weak<WritingName>,
}

#[derive(Debug)]
struct WritingName {
    map: String,
    key: String,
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
        !matches!(self, Self::CommunityName { .. } | Self::RenamedWithoutAlias(_))
    }

    /// Does it and notes it as unsaved. The lists of a project can still be loading. A name in them is nothing that a
    /// step could fail for, a new group is.
    pub(super) fn run(self, project: &mut Project, map: &str) -> Result<Self> {
        let first = matches!(self, Self::CommunityName { .. })
            && !project.parts.get_or_default::<ChangedLists>().saved_names.contains_key(map);
        let data = match project.parts.get_mut::<MapData>() {
            Ok(data) => data,
            Err(error) if matches!(self, Self::SetGroups(_) | Self::AddGroup(_) | Self::RemoveGroup { .. }) => {
                return Err(error)
            }
            Err(_) => return Ok(self),
        };
        let original = first.then(|| names_file(data.object_names.of(map), map));
        let opposite = self.apply(data, map);
        let changed = project.parts.get_or_default::<ChangedLists>();
        if let Some(file) = original {
            changed.saved_names.insert(map.to_owned(), file);
        }
        changed.opposites.entry(map.to_owned()).or_default().push(opposite.clone());
        Ok(opposite)
    }

    fn apply(self, data: &mut MapData, map: &str) -> Self {
        match self {
            Self::CommunityName { object, name, owner } => {
                let old = data.object_names.get(map, &object).unwrap_or_default().to_owned();
                data.object_names.set(map, &object, &name);
                Self::CommunityName { object, name: old, owner }
            }
            of_groups => of_groups.apply_to_groups(&mut data.groups, map),
        }
    }

    fn apply_to_groups(self, groups: &mut MapGroupsList, map: &str) -> Self {
        match self {
            Self::CommunityName { .. } | Self::RenamedWithoutAlias(_) => self,
            Self::NamesInGroups(names) => Self::NamesInGroups(groups.rename(map, names)),
            Self::SetGroups(new) => {
                let file = groups
                    .maps
                    .entry(map.to_owned())
                    .or_insert_with(|| sb_maps::meta::MapGroups { map: map.to_owned(), ..Default::default() });
                Self::SetGroups(std::mem::replace(&mut file.groups, new))
            }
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

fn names_file(file: Option<&MapObjectNames>, map: &str) -> MapObjectNames {
    file.cloned().unwrap_or_else(|| MapObjectNames { name: map.to_owned(), ..MapObjectNames::default() })
}

impl ChangedLists {
    /// An immediate update must not put moves belonging to an unsaved MSB into the per-map JSON.
    /// Editing a moved name instead joins that map's history, as its new key is not yet on disk.
    pub(crate) fn set_community_name(project: &mut Project, id: u32, name: String) -> Result<Option<PendingFile>> {
        let map = project.parts.get::<MapSession>()?.map_of(id)?;
        let key = map.name_of(id).into_owned();
        if key.is_empty() || map.entity(id)?.entry().is_none() {
            return Err(AppError::invalid("Only named map entries have community names"));
        }
        let view = map.view();
        let map = map.name().to_owned();
        let names = &project.parts.get::<MapData>()?.object_names;
        if names.get(&map, &key).unwrap_or_default() == name {
            return Ok(None);
        }
        let pending = project.parts.get::<Self>().ok();
        let mut changes = pending.and_then(|lists| lists.opposites.get(&map)).into_iter().flatten();
        if changes.any(|change| match change {
            ListChange::CommunityName { object, .. } => object == &key,
            ListChange::RenamedWithoutAlias(objects) => objects.contains(&id),
            _ => false,
        }) {
            let change = ListChange::CommunityName { object: key, name, owner: Some(id) };
            let title = project.shared.get::<Localization>().get("MAP_Props_Community").to_owned();
            let changes = vec![super::step::Change::List { map, change }];
            if let Some(step) = super::MapStep::new(view, changes, title) {
                step.run(project)?;
                crate::page::tell_all(project);
            }
            return Ok(None);
        }

        let previous = pending.and_then(|lists| lists.saved_names.get(&map)).or_else(|| names.of(&map));
        let mut file = names_file(previous, &map);
        file.set(&key, &name);
        let pending = PendingFile::new(&map, Vec::new(), vec![file.path()?], move |files| file.save(files.files()));
        let writing = Arc::new(WritingName { map, key });
        project.parts.get_or_default::<Self>().writing = Arc::downgrade(&writing);
        Ok(Some(pending.on_saved(move |project| {
            // Other objects may have been renamed during the write. Update only this one.
            if let Some(saved) = project.parts.get_or_default::<Self>().saved_names.get_mut(&writing.map) {
                saved.set(&writing.key, &name);
            }
            if let Ok(data) = project.parts.get_mut::<MapData>() {
                data.object_names.set(&writing.map, &writing.key, &name);
                crate::page::tell_all(project);
            }
        })))
    }

    /// Prevent a name from moving out from under its own write. Other edits can proceed.
    pub(super) fn check_rename(project: &Project, id: u32, new: &str) -> Result<()> {
        let Some(writing) = project.parts.get::<Self>().ok().and_then(|lists| lists.writing.upgrade()) else {
            return Ok(());
        };
        let map = project.parts.get::<MapSession>()?.map_of(id)?;
        if writing.map == map.name() && (writing.key == new || map.name_of(id) == writing.key) {
            return Err(AppError::conflict("The community name is being saved. Try the rename again."));
        }
        Ok(())
    }

    /// What has to be written with a map, as it is now. The groups of all maps are in one file: those of the others are
    /// in it as they were when they were saved.
    pub fn unsaved(project: &Project, map: &str) -> Option<UnsavedLists> {
        Self::for_save(project, map).filter(|lists| lists.object_names.is_some() || lists.groups.is_some())
    }

    /// A save also retires the record of renamed keys without aliases, even if no JSON is due.
    pub(crate) fn for_save(project: &Project, map: &str) -> Option<UnsavedLists> {
        let changed = &project.parts.get::<Self>().ok()?.opposites;
        let of_map = changed.get(map).filter(|changes| !changes.is_empty())?;
        let data = project.parts.get::<MapData>().ok()?;
        let has_names = of_map.iter().any(|change| matches!(change, ListChange::CommunityName { .. }));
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
        let lists = project.parts.get_or_default::<Self>();
        let changes = lists.opposites.remove(map).unwrap_or_default();
        let saved = lists.saved_names.remove(map);
        let Ok(data) = project.parts.get_mut::<MapData>() else { return };
        if let Some(file) = saved {
            data.object_names.restore(file);
        }
        for change in changes.into_iter().rev() {
            change.apply_to_groups(&mut data.groups, map);
        }
    }

    /// After [`UnsavedLists::write`]. What was changed since is still unsaved.
    pub fn saved(project: &mut Project, map: &str, count: usize) {
        let lists = project.parts.get_or_default::<Self>();
        if let Some(changes) = lists.opposites.get_mut(map) {
            changes.drain(..count.min(changes.len()));
            if !changes.iter().any(|change| matches!(change, ListChange::CommunityName { .. })) {
                lists.saved_names.remove(map);
            }
        }
    }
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

    /// Each prepared snapshot rolls back the other maps' unsaved groups. Once a map in
    /// this save succeeds, carry its groups forward into every later write to the same file.
    pub(crate) fn write_in_batch(mut self, files: &ProjectFiles, written: &mut Option<MapGroupsList>) -> Result<()> {
        if let (Some(next), Some(previous)) = (&mut self.groups, written.as_ref()) {
            let current = next.maps.shift_remove(&self.map);
            next.clone_from(previous);
            if let Some(current) = current {
                next.maps.insert(self.map.clone(), current);
            } else {
                next.maps.shift_remove(&self.map);
            }
        }
        self.write(files)?;
        if let Some(groups) = self.groups {
            *written = Some(groups);
        }
        Ok(())
    }

    /// Notes in the project that they are written.
    pub fn on_saved(&self) -> impl FnOnce(&mut Project) + Send + 'static {
        let (map, count) = (self.map.clone(), self.count);
        let names = self.object_names.clone();
        move |project| {
            ChangedLists::saved(project, &map, count);
            // If a later rename is pending, discarding it must return to the snapshot just written.
            let previous = project.parts.get_or_default::<ChangedLists>().saved_names.get_mut(&map);
            if let (Some(previous), Some(names)) = (previous, names) {
                *previous = names;
            }
        }
    }
}

/// Applies a tool's changes to the selection groups of one open map. Unlike the C# tool, this defers
/// writing the groups until the map is saved, so changes and object renames undo and save together.
pub fn change_groups(project: &mut Project, change: impl FnOnce(&mut MapGroupsList)) -> Result<()> {
    project.take_back()?;
    let before = &project.parts.get::<MapData>()?.groups;
    let mut after = before.clone();
    change(&mut after);
    if *before == after {
        return Ok(());
    }

    let invalid = || AppError::invalid("Change the selection groups of one open map at a time");
    let map = project
        .parts
        .get::<MapSession>()?
        .maps()
        .iter()
        .find(|map| before.of(map.name()) != after.of(map.name()))
        .ok_or_else(invalid)?;
    // A SetGroups step can only represent the entries of this map. Reject other changes atomically.
    let entry = after.maps.get_mut(map.name()).ok_or_else(invalid)?;
    let groups = std::mem::take(&mut entry.groups);
    if let Some(old) = before.maps.get(map.name()) {
        entry.groups.clone_from(&old.groups);
    } else if entry.map == map.name() && entry.unknown.is_empty() {
        after.maps.shift_remove(map.name());
    }
    if after != *before {
        return Err(invalid());
    }

    let title = project.shared.get::<Localization>().get("MAP_Select_Groups").to_owned();
    if let Some(step) = replace_selection_groups(project, map, groups, title, None)? {
        step.run(project)?;
        crate::page::tell_all(project);
    }
    Ok(())
}

/// A change of one map's selection groups independent of any MSB edit. Group membership follows
/// names, so it shares the history of renaming objects. The map save writes the changed list.
pub fn replace_selection_groups(
    project: &Project,
    map: &crate::session::OpenMap,
    groups: Vec<MapGroupEntry>,
    title: String,
    with: Option<super::MapStep>,
) -> Result<Option<super::MapStep>> {
    if project.parts.get::<MapData>()?.groups.of(map.name()) == groups.as_slice() {
        return Ok(None);
    }
    let change = super::step::Change::List { map: map.name().to_owned(), change: ListChange::SetGroups(groups) };
    Ok(match with {
        Some(step) if step.history() == crate::session::history(map.view()) => Some(step.with_more([change])),
        Some(_) => return Err(sb_contract::AppError::invalid("Wrong selection group history")),
        None => super::MapStep::new(map.view(), vec![change], title),
    })
}
