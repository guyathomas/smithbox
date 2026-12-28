//! `Map Object Names/<map>.json`: what people call the objects of a map, where the game's own name says little.

use std::collections::HashMap;
use std::path::Path;

use sb_contract::Result;
use sb_project::vfs::{ProjectFiles, VfsPath};
use sb_settings::json::Encoder;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::files::{read_json, write_json, Loader};

const PROJECT_FOLDER: &str = "/.smithbox/Project/Map Object Names";
const READ_FAILED: &str = "MAP_Data_Setup_Map_Object_Name_Lists_FAIL";

/// The names of all maps (`MapObjectNameLists`).
#[derive(Debug, Clone, Default)]
pub struct ObjectNames {
    maps: HashMap<String, NamesOfMap>,
}

#[derive(Debug, Clone)]
struct NamesOfMap {
    file: MapObjectNames,
    /// The last entry of each object, which is the one that counts.
    last: HashMap<String, usize>,
}

/// The file of a map (`MapObjectNameMapEntry`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct MapObjectNames {
    /// The map.
    pub name: String,
    pub entries: Vec<MapObjectName>,
    /// Members of a newer version, written back at the end.
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct MapObjectName {
    /// The name of the object in the map. Parts, regions and events with the same name share it.
    #[serde(rename = "ID")]
    pub id: String,
    pub name: String,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

impl ObjectNames {
    /// Those of the project if it has any, else those that come with the program: naming one object in a project hides
    /// the program's names for all other maps, as in C#.
    pub(super) fn load(loader: &mut Loader, app_folder: &Path, project: &ProjectFiles) -> Self {
        let mut files = loader.project_files(READ_FAILED, project, PROJECT_FOLDER, ".json");
        if files.is_empty() {
            files = loader.app_files(READ_FAILED, app_folder, ".json");
        }
        let parsed = loader.parse(READ_FAILED, files, read_json::<MapObjectNames>);
        let mut maps = HashMap::new();
        for (name, mut file) in parsed {
            // C# skips the file then, and the next change to a name of that map replaces it
            if file.name.is_empty() {
                file.name.clone_from(&name);
            }
            // C# takes the first of two files for a map. When that has another name, changes are lost, because they are
            // written to the one named after the map
            if name == file.name || !maps.contains_key(&file.name) {
                maps.insert(file.name.clone(), NamesOfMap::new(file));
            }
        }
        Self { maps }
    }

    /// The name of an object, if it has one.
    pub fn get(&self, map: &str, object: &str) -> Option<&str> {
        let names = self.maps.get(map)?;
        let entry = names.file.entries.get(*names.last.get(object)?)?;
        Some(entry.name.as_str()).filter(|name| !name.is_empty())
    }

    /// The file of a map, if it has names.
    pub fn of(&self, map: &str) -> Option<&MapObjectNames> {
        self.maps.get(map).map(|names| &names.file)
    }

    /// Restore one map's saved list and rebuild its index, preserving duplicate IDs and unknown fields.
    pub fn restore(&mut self, file: MapObjectNames) {
        self.maps.insert(file.name.clone(), NamesOfMap::new(file));
    }

    /// Changes the name of an object; an empty one removes it. Gives the file of the map, to be
    /// [saved](MapObjectNames::save).
    pub fn set(&mut self, map: &str, object: &str, name: &str) -> &MapObjectNames {
        let new = || NamesOfMap::new(MapObjectNames { name: map.to_owned(), ..MapObjectNames::default() });
        let names = self.maps.entry(map.to_owned()).or_insert_with(new);
        if names.last.contains_key(object) {
            names.file.set(object, name);
        } else {
            names.last.insert(object.to_owned(), names.file.entries.len());
            names.file.append(object, name);
        }
        &names.file
    }

    /// After an object was renamed in the map: its name goes with it. Gives the file to be saved if anything changed.
    pub fn rename_object(&mut self, map: &str, old: &str, new: &str) -> Option<&MapObjectNames> {
        if old.is_empty() || old == new {
            return None;
        }
        let name = self.get(map, old)?.to_owned();
        self.set(map, new, &name);
        Some(self.set(map, old, ""))
    }
}

impl NamesOfMap {
    fn new(file: MapObjectNames) -> Self {
        let last = file.entries.iter().enumerate().map(|(index, entry)| (entry.id.clone(), index)).collect();
        Self { file, last }
    }
}

impl MapObjectNames {
    /// Update every entry with this ID, or append one when the object has no name yet.
    pub fn set(&mut self, object: &str, name: &str) {
        let mut found = false;
        for entry in self.entries.iter_mut().filter(|entry| entry.id == object) {
            name.clone_into(&mut entry.name);
            found = true;
        }
        if !found {
            self.append(object, name);
        }
    }

    fn append(&mut self, object: &str, name: &str) {
        let (id, name) = (object.to_owned(), name.to_owned());
        self.entries.push(MapObjectName { id, name, unknown: Map::new() });
    }

    /// The file in the project.
    pub fn path(&self) -> Result<VfsPath> {
        VfsPath::new(&format!("{PROJECT_FOLDER}/{}.json", self.name))
    }

    /// Writes the file into the project. Don't call it while the project is locked.
    pub fn save(&self, files: &ProjectFiles) -> Result<()> {
        write_json(files, self.path()?.as_str(), self, Encoder::Relaxed)
    }
}
