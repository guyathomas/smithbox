//! What the fields of map entries mean, and the other lists about maps that come with the program or a project.
//!
//! [`MapData::load`] reads what every user of maps needs. The lists of single windows are read by those, through
//! [`ProjectList`]. A file that can't be read is a warning, and the others are used.

mod fields;
mod files;
mod lists;
mod names;
mod project;

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use indexmap::IndexMap;
use sb_contract::{Part, ProjectType};
use sb_project::vfs::{ProjectFiles, Text, Warning};
use sb_settings::Assets;

use fields::TypeMeta;
use files::{names_in, Loader};
use lists::load_both;

pub use fields::{FieldEnum, FieldMeta, ParamScope, Reference};
pub use lists::{AssetMaskEntry, AssetMaskSection, ModelNames, SpawnState, SpawnStateEntry};
pub use names::{MapObjectName, MapObjectNames, ObjectNames};
pub use project::{
    DisplayGroupPreset, DisplayGroupPresetList, FilterType, MapGroupEntry, MapGroups, MapGroupsList,
    MapListFilterCollection, MapListFilterSet, PinnedMapList, ProjectList, RenamedInGroup,
};

/// Everything about maps that isn't in the game's files (`MapData`).
#[derive(Debug, Clone, Default)]
pub struct MapData {
    /// Shared, so that a search can use it without holding on to the project.
    pub meta: Arc<MapMeta>,
    pub object_names: ObjectNames,
    /// By model, as the map writes it.
    pub asset_masks: IndexMap<String, AssetMaskEntry>,
    /// By [`SpawnStateEntry::id`]. See [`spawn_states_of`](Self::spawn_states_of).
    pub spawn_states: IndexMap<String, SpawnStateEntry>,
    /// Trees that are SpeedTree models.
    pub speed_trees: ModelNames,
    /// Assets that the game's grass is made of.
    pub grass: ModelNames,
    pub groups: MapGroupsList,
}

impl Part for MapData {}

impl MapData {
    /// Reads hundreds of small files, so call it in a task. Writes nothing.
    pub fn load(game: ProjectType, project: &ProjectFiles, text: &Text) -> (Self, Vec<Warning>) {
        Self::load_from(&Assets::path("MSB"), game, project, text)
    }

    /// `assets` is the folder `Assets/MSB`.
    pub fn load_from(assets: &Path, game: ProjectType, project: &ProjectFiles, text: &Text) -> (Self, Vec<Warning>) {
        let app = assets.join(game.folder());
        let own = |name| (project, format!("/.smithbox/Assets/MSB/{}/{name}", game.folder()));
        let (meta, warnings) = MapMeta::load_from(assets, game, text);
        let mut loader = Loader { text, warnings };
        let loader = &mut loader;
        let (groups, group_warnings) = MapGroupsList::load(project, text);
        let data = Self {
            meta: Arc::new(meta),
            object_names: ObjectNames::load(loader, &app.join("Map Object Names"), project),
            asset_masks: load_both(
                loader,
                "MAP_Data_Setup_Failed_Deserialize_Asset_Entry",
                own("Asset Masks"),
                &app.join("Asset Masks"),
                |entry: &AssetMaskEntry| &entry.model,
            ),
            spawn_states: load_both(
                loader,
                "MAP_Data_Setup_Failed_Deserialize_Spawn_States",
                own("Spawn States"),
                &app.join("Spawn States"),
                |entry: &SpawnStateEntry| &entry.id,
            ),
            speed_trees: ModelNames::load(
                loader,
                "MAP_Data_Setup_Failed_Deserialize_Speed_Tree_List",
                &app.join("SpeedTreeAssets.json"),
            ),
            grass: ModelNames::load(
                loader,
                "MAP_Data_Setup_Failed_Deserialize_Grass_Tree_List",
                &app.join("GrassAssets.json"),
            ),
            groups,
        };
        loader.warnings.extend(group_warnings);
        (data, std::mem::take(&mut loader.warnings))
    }

