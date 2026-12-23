use std::collections::BTreeMap;

use sb_contract::{Part, Project, Result};
use sb_maps::meta::{MapData, MapGroupsList, MapObjectNames, ProjectList};
use sb_project::vfs::ProjectFiles;

/// The lists of the project that a rename changed. They are changed in memory only, also when it is undone, because an
/// action can't write files. Whoever saves the maps writes them too: [`take`](Self::take) them, then
/// [`save`](UnsavedLists::save).
///
/// The C# writes them right away, so that a map that isn't saved then has names for objects it doesn't know.
#[derive(Debug, Clone, Default)]
pub struct ChangedLists {
    /// One of the names that changed, by map.
    pub(super) object_names: BTreeMap<String, String>,
    pub(super) groups: bool,
}

impl Part for ChangedLists {}

/// The files to write.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct UnsavedLists {
    pub object_names: Vec<MapObjectNames>,
    pub groups: Option<MapGroupsList>,
}

impl ChangedLists {
    /// Takes what was changed since the last time.
    pub fn take(project: &mut Project) -> UnsavedLists {
        let changed = std::mem::take(project.parts.get_or_default::<Self>());
        let Ok(data) = project.parts.get_mut::<MapData>() else { return UnsavedLists::default() };
        // The list gives its file only with a change, so the name is set to what it is
        let file = |(map, object): (String, String)| {
            let name = data.object_names.get(&map, &object).unwrap_or_default().to_owned();
            data.object_names.set(&map, &object, &name).clone()
        };
        let object_names = changed.object_names.into_iter().map(file).collect();
        UnsavedLists { object_names, groups: changed.groups.then(|| data.groups.clone()) }
    }
}

impl UnsavedLists {
    /// Writes them into the project. Don't call it while the project is locked.
    pub fn save(&self, files: &ProjectFiles) -> Result<()> {
        for names in &self.object_names {
            names.save(files)?;
        }
        self.groups.as_ref().map_or(Ok(()), |groups| groups.save(files))
    }
}
