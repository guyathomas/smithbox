use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::Path;
use std::sync::Arc;

use parking_lot::Mutex;
use sb_contract::{AppError, InFile, ProjectType, Result};
use sb_io::encoding::to_lower_invariant;
use sb_settings::settings::{json, ProjectSettings};
use sb_settings::Assets;
use serde::{Deserialize, Deserializer, Serialize};
use ts_rs::TS;

use super::names::{culture_key, culture_order};
use crate::vfs::{ProjectFiles, Text, VfsPath, Warning, WriteOptions};

macro_rules! types {
    ($($type:ident $key:literal)*) => {
        /// What aliases are for: `ProjectAliasType`. The names are those of the files.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, TS)]
        pub enum AliasType {
            $($type,)*
        }

        impl AliasType {
            pub const ALL: &[Self] = &[$(Self::$type),*];

            /// The name of the file, without `.json`.
            pub fn name(self) -> &'static str {
                match self {
                    $(Self::$type => stringify!($type),)*
                }
            }

            /// The localization key of what the user sees.
            pub fn name_key(self) -> &'static str {
                match self {
                    $(Self::$type => concat!("PROJECT_Enum_ProjectAliasType_", $key),)*
                }
            }
        }
    };
}

types! {
    Assets "Assets"
    Characters "Characters"
    Cutscenes "Cutscenes"
    EventFlags "Event_Flags"
    Gparams "Gparams"
    MapPieces "Map_Pieces"
    MapNames "Map_Names"
    Movies "Movies"
    Particles "Particles"
    Parts "Parts"
    Sounds "Sounds"
    TalkScripts "Talk_Scripts"
    TimeActs "Time_Acts"
    Animations "Animations"
    Events "Events"
    EsdFiles "Esd_Files"
    EsdMachines "Esd_Machines"
}

/// The name people use for something that the game only has an id for.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct AliasEntry {
    #[serde(rename = "ID", deserialize_with = "or_default")]
    pub id: String,
    #[serde(deserialize_with = "or_default")]
    pub name: String,
    #[serde(deserialize_with = "or_default")]
    pub description: String,
    #[serde(deserialize_with = "or_default")]
    pub tags: Vec<String>,
}

pub(super) fn or_default<'de, D: Deserializer<'de>, T: Default + Deserialize<'de>>(from: D) -> Result<T, D::Error> {
    Ok(Option::deserialize(from)?.unwrap_or_default())
}

/// The aliases of a project: those of the app, with the project's own in their place. Cheap to clone.
#[derive(Clone, Default)]
pub struct Aliases(Arc<Lists>);

#[derive(Default)]
struct Lists {
    by_type: BTreeMap<AliasType, Arc<List>>,
    protected: Vec<AliasType>,
}

struct List {
    /// In the .NET order of the ids.
    entries: Vec<AliasEntry>,
    /// The first entry with an id, in lower case.
    by_id: HashMap<String, usize>,
}

/// The parts of a model that have textures of their own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextureOwner {
    Character,
    Asset,
    Object,
    Part,
}

const PROJECT_FOLDER: &str = "/.smithbox/Assets/Aliases";

impl Aliases {
    /// Reads them again, also after they were changed. Files that can't be read are warnings.
    ///
    /// Before a file of the project that isn't JSON could be written over, a copy is made as `.bak`.
    pub fn load(
        files: &ProjectFiles,
        project_type: ProjectType,
        settings: &ProjectSettings,
        text: &Text,
    ) -> (Self, Vec<Warning>) {
        Self::read(Some(files), project_type, settings, text)
    }

    /// Those of a game without a project.
    pub fn of_game(project_type: ProjectType, settings: &ProjectSettings, text: &Text) -> (Self, Vec<Warning>) {
        Self::read(None, project_type, settings, text)
    }