    /// The states of the enemy that a row of a generator param is for.
    pub fn spawn_states_of(&self, row: i32) -> Option<&SpawnStateEntry> {
        let row = row.to_string();
        // C# leaves out IDs with three digits too
        self.spawn_states.get(row.get(..3).filter(|_| row.len() > 3)?)
    }
}

/// What is known about the fields of a game's map entries (`MsbMeta`).
#[derive(Debug, Default)]
pub struct MapMeta {
    /// By folder, then by the name of the file: `Part`, `Enemy`.
    files: HashMap<String, HashMap<String, TypeMeta>>,
}

/// What is known about the fields of one type. Get it once for many fields.
#[derive(Debug, Clone, Copy, Default)]
pub struct ClassMeta<'a> {
    own: Option<&'a TypeMeta>,
    /// For all types of the list, such as `Part/Part.xml`.
    shared: Option<&'a TypeMeta>,
}

impl MapMeta {
    /// Reads the files that come with the program. Those that can't be read are warnings.
    pub fn load(game: ProjectType, text: &Text) -> (Self, Vec<Warning>) {
        Self::load_from(&Assets::path("MSB"), game, text)
    }

    /// `assets` is the folder `Assets/MSB`.
    pub fn load_from(assets: &Path, game: ProjectType, text: &Text) -> (Self, Vec<Warning>) {
        const FAILED: &str = "MAP_Data_Setup_MSB_Meta_FAIL";
        let folder = assets.join(game.folder()).join("Meta");
        let mut loader = Loader::new(text);
        let lists = names_in(&folder, true).unwrap_or_else(|error| {
            loader.warn(FAILED, &folder.display().to_string(), error.into());
            Vec::new()
        });
        let mut files = HashMap::new();
        for list in lists {
            let folder = folder.join(&list);
            let xml = loader.app_files(FAILED, &folder, ".xml");
            let mut types = HashMap::with_capacity(xml.len());
            for (name, (meta, problems)) in loader.parse(FAILED, xml, |data| TypeMeta::from_xml(data).map(Some)) {
                for problem in problems {
                    loader.warn(FAILED, &folder.join(format!("{name}.xml")).display().to_string(), problem);
                }
                types.insert(name, meta);
            }
            files.insert(list, types);
        }
        (Self { files }, loader.warnings)
    }

    /// `owner` is the C# name of the class that has the field, such as `SoulsFormats.MSBE+Part+Enemy`.
    pub fn field(&self, owner: &str, field: &str) -> Option<&FieldMeta> {
        self.class(owner).field(field)
    }

    /// `owner` is the C# name of the class, which is [`TypeDesc::name`](sb_fields::TypeDesc::name). A class without a
    /// file of its own has the fields that all types of its list share. One inside of a type's class, such as
    /// `SoulsFormats.MSBE+Part+Asset+AssetGparamSettings`, has those of that type.
    pub fn class(&self, owner: &str) -> ClassMeta<'_> {
        let mut names = owner.split('.').nth(1).unwrap_or_default().split('+');
        match (names.next(), names.next(), names.next()) {
            (_, Some(list), Some(name)) => ClassMeta { own: self.file(list, name), shared: self.file(list, list) },
            // Not of a map: `SoulsFormats.BTL+Light`
            (Some(format), Some(name), None) => ClassMeta { own: self.file(format, name), shared: None },
            _ => ClassMeta::default(),
        }
    }

    /// For the rows that are map objects in Dark Souls II. `param_type` is such as `GENERATOR_PARAM`, or
    /// `GENERATOR_MERGED_PARAM` for the generator with its registration.
    pub fn param(&self, param_type: &str) -> ClassMeta<'_> {
        ClassMeta { own: self.file("Param", param_type), shared: None }
    }

    fn file(&self, list: &str, name: &str) -> Option<&TypeMeta> {
        self.files.get(list)?.get(name)
    }
}

impl<'a> ClassMeta<'a> {
    pub fn field(self, name: &str) -> Option<&'a FieldMeta> {
        let find = |file: Option<&'a TypeMeta>| file?.fields.get(name);
        find(self.own).or_else(|| find(self.shared))
    }

    /// The description of the type. Empty without one.
    pub fn wiki(self) -> &'a str {
        self.own.map_or("", |file| &file.wiki)
    }
}
