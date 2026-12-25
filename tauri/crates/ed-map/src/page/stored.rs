use std::collections::BTreeSet;

use sb_contract::{AppError, Part, Project, Registry, Result};
use sb_project::project_model::ProjectModel;
use sb_project::vfs::{ProjectFiles, VfsPath, WriteOptions};
use sb_settings::{json, Localization};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value as Json};
use ts_rs::TS;
use uuid::Uuid;

use super::emit_to_all;

const PINS: &str = "/.smithbox/MSB/Pinned Maps.json";
const FILTERS: &str = "/.smithbox/MSB/Map List Filters.json";

/// What the project keeps for the list of maps.
#[derive(Debug, Default)]
pub(crate) struct Stored {
    pins: BTreeSet<String>,
    filters: Vec<FilterSet>,
}

impl Part for Stored {}

pub(super) fn register(r: &mut Registry) {
    r.edit("map/list/pin", |project, args: Pin| {
        pin(project, |pins| {
            for map in &args.maps {
                if args.pinned {
                    pins.insert(map.clone());
                } else {
                    pins.remove(map);
                }
            }
        })
    });
    r.edit("map/list/clear-pins", |project, (): ()| pin(project, BTreeSet::clear));
    r.query("map/list/filters", |project, (): ()| {
        Ok(project.parts.get::<Stored>()?.filters.iter().map(ListFilter::from).collect::<Vec<_>>())
    });
    r.edit("map/list/save-filter", save_filter);
    r.edit("map/list/delete-filter", |project, args: OfFilter| {
        change_filters(project, |filters| {
            filters.retain(|filter| filter.id != args.id);
            Ok(())
        })
    });
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "PinMaps")]
struct Pin {
    maps: Vec<String>,
    pinned: bool,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct PinsFile {
    maps: Option<Vec<Option<String>>>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct FiltersFile {
    entries: Option<Vec<FilterSet>>,
}

/// Patterns that the IDs of maps are held against (`MapListFilterSet`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub(super) struct FilterSet {
    #[serde(rename = "ID")]
    id: String,
    /// 0 when all patterns have to match, 1 when one is enough.
    r#type: i32,
    name: Option<String>,
    entries: Option<Vec<Option<String>>>,
    #[serde(flatten)]
    unknown: Map<String, Json>,
}

impl FilterSet {
    pub fn needs_all(&self) -> bool {
        self.r#type == 0
    }

    pub fn patterns(&self) -> impl Iterator<Item = &str> {
        self.entries.iter().flatten().map(|entry| entry.as_deref().unwrap_or_default())
    }
}

/// A filter for the list of maps.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "MapListFilter")]
pub struct ListFilter {
    pub id: String,
    pub name: String,
    /// Whether all patterns have to match. Otherwise one is enough.
    pub needs_all: bool,
    pub patterns: Vec<String>,
}

impl From<&FilterSet> for ListFilter {
    fn from(set: &FilterSet) -> Self {
        Self {
            id: set.id.clone(),
            name: set.name.clone().unwrap_or_default(),
            needs_all: set.needs_all(),
            patterns: set.patterns().map(str::to_owned).collect(),
        }
    }
}

#[derive(Debug, Clone, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "SaveMapListFilter")]
struct SaveFilter {
    /// Null for a new one.
    id: Option<String>,
    name: String,
    needs_all: bool,
    patterns: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "OfMapListFilter")]
struct OfFilter {
    id: String,
}

fn text_of(project: &Project, key: &str, path: &str) -> String {
    project.shared.get::<Localization>().format(key, &[&path])
}

fn read<T: DeserializeOwned + Default>(files: &ProjectFiles, path: &str) -> Result<T> {
    let Some(data) = files.project().try_read(&VfsPath::new(path)?)? else { return Ok(T::default()) };
    // `null` is a file too
    Ok(json::from_str::<Option<T>>(&json::decode(&data))?.unwrap_or_default())
}

fn write(project: &Project, path: &str, failed: &str, file: &impl Serialize) -> Result<()> {
    let write = || {
        let text = json::to_string(file, json::Encoder::Default)?;
        let files = &project.parts.get::<ProjectModel>()?.files;
        files.write(&VfsPath::new(path)?, text.as_bytes(), &WriteOptions::NO_COPIES)
    };
    write().map_err(|error: AppError| {
        let message = text_of(project, failed, path);
        AppError { message, ..error.clone().with_details(error.message) }
    })
}

impl Stored {
    /// A file that can't be read is in the log, and has nothing.
    pub fn load(project: &Project) -> Self {
        let Ok(model) = project.parts.get::<ProjectModel>() else { return Self::default() };
        let log = |key: &str, path: &str, error: &AppError| {
            tracing::error!(details = %error, "{}", text_of(project, key, path));
        };
        let pins = read::<PinsFile>(&model.files, PINS).unwrap_or_else(|error| {
            log("MAP_List_Pins_Read_Failed", PINS, &error);
            PinsFile::default()
        });
        let filters = read::<FiltersFile>(&model.files, FILTERS).unwrap_or_else(|error| {
            log("MAP_List_Filters_Read_Failed", FILTERS, &error);
            FiltersFile::default()
        });
        let pins = pins.maps.into_iter().flatten().flatten().filter(|map| !map.is_empty()).collect();
        Self { pins, filters: filters.entries.unwrap_or_default() }
    }

    pub fn is_pinned(&self, map: &str) -> bool {
        self.pins.contains(map)
    }

    pub fn pins(&self) -> usize {
        self.pins.len()
    }

    pub(super) fn filter(&self, id: &str) -> Option<&FilterSet> {
        self.filters.iter().find(|filter| filter.id == id)
    }
}

/// Writes the pins if they changed. If that fails they are as before.
fn pin(project: &mut Project, change: impl FnOnce(&mut BTreeSet<String>)) -> Result<()> {
    let old = &project.parts.get::<Stored>()?.pins;
    let mut pins = old.clone();
    change(&mut pins);
    if pins == *old {
        return Ok(());
    }
    let file = PinsFile { maps: Some(pins.iter().cloned().map(Some).collect()) };
    write(project, PINS, "MAP_List_Pins_Write_Failed", &file)?;
    project.parts.get_mut::<Stored>()?.pins = pins;
    emit_to_all(project);
    Ok(())
}

fn change_filters<R>(project: &mut Project, change: impl FnOnce(&mut Vec<FilterSet>) -> Result<R>) -> Result<R> {
    let mut file = FiltersFile { entries: Some(project.parts.get::<Stored>()?.filters.clone()) };
    let result = change(file.entries.get_or_insert_default())?;
    write(project, FILTERS, "MAP_List_Filters_Write_Failed", &file)?;
    project.parts.get_mut::<Stored>()?.filters = file.entries.unwrap_or_default();
    emit_to_all(project);
    Ok(result)
}

/// Gives the ID of the filter.
fn save_filter(project: &mut Project, args: SaveFilter) -> Result<String> {
    change_filters(project, |filters| {
        let id = args.id.clone().unwrap_or_else(|| Uuid::new_v4().to_string());
        let gone = || AppError::not_found("The filter isn't there any more");
        let at = match &args.id {
            Some(id) => filters.iter().position(|filter| filter.id == *id).ok_or_else(gone)?,
            None => {
                filters.push(FilterSet { id: id.clone(), ..FilterSet::default() });
                filters.len() - 1
            }
        };
        let filter = &mut filters[at];
        filter.r#type = i32::from(!args.needs_all);
        filter.name = Some(args.name);
        filter.entries = Some(args.patterns.into_iter().map(Some).collect());
        Ok(id)
    })
}