    fn read(
        files: Option<&ProjectFiles>,
        project_type: ProjectType,
        settings: &ProjectSettings,
        text: &Text,
    ) -> (Self, Vec<Warning>) {
        let mut warnings = Vec::new();
        let mut warn = |key, name: &str, error| {
            warnings.push(Warning { message: text(key, &[name]), error: Some(error) });
        };
        let mut by_type = BTreeMap::new();
        let mut protected = Vec::new();

        if settings.Project_Alias_Editor_Use_Base_Source {
            let folder = Assets::path("Aliases").join(project_type.folder());
            for alias_type in AliasType::ALL {
                let path = folder.join(format!("{}.json", alias_type.name()));
                match read_base(&path, *alias_type) {
                    Ok(Some(list)) => drop(by_type.insert(*alias_type, list)),
                    Ok(None) => {}
                    Err(error) => warn("PROJECT_Data_Read_Alias_FAIL", &path.display().to_string(), error),
                }
            }
        }

        if let Some(files) = files.filter(|_| settings.Project_Alias_Editor_Use_Project_Source) {
            for alias_type in AliasType::ALL {
                let name = format!("{PROJECT_FOLDER}/{}.json", alias_type.name());
                let path = VfsPath::new(&name).expect("the names are fixed");
                let data = match files.project().try_read(&path) {
                    Ok(Some(data)) => data,
                    Ok(None) => continue,
                    Err(error) => {
                        warn("PROJECT_Data_Read_Alias_FAIL", &name, error);
                        protected.push(*alias_type);
                        continue;
                    }
                };
                match parse(&data).in_file(&name) {
                    Ok(own) => {
                        let base = by_type.get(alias_type).map_or(&[][..], |list| list.entries.as_slice());
                        by_type.insert(*alias_type, Arc::new(List::new(join(own, base))));
                    }
                    Err(error) => {
                        warn("PROJECT_Data_Deseralize_Alias_FAIL", &name, error);
                        if let Err((key, error)) = keep_unreadable(files, &path, &data) {
                            warn(key, &name, error);
                            protected.push(*alias_type);
                        }
                    }
                }
            }
        }

        (Self(Arc::new(Lists { by_type, protected })), warnings)
    }

    /// The same with another list of one type, as someone edited it. The other lists are shared.
    #[must_use]
    pub fn with(&self, alias_type: AliasType, entries: Vec<AliasEntry>) -> Self {
        let mut by_type = self.0.by_type.clone();
        by_type.insert(alias_type, Arc::new(List::new(entries)));
        Self(Arc::new(Lists { by_type, protected: self.0.protected.clone() }))
    }

    /// In the order of the ids. Empty when the game has none of this type.
    pub fn list(&self, alias_type: AliasType) -> &[AliasEntry] {
        self.0.by_type.get(&alias_type).map_or(&[], |list| &list.entries)
    }

    /// The types there is a file for.
    pub fn types(&self) -> impl Iterator<Item = AliasType> + '_ {
        self.0.by_type.keys().copied()
    }

    /// The project has a file of this type that could neither be read nor copied. Writing it would lose what is in it, so don't.
    pub fn is_protected(&self, alias_type: AliasType) -> bool {
        self.0.protected.contains(&alias_type)
    }

    /// The entry with an id, in any case.
    pub fn find(&self, alias_type: AliasType, id: &str) -> Option<&AliasEntry> {
        self.position(alias_type, id).map(|at| &self.list(alias_type)[at])
    }

    fn position(&self, alias_type: AliasType, id: &str) -> Option<usize> {
        self.0.by_type.get(&alias_type)?.by_id.get(&to_lower_invariant(id)).copied()
    }

    /// `aliases.name(AliasType::Characters, "c0000")`. `None` also when the name is empty.
    pub fn name(&self, alias_type: AliasType, id: &str) -> Option<&str> {
        self.find(alias_type, id).map(|entry| entry.name.as_str()).filter(|name| !name.is_empty())
    }

    /// The tags of a map.
    pub fn map_tags(&self, map: &str) -> &[String] {
        self.find(AliasType::MapNames, map).map_or(&[], |entry| &entry.tags)
    }

    /// An animation such as `a000_003000`: as the character's own (`c0000_a000_003000`), else as that of the characters whose
    /// animations it plays, else for any character.
    pub fn animation(&self, character: Option<&str>, name: &str) -> Option<&str> {
        let sets = character.map(animation_sets).unwrap_or_default();
        let own = sets.iter().find_map(|set| self.find(AliasType::Animations, &format!("{set}_{name}")));
        let entry = own.or_else(|| self.find(AliasType::Animations, name))?;
        Some(entry.name.as_str()).filter(|name| !name.is_empty())
    }

    /// A file of graphics params: by its name, or by the map or cutscene it begins with (`m10_00`, `s10_00`).
    pub fn gparam(&self, project_type: ProjectType, file: &str) -> Option<&str> {
        let file = match project_type {
            ProjectType::DS2 | ProjectType::DS2S => file.replace("filter_", ""),
            _ => file.to_owned(),
        };
        let start: String = match file.chars().count() {
            0..6 => file.clone(),
            _ => file.chars().take(6).collect(),
        };
        let map = if start.chars().count() < 6 { start.clone() } else { start.replace('s', "m") };
        let first = [&file, &start, &map].into_iter().filter_map(|id| self.position(AliasType::Gparams, id)).min()?;
        Some(self.list(AliasType::Gparams)[first].name.as_str()).filter(|name| !name.is_empty())
    }

    /// The model that a file with textures is for: `c1000_h` is Characters `c1000`, `aet001_l` is Assets `aeg001`.
    pub fn texture_container(&self, owner: TextureOwner, file: &str) -> Option<&str> {
        let mut name = file.to_owned();
        if owner == TextureOwner::Character && file.contains("_h") {
            name = file.replace("_h", "");
        }
        if name.contains("_l") {
            name = file.replace("_l", "");
        }
        match owner {
            TextureOwner::Character => self.name(AliasType::Characters, &name),
            TextureOwner::Asset => self.name(AliasType::Assets, &name.replace("aet", "aeg")),
            TextureOwner::Object => self.name(AliasType::Assets, &name),
            TextureOwner::Part => self.name(AliasType::Parts, &name),
        }
    }
}

