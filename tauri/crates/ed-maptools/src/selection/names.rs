//! Names that say what an object of Armored Core VI is, from a list of the developers' (`EntityRenameAction`).

use std::collections::HashMap;
use std::path::PathBuf;

use ed_map::actions::rename;
use ed_map::session::{EntityKind, OpenMap};
use sb_contract::{AppError, Changes, Project, ProjectType, Registry, Result, TaskContext};
use sb_edit::Edit;
use sb_project::project_model::ProjectModel;
use sb_settings::{Assets, Localization};
use serde::Deserialize;
use ts_rs::TS;

use super::refused;
use crate::query::scope::shown_map;

pub(super) fn register(r: &mut Registry) {
    r.query("map/names/available", |project, (): ()| has_names(project));
    r.task("map/names/describe", |cx, args: Describe| describe(&cx, args));
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, TS)]
#[ts(rename = "MapNameLanguage")]
pub enum Language {
    Japanese,
    /// Translated by a machine.
    English,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "DescribeMapObjects")]
pub struct Describe {
    pub view: u32,
    pub language: Language,
}

fn has_names(project: &Project) -> Result<bool> {
    Ok(project.parts.get::<ProjectModel>()?.descriptor.project_type == ProjectType::AC6)
}

fn path() -> PathBuf {
    Assets::path("MSB").join(ProjectType::AC6.folder()).join("namelist.csv")
}

/// Adds the names of the list behind those of the parts, regions and events of the shown map, as one step. The list goes by
/// the places of objects, so it is only right for a map that nothing was added to. References follow.
fn describe(cx: &TaskContext, args: Describe) -> Result<Option<Changes>> {
    cx.title(cx.shared().get::<Localization>().get("MAPSEL_Names_Title"));
    let map = cx.read(|project| {
        if !has_names(project)? {
            return Err(refused(project, "MAPSEL_Names_Unsupported"));
        }
        Ok(shown_map(project, args.view)?.ok_or_else(|| refused(project, "MAPSEL_No_Map"))?.name().to_owned())
    })?;
    let text = std::fs::read_to_string(path()).map_err(|error| AppError::from(error).with_details("namelist.csv"))?;
    let known = names_of(&text, &map, args.language);
    cx.check()?;
    cx.edit(|project| {
        project.take_back()?;
        let map = shown_map(project, args.view)?.filter(|shown| shown.name() == map);
        let map = map.ok_or_else(|| refused(project, "MAPSEL_No_Map"))?;
        let names = new_names(map, &known);
        if names.is_empty() {
            return Err(refused(project, "MAPSEL_Names_None"));
        }
        rename(project, names, true)?.map(|step| step.run(project)).transpose()
    })
}

fn new_names(map: &OpenMap, known: &HashMap<(EntityKind, usize), String>) -> Vec<(u32, String)> {
    let kinds = [EntityKind::Part, EntityKind::Region, EntityKind::Event];
    let names = kinds.into_iter().flat_map(|kind| {
        map.of_kind(kind).enumerate().filter_map(move |(index, (object, _))| {
            let name = known.get(&(kind, index))?;
            Some((object, format!("{} -- {name}", map.name_of(object))))
        })
    });
    names.collect()
}

/// The names of a map in the list, by the place of the object among those of its kind. The first for a place counts.
fn names_of(text: &str, map: &str, language: Language) -> HashMap<(EntityKind, usize), String> {
    let mut names = HashMap::new();
    for line in text.lines().skip(1).filter(|line| line.starts_with(map)) {
        let mut parts = line.splitn(5, ',');
        let mut next = || parts.next().unwrap_or_default();
        let (of, kind, index, japanese, english) = (next(), next(), next(), next(), next());
        let kind = match kind {
            "Part" => EntityKind::Part,
            "Point" => EntityKind::Region,
            "Event" => EntityKind::Event,
            _ => continue,
        };
        let Ok(index) = index.parse() else { continue };
        let name = match language {
            Language::Japanese => japanese.to_owned(),
            // The only column with commas, and then in quotes
            Language::English => match english.strip_prefix('"').and_then(|text| text.strip_suffix('"')) {
                Some(quoted) => quoted.replace("\"\"", "\""),
                None => english.to_owned(),
            },
        };
        if of == map && !name.is_empty() {
            names.entry((kind, index)).or_insert(name);
        }
    }
    names
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_can_have_commas() {
        let text = "File,Param,Index,Name,Machine Translated\n\
            m01,Point,8,炉内 手前,\"In the \"\"furnace\"\", in front\"\n\
            m01,Layer,1,x,y\nm01,Part,8,部品,part\nm010,Part,9,x,y\n";
        let english = names_of(text, "m01", Language::English);
        assert_eq!(english[&(EntityKind::Region, 8)], "In the \"furnace\", in front");
        assert_eq!(english.len(), 2);
        assert_eq!(names_of(text, "m01", Language::Japanese)[&(EntityKind::Part, 8)], "部品");
    }

    #[test]
    fn the_list_is_there() {
        let text = std::fs::read_to_string(path()).unwrap();
        assert!(names_of(&text, "m00_10_00_00", Language::English).len() > 10);
    }
}
