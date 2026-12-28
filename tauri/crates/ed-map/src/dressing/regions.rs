//! Shows and hides the regions of a type in the viewports. C#: `RegionFilters`.

use std::collections::BTreeMap;

use sb_contract::{Project, ProjectType, Registry, Result};
use sb_project::project_model::ProjectModel;
use sb_settings::Localization;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::page::{is_hidden, show_objects};
use crate::session::{EntityKind, MapSession};

pub fn register(r: &mut Registry) {
    r.query("map/regions/types", types);
    r.edit("map/regions/show", show);
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "RegionsOfView")]
struct OfView {
    /// Of the Map Editor
    view: u32,
}

/// The regions of a type in the maps of a view
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "RegionType")]
struct RegionType {
    r#type: String,
    name: String,
    /// All of them are. When only some are hidden, showing the type shows them all.
    is_visible: bool,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "ShowRegions")]
struct Show {
    view: u32,
    /// Null for all regions
    r#type: Option<String>,
    is_visible: bool,
}

/// The regions of all maps of a view with their types
fn regions(project: &Project, view: u32) -> Result<Vec<(u32, String)>> {
    let maps = project.parts.get::<MapSession>()?.maps().iter().filter(|map| map.view() == view);
    let of = |map: &crate::session::OpenMap| {
        let is_region = |id: &u32| map.entity(*id).is_ok_and(|entity| entity.kind() == EntityKind::Region);
        let regions = map.objects().iter().copied().filter(is_region);
        regions.map(|id| Ok((id, map.type_name(id)?))).collect::<Result<Vec<_>>>()
    };
    Ok(maps.map(of).collect::<Result<Vec<_>>>()?.concat())
}

fn types(project: &Project, OfView { view }: OfView) -> Result<Vec<RegionType>> {
    let game = project.parts.get::<ProjectModel>()?.descriptor.project_type;
    let texts = project.shared.get::<Localization>();
    let mut types: BTreeMap<String, bool> = BTreeMap::new();
    for (id, name) in regions(project, view)? {
        let is_visible = types.entry(name).or_insert(true);
        *is_visible &= !is_hidden(project, id);
    }
    let types = types.into_iter().map(|(r#type, is_visible)| RegionType {
        name: name(&texts, game, &r#type),
        r#type,
        is_visible,
    });
    let mut types: Vec<_> = types.collect();
    types.sort_by_cached_key(|one| one.name.to_lowercase());
    Ok(types)
}

fn show(project: &mut Project, args: Show) -> Result<()> {
    let mut found = regions(project, args.view)?;
    found.retain(|(_, name)| args.r#type.as_ref().is_none_or(|wanted| wanted == name));
    let objects: Vec<u32> = found.into_iter().map(|(id, _)| id).collect();
    show_objects(project, args.view, &objects, args.is_visible)
}

/// The text of the C# for a type, or the words of its name for one that has none
fn name(texts: &Localization, game: ProjectType, r#type: &str) -> String {
    use ProjectType::{AC6, DS2, DS2S, DS3, ER, NR, SDT};

    let words = words(r#type);
    let game = match game {
        DS2 | DS2S => "DS2",
        DS3 => "DS3",
        SDT => "SDT",
        ER => "ER",
        AC6 => "AC6",
        NR => "NR",
        _ => return words.join(" "),
    };
    let key = match (game, r#type) {
        ("DS2", "Region0") => "Region0".to_owned(),
        ("SDT", "EnvironmentMapEffectBox") => "Environment_Map_Effect".to_owned(),
        ("AC6", "EnvMapPoint") => "Environment_Map_Point".to_owned(),
        ("AC6", "EnvMapEffectBox") => "Environment_Map_Effect_Box".to_owned(),
        ("AC6", "FeMapDisplay") => "FE_Map_Display".to_owned(),
        ("AC6", "AiInformationSharing") => "AI_Information_Sharing".to_owned(),
        ("AC6", "AiTarget") => "AI_Target".to_owned(),
        _ => words.join("_"),
    };
    let key = format!("MAP_Filters_{game}_{key}");
    match texts.get(&key) {
        // A text that isn't there is its key
        text if text == key => words.join(" "),
        text => text.to_owned(),
    }
}

/// `Patrol`, `Route`, `22` of `PatrolRoute22`
fn words(name: &str) -> Vec<String> {
    let mut words: Vec<String> = Vec::new();
    let mut before: Option<char> = None;
    for letter in name.chars() {
        let begins = match before {
            None => true,
            Some(before) => {
                (letter.is_uppercase() && !before.is_uppercase()) || (letter.is_ascii_digit() && before.is_lowercase())
            }
        };
        match words.last_mut() {
            Some(word) if !begins => word.push(letter),
            _ => words.push(letter.to_string()),
        }
        before = Some(letter);
    }
    words
}