/// The characters whose animations a character plays, itself first: `c2041` plays those of `c2040`, then `c2000`.
pub fn animation_sets(character: &str) -> Vec<String> {
    let mut sets = vec![character.to_owned()];
    let is_id = character
        .strip_prefix(['c', 'C'])
        .is_some_and(|id| id.len() == 4 && id.bytes().all(|digit| digit.is_ascii_digit()));
    if is_id {
        for set in [format!("{}0", &character[..4]), format!("{}00", &character[..3])] {
            if !sets.contains(&set) {
                sets.push(set);
            }
        }
    }
    sets
}

impl List {
    fn new(mut entries: Vec<AliasEntry>) -> Self {
        // An edited list mostly is in order, and asking costs a fraction of making tens of thousands of keys
        if !entries.is_sorted_by(|a, b| culture_order(&a.id, &b.id).is_le()) {
            entries.sort_by_cached_key(|entry| culture_key(&entry.id));
        }
        let mut by_id = HashMap::with_capacity(entries.len());
        for (at, entry) in entries.iter().enumerate() {
            by_id.entry(to_lower_invariant(&entry.id)).or_insert(at);
        }
        Self { entries, by_id }
    }
}

/// The project's entries win over those with the same id.
fn join(own: Vec<AliasEntry>, base: &[AliasEntry]) -> Vec<AliasEntry> {
    let mut ids = HashSet::new();
    own.into_iter().chain(base.iter().cloned()).filter(|entry| ids.insert(entry.id.clone())).collect()
}

// Keep at most the source and destination versions of each bundled alias list.
// Project overrides, warnings and protection flags are always read separately.
struct Base {
    data: Vec<u8>,
    list: Arc<List>,
}

impl Base {
    fn load(cache: &Mutex<BTreeMap<AliasType, Vec<Self>>>, kind: AliasType, data: Vec<u8>) -> Result<Arc<List>> {
        if let Some(recent) = cache.lock().get_mut(&kind) {
            if let Some(at) = recent.iter().position(|old| old.data == data) {
                recent.swap(0, at);
                return Ok(recent[0].list.clone());
            }
        }
        let list = Arc::new(List::new(parse(&data)?));
        let mut cache = cache.lock();
        let recent = cache.entry(kind).or_default();
        recent.retain(|old| old.data != data);
        recent.truncate(1);
        recent.insert(0, Self { data, list: list.clone() });
        Ok(list)
    }
}

fn read_base(path: &Path, kind: AliasType) -> Result<Option<Arc<List>>> {
    static RECENT: Mutex<BTreeMap<AliasType, Vec<Base>>> = Mutex::new(BTreeMap::new());
    match fs::read(path) {
        Ok(data) => Base::load(&RECENT, kind, data).in_file(path).map(Some),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error).in_file(path),
    }
}

