//! The texts of the new rows. A row gets some when the one it is made from has a title: its title by the pattern of the
//! infusion, and copies of the others in the group of the title, such as the summary.

use std::collections::{HashMap, HashSet};

use ed_text::text_core::{is_unused, primary_language_of, Container, FmgDoc, NewEntry, TextAssets, TextBanks};
use sb_contract::Project;
use sb_project::project_model::ProjectModel;

use super::rules::format_name;
use super::store::Settings;
use crate::assets::ParamAssets;

/// The titles of a param's rows in one container of the primary language. First the FMG of the game, then those of DLCs.
struct Titles<'a> {
    container: &'a Container,
    fmgs: Vec<&'a FmgDoc>,
}

/// What the row that a new one is made from is to be called.
pub(super) struct NewTitle<'a> {
    pub source: i32,
    pub target: i32,
    /// The pattern, and the name of the infusion.
    pub title: &'a str,
    pub infusion: &'a str,
}

/// What is to be done with the texts.
#[derive(Default)]
pub(super) struct TextEdits {
    pub new: Vec<NewEntry>,
    /// By the ids of the entries.
    pub changed: Vec<(u32, Option<String>)>,
}

fn titles<'a>(project: &'a Project, param: &str) -> Vec<Titles<'a>> {
    let annotation = project.parts.get::<ParamAssets>().ok().and_then(|all| all.row_fmg_annotations.get(param));
    let (Some(names), Ok(banks), Ok(model), Ok(language)) = (
        annotation,
        project.parts.get::<TextBanks>(),
        project.parts.get::<ProjectModel>(),
        primary_language_of(project),
    ) else {
        return Vec::new();
    };
    let game = model.descriptor.project_type;
    let names = [&names.fmg_base, &names.fmg_dlc1, &names.fmg_dlc2].into_iter().filter(|name| !name.is_empty());
    let of = |container: &'a Container| {
        let fmg = |name: &String| container.fmgs().iter().find(|fmg| fmg.internal_name() == name);
        Titles { container, fmgs: names.clone().filter_map(fmg).collect() }
    };
    let used = banks.primary.of_language(language).filter(|container| !is_unused(game, &container.file.name));
    used.map(of).filter(|titles| !titles.fmgs.is_empty()).collect()
}

/// The text of the first entry with an ID, if it isn't blank.
fn text(fmg: &FmgDoc, id: i32) -> Option<&str> {
    let text = fmg.entries()[fmg.first_with_id(id)?].text.as_deref()?;
    Some(text).filter(|text| !text.trim().is_empty())
}

/// Whether the project's texts have titles for a param.
pub(super) fn has_titles(project: &Project, param: &str) -> bool {
    !titles(project, param).is_empty()
}

/// By ID. The first one that isn't blank.
pub(super) fn all_titles(project: &Project, param: &str) -> HashMap<i32, String> {
    let mut all = HashMap::new();
    for fmg in titles(project, param).iter().flat_map(|titles| &titles.fmgs) {
        for entry in fmg.entries() {
            if let Some(text) = entry.text.as_ref().filter(|text| !text.trim().is_empty()) {
                all.entry(entry.id).or_insert_with(|| text.clone());
            }
        }
    }
    all
}

/// The entries for new rows. `None` when the param has no titles in the primary language.
pub(super) fn edits(project: &Project, settings: &Settings, rows: &[NewTitle]) -> Option<TextEdits> {
    let all = titles(project, &settings.param);
    if all.is_empty() {
        return None;
    }
    let assets = project.parts.get::<TextAssets>().ok();
    let mut edits = TextEdits::default();
    let mut taken = HashSet::new();
    let mut write = |fmg: &FmgDoc, id: i32, text: String| {
        if !taken.insert((fmg.id, id)) {
            return;
        }
        match fmg.first_with_id(id) {
            Some(_) if !settings.overwrite_texts => {}
            Some(index) if fmg.entries()[index].text.as_ref() == Some(&text) => {}
            Some(index) => edits.changed.push((fmg.uids()[index], Some(text))),
            None => edits.new.push(NewEntry { fmg: fmg.id, id, text: Some(text) }),
        }
    };
    for Titles { container, fmgs } in all {
        for row in rows {
            let found = fmgs.iter().find_map(|fmg| Some((*fmg, text(fmg, row.source)?)));
            let Some((fmg, title)) = found else { continue };
            write(fmg, row.target, format_name(row.title, title, row.infusion));
            let group = assets.filter(|_| settings.other_texts).and_then(|assets| assets.group_of(fmg.fmg_id));
            for slot in group.iter().flat_map(|group| &group.slots).filter(|slot| slot.fmg_id != fmg.fmg_id) {
                let Some(other) = container.fmg(slot.fmg_id) else { continue };
                let Some(index) = other.first_with_id(row.source) else { continue };
                if let Some(text) = other.entries()[index].text.clone().filter(|text| !text.is_empty()) {
                    write(other, row.target, text);
                }
            }
        }
    }
    Some(edits)
}
