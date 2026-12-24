//! Lists that a project keeps in `.smithbox/MSB`, one file each.

use std::collections::HashMap;

use indexmap::{IndexMap, IndexSet};
use sb_contract::Result;
use sb_io::encoding::to_lower_invariant;
use sb_project::vfs::{ProjectFiles, Text, VfsPath, Warning};
use sb_settings::json::Encoder;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{Map, Value};

use super::files::{read_json, write_json, Loader};

/// A list with a file of its own. Don't call these while the project is locked: they read and write the file.
pub trait ProjectList: Serialize + DeserializeOwned + Default {
    const PATH: &'static str;
    /// The localization key of the message when the file can't be read.
    const READ_FAILED: &'static str;

    /// Empty when the project doesn't have the file yet, or it can't be read, which is a warning. C# writes an empty
    /// file then, this only on the first change.
    fn load(files: &ProjectFiles, text: &Text) -> (Self, Vec<Warning>) {
        let mut loader = Loader::new(text);
        let data = VfsPath::new(Self::PATH).and_then(|path| files.project().try_read(&path));
        let list = data.and_then(|data| data.map_or(Ok(None), |data| read_json(&data)));
        let list = list.unwrap_or_else(|error| {
            loader.warn(Self::READ_FAILED, Self::PATH, error);
            None
        });
        (list.unwrap_or_default(), loader.warnings)
    }

    fn save(&self, files: &ProjectFiles) -> Result<()> {
        write_json(files, Self::PATH, self, Encoder::Default)
    }
}

