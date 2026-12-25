//! What the GPARAM files have for the bank and ID that an event names (`CutsceneParameterLinks.cs`).

use std::collections::HashMap;
use std::sync::Arc;

use ed_gparam::gparam_core::{list, GparamDoc, GparamFiles, Reader};
use parking_lot::Mutex;
use sb_contract::{Decoration, Project};
use sb_project::project_model::{FileEntry, ProjectModel};
use sb_scripts::gparam::Gparam;

use super::views::{implied_map, CutsceneViews};
use super::words;
use crate::core::bank::Cutscene;

/// Files that aren't open, as far as links need them. They are read again after files of the project have changed.
#[derive(Debug, Default)]
pub(super) struct GparamCache(Mutex<(u32, Found)>);

/// The groups of each file by its name.
type Found = HashMap<String, Option<Arc<Groups>>>;

/// The IDs of each field, by the group.
#[derive(Debug)]
struct Groups(Vec<Group>);

#[derive(Debug)]
struct Group {
    key: String,
    fields: Vec<(String, Vec<i32>)>,
}

impl Group {
    fn with(&self, id: i32) -> impl Iterator<Item = &str> {
        self.fields.iter().filter(move |(_, ids)| ids.contains(&id)).map(|(key, _)| key.as_str())
    }
}

impl From<&Gparam> for Groups {
    fn from(gparam: &Gparam) -> Self {
        let group = |group: &sb_scripts::gparam::Param| Group {
            key: group.key.clone(),
            fields: group.fields.iter().map(|field| (field.key.clone(), field.values.ids())).collect(),
        };
        Self(gparam.params.iter().map(group).collect())
    }
}

impl From<&GparamDoc> for Groups {
    fn from(doc: &GparamDoc) -> Self {
        let field = |id: &u32| Some((doc.field(*id)?.key.clone(), doc.rows(*id).map(|(_, row)| row.id).collect()));
        let group = |id: &u32| {
            let group = doc.group(*id)?;
            Some(Group { key: group.key.clone(), fields: group.fields.iter().filter_map(field).collect() })
        };
        Self(doc.groups().iter().filter_map(group).collect())
    }
}

fn find<'a>(project: &'a Project, name: &str) -> Option<&'a FileEntry> {
    list(project).ok()?.iter().find(|file| file.name.eq_ignore_ascii_case(name))
}

/// The groups of a file: with the changes that aren't saved, if it is open.
fn groups(project: &Project, file: &FileEntry) -> Option<Arc<Groups>> {
    let files = project.parts.get::<GparamFiles>().ok()?;
    if let Some(doc) = files.docs().find(|doc| doc.file.path == file.path) {
        return Some(Arc::new(doc.into()));
    }
    let version = project.parts.get::<ProjectModel>().ok()?.files.status_version();
    let mut cache = project.parts.get::<CutsceneViews>().ok()?.gparams.0.lock();
    if cache.0 != version {
        *cache = (version, HashMap::new());
    }
    let read = || {
        let read = Reader::new(project).and_then(|reader| reader.read(file));
        // It is told once, and not for every row that asks
        let read = read.inspect_err(|error| tracing::warn!("{error}")).ok();
        read.map(|gparam| Arc::new(Groups::from(&gparam)))
    };
    cache.1.entry(file.path.as_str().to_owned()).or_insert_with(read).clone()
}

/// The file of a bank: 0 is the cutscene's own, and 1 its map's. The latter isn't for each tile: every map m60 has
/// m60_00_0000.
fn file_of(project: &Project, cutscene: &Cutscene, bank: i64) -> Option<String> {
    if matches!(bank, 0 | -1) {
        return Some(cutscene.name.clone());
    }
    let views = project.parts.get::<CutsceneViews>().ok().filter(|_| bank == 1)?;
    let map = views.map_of(project, cutscene).or_else(|| implied_map(&cutscene.name));
    let (area, block) = area_of(map.as_deref().unwrap_or(&cutscene.name))?;
    let name = format!("m{area}_{block}_0000");
    Some(find(project, &name).map_or_else(|| format!("m{area}_00_0000"), |file| file.name.clone()))
}

/// `m10_01_00_00` and `s10_01_0000` are 10 and 01.
fn area_of(name: &str) -> Option<(&str, &str)> {
    let digits = |at: usize| name.get(at..at + 2).filter(|text| text.bytes().all(|digit| digit.is_ascii_digit()));
    let is_map = name.starts_with(['m', 's']) && name.as_bytes().get(3) == Some(&b'_');
    is_map.then(|| Some((digits(1)?, digits(4)?))).flatten()
}

