//! Translation Coverage (`TextCoverageReport.cs`): which texts of a language the others don't have, or have as they are.

use std::collections::{BTreeMap, HashSet};

use sb_contract::{Registry, Result, TaskContext};
use sb_project::project_model::ProjectModel;
use sb_settings::{Localization, Settings, TextContainerCategory};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::sync::is_twin;
use super::{read_all, words, Names};
use crate::text_core::{is_unused, language_key, language_name, Container, FmgDoc, TextBanks};

pub(super) fn register(r: &mut Registry) {
    r.task("text/coverage", |cx, args: CoverageOf| run(&cx, args.source));
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "TextCoverageOf")]
pub struct CoverageOf {
    pub source: TextContainerCategory,
}

/// Of a language that the project has files for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct TextCoverage {
    /// `French`
    pub language: String,
    /// In the user's language.
    pub title: String,
    pub missing: usize,
    pub identical: usize,
    /// Those with something missing or identical.
    pub files: Vec<TextCoverageFile>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TextCoverageFile {
    /// `Item`, as the list has it.
    pub container_label: String,
    /// `Weapons`
    pub file_label: String,
    /// For `text/select/<language>/<container>/<file>/<ID>`. A missing entry is only there in the language of the source.
    pub container: String,
    pub name: String,
    /// The IDs of entries without a text.
    pub missing: Vec<i32>,
    /// Those with the text of the source.
    pub identical: Vec<i32>,
}

fn run(cx: &TaskContext, source: TextContainerCategory) -> Result<Vec<TextCoverage>> {
    cx.title(cx.shared().get::<Localization>().get("TEXT_Tools_Translation_Coverage"));
    let pairs = cx.read(|project| {
        let game = project.parts.get::<ProjectModel>()?.descriptor.project_type;
        let hides = project.shared.get::<Settings>().text_editor.TextEditor_Container_List_Hide_Unused_Containers;
        let containers = project.parts.get::<TextBanks>()?.primary.containers();
        let is_language = |container: &&Container| {
            !matches!(container.language, TextContainerCategory::None | TextContainerCategory::Common)
        };
        let sources = containers.iter().filter(|container| container.language == source);
        let sources = sources.filter(|container| !(hides && is_unused(game, &container.file.name)));
        let targets = |source| {
            let twins = containers.iter().filter(move |target| is_twin(source, target)).filter(is_language);
            twins.map(|target| (source.id, target.id))
        };
        Ok(sources.flat_map(targets).collect::<Vec<_>>())
    })?;
    let mut all: Vec<_> = pairs.iter().flat_map(|(source, target)| [*source, *target]).collect();
    all.sort_unstable();
    all.dedup();
    read_all(cx, &all)?;

    // In the order of the languages
    let mut found: BTreeMap<i32, TextCoverage> = BTreeMap::new();
    for (source, target) in pairs {
        cx.check()?;
        cx.read(|project| {
            let (banks, words) = (&project.parts.get::<TextBanks>()?.primary, words(project));
            let read = |id: u32| banks.container(id).filter(|container| container.is_read());
            let (Some(source), Some(target)) = (read(source), read(target)) else { return Ok(()) };
            let language = found.entry(target.language.0).or_insert_with(|| TextCoverage {
                language: language_name(target.language).to_owned(),
                title: words.get(language_key(target.language)).to_owned(),
                missing: 0,
                identical: 0,
                files: Vec::new(),
            });
            let mut names = Names::new(project);
            for fmg in source.fmgs() {
                let (missing, identical) = compare(fmg, target.fmg(fmg.fmg_id));
                if missing.is_empty() && identical.is_empty() {
                    continue;
                }
                language.missing += missing.len();
                language.identical += identical.len();
                language.files.push(TextCoverageFile {
                    container_label: names.container(source)?,
                    file_label: names.file(source, fmg)?,
                    container: source.file.name.to_string(),
                    name: fmg.name.clone(),
                    missing,
                    identical,
                });
            }
            Ok(())
        })?;
    }
    Ok(found.into_values().collect())
}

/// The IDs that are missing and those with the same text. Entries without a text need no translation, and of several with an ID
/// the first one counts.
fn compare(source: &FmgDoc, target: Option<&FmgDoc>) -> (Vec<i32>, Vec<i32>) {
    let (mut missing, mut identical) = (Vec::new(), Vec::new());
    let mut seen = HashSet::new();
    for entry in source.entries() {
        let Some(text) = entry.text.as_ref().filter(|text| !text.is_empty()) else { continue };
        if !seen.insert(entry.id) {
            continue;
        }
        let theirs = target.and_then(|target| target.entries()[target.first_with_id(entry.id)?].text.as_ref());
        match theirs.filter(|theirs| !theirs.is_empty()) {
            None => missing.push(entry.id),
            Some(theirs) if theirs == text => identical.push(entry.id),
            Some(_) => {}
        }
    }
    (missing, identical)
}