/// The selection groups: sets of objects of a map, by map (`MapGroupsList`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct MapGroupsList {
    #[serde(rename = "List")]
    pub maps: IndexMap<String, MapGroups>,
    /// Members of a newer version, written back at the end.
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct MapGroups {
    #[serde(rename = "MapID")]
    pub map: String,
    pub groups: Vec<MapGroupEntry>,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct MapGroupEntry {
    #[serde(rename = "GUID")]
    pub guid: String,
    pub name: String,
    /// The names of the objects.
    pub objects: Vec<String>,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

/// The place of an object in a group, and the names it has there before and after a rename.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenamedInGroup {
    pub guid: String,
    pub index: usize,
    pub old: String,
    pub new: String,
}

impl ProjectList for MapGroupsList {
    const PATH: &'static str = "/.smithbox/MSB/Map Groups.json";
    const READ_FAILED: &'static str = "MAP_Data_Setup_Failed_Read_Map_Groups";
}

impl MapGroupsList {
    pub fn of(&self, map: &str) -> &[MapGroupEntry] {
        self.maps.get(map).map_or(&[], |map| &map.groups)
    }

    pub fn add(&mut self, map: &str, group: MapGroupEntry) {
        let new = || MapGroups { map: map.to_owned(), ..MapGroups::default() };
        self.maps.entry(map.to_owned()).or_insert_with(new).groups.push(group);
    }

    pub fn remove(&mut self, map: &str, guid: &str) -> Option<MapGroupEntry> {
        let groups = &mut self.maps.get_mut(map)?.groups;
        let index = groups.iter().position(|group| group.guid == guid)?;
        Some(groups.remove(index))
    }

    /// The places in the groups of a map that get other names when its objects do. `names` has the new name of each by
    /// its old one, for all that are renamed at once: they can trade names. [`rename`](Self::rename) does it.
    ///
    /// This differs from the C#, which takes one object after the other, so that two that trade names lose their groups.
    /// It also changes only the first group with a name, which can be one of another map, and puts the new name at the
    /// end, so that an undo doesn't bring back the old order.
    pub fn renamed(&self, map: &str, names: &HashMap<String, String>) -> Vec<RenamedInGroup> {
        let mut renamed = Vec::new();
        for group in self.of(map) {
            for (index, old) in group.objects.iter().enumerate() {
                if let Some(new) = names.get(old).filter(|new| *new != old) {
                    let (guid, old, new) = (group.guid.clone(), old.clone(), new.clone());
                    renamed.push(RenamedInGroup { guid, index, old, new });
                }
            }
        }
        renamed
    }

    /// Puts new names in the places of the old ones, and gives what puts those back. A name that was in a group before
    /// isn't touched by either. Places that are gone, because the user changed a group since, are left out.
    pub fn rename(&mut self, map: &str, names: Vec<RenamedInGroup>) -> Vec<RenamedInGroup> {
        let Some(map) = self.maps.get_mut(map) else { return Vec::new() };
        // All are looked up first, or an object would be taken for one that just got its name
        let places: Vec<_> = names.iter().map(|name| map.place_of(name)).collect();
        let mut back = Vec::with_capacity(names.len());
        for (RenamedInGroup { guid, old, new, .. }, place) in names.into_iter().zip(places) {
            let Some((group, index)) = place else { continue };
            if let Some(object) = map.groups.get_mut(group).and_then(|group| group.objects.get_mut(index)) {
                object.clone_from(&new);
                back.push(RenamedInGroup { guid, index, old: new, new: old });
            }
        }
        back
    }
}

impl MapGroups {
    /// The indices of the group and of the object in it, which can have moved.
    fn place_of(&self, name: &RenamedInGroup) -> Option<(usize, usize)> {
        let mut same = self.groups.iter().enumerate().filter(|(_, group)| group.guid == name.guid);
        let unmoved = same.clone().find(|(_, group)| group.objects.get(name.index) == Some(&name.old));
        let place = |(at, group): (usize, &MapGroupEntry)| {
            Some((at, group.objects.iter().position(|object| *object == name.old)?))
        };
        unmoved.map(|(at, _)| (at, name.index)).or_else(|| same.find_map(place))
    }
}

/// Which display groups are shown, under names the user gave (`DisplayGroupPresetList`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct DisplayGroupPresetList {
    pub presets: Vec<DisplayGroupPreset>,
    /// The name of the preset that was applied or saved last. Can be empty.
    pub last_used: String,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct DisplayGroupPreset {
    pub name: String,
    /// A bit for each group: four numbers up to Dark Souls II, eight later.
    pub groups: Vec<u32>,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

impl ProjectList for DisplayGroupPresetList {
    const PATH: &'static str = "/.smithbox/MSB/Display Groups.json";
    const READ_FAILED: &'static str = "MAP_DisplayGroups_Presets_Read_Failed";
}

/// Names of presets don't differ by case.
impl DisplayGroupPresetList {
    fn position(&self, name: &str) -> Option<usize> {
        let name = to_lower_invariant(name);
        self.presets.iter().position(|preset| to_lower_invariant(&preset.name) == name)
    }

    pub fn find(&self, name: &str) -> Option<&DisplayGroupPreset> {
        self.presets.get(self.position(name)?)
    }

    /// Adds a preset or replaces the groups of the one with this name, and makes it the last one used.
    pub fn store(&mut self, name: &str, groups: Vec<u32>) {
        let index = self.position(name).unwrap_or_else(|| {
            self.presets.push(DisplayGroupPreset { name: name.to_owned(), ..DisplayGroupPreset::default() });
            self.presets.len() - 1
        });
        if let Some(preset) = self.presets.get_mut(index) {
            preset.groups = groups;
            self.last_used.clone_from(&preset.name);
        }
    }

    pub fn remove(&mut self, name: &str) -> Option<DisplayGroupPreset> {
        let preset = self.presets.remove(self.position(name)?);
        if to_lower_invariant(&self.last_used) == to_lower_invariant(name) {
            self.last_used.clear();
        }
        Some(preset)
    }
}

/// The maps at the top of the list of maps (`PinnedMapList`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct PinnedMapList {
    /// The order doesn't matter: the file has them by name.
    #[serde(serialize_with = "by_name", deserialize_with = "without_empty")]
    pub maps: IndexSet<String>,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

impl ProjectList for PinnedMapList {
    const PATH: &'static str = "/.smithbox/MSB/Pinned Maps.json";
    const READ_FAILED: &'static str = "MAP_List_Pins_Read_Failed";
}

fn by_name<S: Serializer>(names: &IndexSet<String>, serializer: S) -> Result<S::Ok, S::Error> {
    let mut names: Vec<_> = names.iter().collect();
    names.sort_by(|first, second| first.encode_utf16().cmp(second.encode_utf16()));
    names.serialize(serializer)
}

fn without_empty<'de, D: Deserializer<'de>>(deserializer: D) -> Result<IndexSet<String>, D::Error> {
    let mut names = IndexSet::deserialize(deserializer)?;
    names.retain(|name: &String| !name.is_empty());
    Ok(names)
}

/// The filters for the list of maps that the user made (`MapListFilterCollection`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct MapListFilterCollection {
    pub entries: Vec<MapListFilterSet>,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct MapListFilterSet {
    /// A GUID. With anything else C# can't read the file.
    #[serde(rename = "ID")]
    pub id: String,
    pub r#type: FilterType,
    pub name: String,
    /// Regular expressions for the names of the maps.
    pub entries: Vec<String>,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

impl Default for MapListFilterSet {
    fn default() -> Self {
        Self {
            id: "00000000-0000-0000-0000-000000000000".to_owned(),
            r#type: FilterType::default(),
            name: String::new(),
            entries: Vec::new(),
            unknown: Map::new(),
        }
    }
}

/// How many of its expressions a map must match.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "i32", into = "i32")]
pub enum FilterType {
    #[default]
    All,
    Any,
    /// Of a newer version. The filter lets every map through.
    Unknown(i32),
}

impl From<i32> for FilterType {
    fn from(number: i32) -> Self {
        match number {
            0 => Self::All,
            1 => Self::Any,
            number => Self::Unknown(number),
        }
    }
}

impl From<FilterType> for i32 {
    fn from(filter: FilterType) -> Self {
        match filter {
            FilterType::All => 0,
            FilterType::Any => 1,
            FilterType::Unknown(number) => number,
        }
    }
}

impl ProjectList for MapListFilterCollection {
    const PATH: &'static str = "/.smithbox/MSB/Map List Filters.json";
    // C# has no text for this one
    const READ_FAILED: &'static str = "VFS_Read_Failed";
}