fn parse(data: &[u8]) -> Result<Vec<AliasEntry>> {
    let entries: Option<Vec<Option<AliasEntry>>> = json::from_str(&json::decode(data))?;
    Ok(entries.unwrap_or_default().into_iter().flatten().collect())
}

/// Saving aliases writes only those that were read, so what is in a broken file would be lost.
fn keep_unreadable(files: &ProjectFiles, path: &VfsPath, data: &[u8]) -> Result<(), (&'static str, AppError)> {
    let failed = |error| ("SYS_Config_Backup_Failed", error);
    let copy = path.with_suffix(".bak").map_err(failed)?;
    if files.project().try_read(&copy).ok().flatten().as_deref() == Some(data) {
        return Ok(());
    }
    // An older copy may be of a better file, so that is kept too
    files.write(&copy, data, &WriteOptions { prev: true, backup: false }).map_err(failed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reusable_base_lists_are_separate_from_project_aliases() {
        let cache = Mutex::new(BTreeMap::new());
        let load = |kind, data: &str| Base::load(&cache, kind, data.as_bytes().to_vec());
        let kind = AliasType::Characters;
        let source = r#"[{"ID":"z","Name":"First"},{"ID":"a"},{"ID":"z","Name":"Second"}]"#;
        let first = load(kind, source).unwrap();
        let target = load(kind, r#"[{"ID":"s"}]"#).unwrap();
        let again = load(kind, source).unwrap();
        assert!(Arc::ptr_eq(&first, &again));
        assert!(!Arc::ptr_eq(&first, &target));
        let own = vec![AliasEntry { id: "a".into(), name: "Edited".into(), ..AliasEntry::default() }];
        let list = List::new(join(own, &first.entries));
        assert_eq!(list.entries.len(), 2);
        assert_eq!(list.entries[0].name, "Edited");
        assert_eq!(list.entries[1].name, "First");
        assert!(again.entries[0].name.is_empty());
        assert_eq!(again.entries.len(), 3);
        assert!(load(kind, "{").is_err());
        let different = load(kind, &source.replace("First", "Third")).unwrap();
        assert_eq!(different.entries[1].name, "Third");
        assert_eq!(cache.lock()[&kind].len(), 2);
        assert!(Arc::ptr_eq(&first, &load(kind, source).unwrap()));
        assert!(!Arc::ptr_eq(&target, &load(kind, r#"[{"ID":"s"}]"#).unwrap()));
    }

    #[test]
    fn one_list_is_replaced() {
        let alias = |id: &str, name: &str| AliasEntry { id: id.into(), name: name.into(), ..AliasEntry::default() };
        let ids = |aliases: &Aliases, of| aliases.list(of).iter().map(|entry| entry.id.clone()).collect::<Vec<_>>();
        let old = Aliases(Arc::new(Lists { by_type: BTreeMap::new(), protected: vec![AliasType::Movies] }))
            .with(AliasType::Parts, vec![alias("am_m_1000", "Vagabond")])
            .with(AliasType::Characters, vec![alias("c2030", "Rennala")]);

        let new =
            old.with(AliasType::Characters, vec![alias("c4000", "Hound"), alias("C0000", ""), alias("c2030", "Queen")]);
        assert_eq!(ids(&new, AliasType::Characters), ["C0000", "c2030", "c4000"], "in the order that loading gives");
        assert_eq!(new.name(AliasType::Characters, "C2030"), Some("Queen"));
        assert_eq!(new.name(AliasType::Characters, "c0000"), None);
        assert_eq!(new.name(AliasType::Parts, "am_m_1000"), Some("Vagabond"));
        assert!(new.is_protected(AliasType::Movies) && !new.is_protected(AliasType::Characters));
        assert_eq!(
            old.name(AliasType::Characters, "c2030"),
            Some("Rennala"),
            "someone else may still use the old ones"
        );

        let empty = new.with(AliasType::Characters, Vec::new());
        assert!(empty.list(AliasType::Characters).is_empty());
        assert_eq!(empty.name(AliasType::Characters, "c2030"), None);
    }
}
