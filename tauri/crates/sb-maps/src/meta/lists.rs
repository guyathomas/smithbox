//! Lists that come with the program. A project can add its own asset masks and spawn states.

use std::collections::HashSet;
use std::path::Path;

use indexmap::IndexMap;
use sb_io::encoding::to_lower_invariant;
use sb_project::vfs::ProjectFiles;
use serde::de::DeserializeOwned;
use serde::Deserialize;

use super::files::{read_json, Loader};

/// `Asset Masks/*.json`: what the parts of an asset's `AssetMaskAndAnimID` mean in Elden Ring and Nightreign, for the
/// assets that are posed bodies. Each part of the number has two digits.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct AssetMaskEntry {
    pub model: String,
    pub section_one: Vec<AssetMaskSection>,
    pub section_two: Vec<AssetMaskSection>,
    pub section_three: Vec<AssetMaskSection>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct AssetMaskSection {
    /// Two digits.
    pub mask: String,
    pub name: String,
}

/// `Spawn States/*.json`: the states an enemy of Dark Souls II can appear in.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct SpawnStateEntry {
    /// The first three digits of the IDs of its rows.
    pub id: String,
    pub name: String,
    pub states: Vec<SpawnState>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct SpawnState {
    /// The number, as text.
    pub value: String,
    pub name: String,
}

/// Models of a kind that the program treats differently.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ModelNames(HashSet<String>);

#[derive(Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct ModelNamesFile {
    entries: Vec<String>,
}

impl ModelNames {
    pub(super) fn load(loader: &mut Loader, key: &str, path: &Path) -> Self {
        let read = loader.parse(key, Loader::app_file(path), read_json::<ModelNamesFile>);
        Self(read.into_iter().flat_map(|(_, file)| file.entries).map(|name| to_lower_invariant(&name)).collect())
    }

    /// Ignores case.
    pub fn contains(&self, model: &str) -> bool {
        self.0.contains(&to_lower_invariant(model))
    }
}

/// The files of the project, then those of the program. Of entries with the same key the first one counts.
pub fn load_both<T: DeserializeOwned>(
    loader: &mut Loader,
    message: &str,
    (project, project_folder): (&ProjectFiles, String),
    app_folder: &Path,
    key: impl Fn(&T) -> &String,
) -> IndexMap<String, T> {
    let mut files = loader.project_files(message, project, &project_folder, ".json");
    files.extend(loader.app_files(message, app_folder, ".json"));
    let mut entries = IndexMap::new();
    for (_, entry) in loader.parse(message, files, read_json::<T>) {
        entries.entry(key(&entry).clone()).or_insert(entry);
    }
    entries
}