fn normalized(name: &str) -> String {
    name.chars().filter(char::is_ascii_alphanumeric).map(|letter| letter.to_ascii_lowercase()).collect()
}

/// The group that the name of a parameter means: `begin` + `LightSetAll` + `Id` is LightSet.
fn group_of<'a>(groups: &'a Groups, stem: &str) -> Option<&'a Group> {
    let stem = normalized(stem);
    let stem = stem.strip_suffix("all").or_else(|| stem.strip_suffix("model")).unwrap_or(&stem);
    let name = match stem {
        "" => return None,
        "light" => "lightset",
        "fog" => "fogparam",
        "scattering" => "lightscattering",
        name => name,
    };
    let find = |is_it: &dyn Fn(&str) -> bool| groups.0.iter().find(|group| is_it(&normalized(&group.key)));
    find(&|key| key.starts_with(name)).or_else(|| find(&|key| key.contains(name)))
}

/// What a value ID is in a bank. Without a stem, the ID is for the whole file.
pub(super) fn decorations(project: &Project, cutscene: &Cutscene, bank: i64, stem: &str, id: i32) -> Vec<Decoration> {
    let hint = |key: &str, about: &[&dyn sb_settings::localization::Argument]| {
        vec![Decoration::hint(words(project, key, about))]
    };
    let Some(name) = file_of(project, cutscene, bank) else {
        return hint("CUTSCENE_Link_Gparam_Bank_Unknown", &[&bank.to_string()]);
    };
    if project.parts.get::<GparamFiles>().is_err() {
        return hint("CUTSCENE_Link_Gparam_No_Data", &[&name]);
    }
    let Some(groups) = find(project, &name).and_then(|file| groups(project, file)) else {
        return hint("CUTSCENE_Link_Gparam_No_File", &[&name]);
    };
    let group = group_of(&groups, stem);
    let mut fields = Vec::new();
    for each in groups.0.iter().filter(|each| match group {
        Some(group) => std::ptr::eq(*each, group),
        None => stem.is_empty(),
    }) {
        fields.extend(each.with(id).map(|field| (each.key.as_str(), field)));
    }
    let key = group.map_or("", |group| &group.key);
    let text = if group.is_none() && !stem.is_empty() {
        words(project, "CUTSCENE_Link_Gparam_No_Group", &[&name, &stem])
    } else if fields.is_empty() {
        words(project, "CUTSCENE_Link_Gparam_No_Id", &[&name, &key, &id])
    } else if group.is_some() {
        words(project, "CUTSCENE_Link_Gparam_Group", &[&name, &key, &id, &fields.len()])
    } else {
        let mut groups: Vec<_> = fields.iter().map(|(group, _)| *group).collect();
        groups.dedup();
        words(project, "CUTSCENE_Link_Gparam_File", &[&name, &id, &groups.len()])
    };
    let (go, command) = match (fields.first(), group) {
        (Some((group, field)), _) => {
            ("CUTSCENE_Link_Go_Gparam_Value", format!("gparam/view/{name}/{group}/{field}/{id}"))
        }
        (None, Some(group)) => ("CUTSCENE_Link_Go_Gparam", format!("gparam/view/{name}/{}", group.key)),
        (None, None) => ("CUTSCENE_Link_Go_Gparam", format!("gparam/view/{name}")),
    };
    let go = words(project, go, &[&name, &key, &id]);
    vec![Decoration::reference(text, command.clone()), Decoration::menu(go, command)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_of_groups() {
        let names = ["LightSet ParamEditor", "FogParamEditor", "LightScattering", "Wet", "Old Wet", "Bloom"];
        let groups = Groups(names.map(|key| Group { key: key.to_owned(), fields: Vec::new() }).into());
        let found = |stem| group_of(&groups, stem).map(|group| &*group.key);
        assert_eq!(found("LightSetAll"), Some("LightSet ParamEditor"));
        assert_eq!(found("Light"), Some("LightSet ParamEditor"));
        assert_eq!(found("Fog"), Some("FogParamEditor"));
        assert_eq!(found("Scattering"), Some("LightScattering"));
        assert_eq!(found("WetAll"), Some("Wet"));
        assert_eq!(found("Editor"), Some("LightSet ParamEditor"));
        assert_eq!((found(""), found("Sky")), (None, None));
    }

    #[test]
    fn maps_of_names() {
        assert_eq!(area_of("m10_01_00_00"), Some(("10", "01")));
        assert_eq!(area_of("s60_02_0010"), Some(("60", "02")));
        assert_eq!((area_of("x10_01"), area_of("m1"), area_of("m1a_01")), (None, None, None));
    }
}
