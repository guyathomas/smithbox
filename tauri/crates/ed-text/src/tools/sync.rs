//! Taking texts over into other languages (`TextLanguageSyncTool.cs`), marked as not translated yet if the user wants that.

use std::collections::HashSet;

use sb_contract::{AppError, DocId, Project, Registry, Result, TaskContext};
use sb_settings::{Localization, Settings, TextContainerCategory};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::{change, read_all, words, Names};
use crate::text_core::{group_fmgs, language_key, primary_language_of, Container, NewEntry, SetTexts, TextBanks};

pub(super) fn register(r: &mut Registry) {
    r.query("text/primary-language", |project, (): ()| primary_language_of(project));
    r.query("text/sync/sources", sources);
    r.task("text/sync/run", |cx, args: SyncTexts| run(&cx, args));
    r.task("text/sync/from", |cx, args: SyncFrom| run_from(&cx, args));
}

/// The same container in another language.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct TextSyncSource {
    pub container: u32,
    /// The name of the language.
    pub language: String,
    /// That of the container.
    pub name: String,
}

/// Where a container can take texts from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct TextSyncSources {
    pub container: u32,
    pub sources: Vec<TextSyncSource>,
}

/// For the menus of all containers, which can't wait for an answer about one (`DisplaySyncOptions`).
fn sources(project: &Project, (): ()) -> Result<Vec<TextSyncSources>> {
    let primary = primary_language_of(project)?;
    let only_primary = project.shared.get::<Settings>().text_editor.TextEditor_Language_Sync_Display_Primary_Only;
    let (words, mut names) = (words(project), Names::new(project));
    let containers = project.parts.get::<TextBanks>()?.primary.containers();
    let mut all = Vec::new();
    for own in containers {
        let others = containers.iter().filter(|other| is_twin(own, other));
        let source = |other: &Container| {
            Ok(TextSyncSource {
                container: other.id,
                language: words.get(language_key(other.language)).to_owned(),
                name: names.container(other)?,
            })
        };
        let sources = others.filter(|other| !only_primary || other.language == primary).map(source);
        all.push(TextSyncSources { container: own.id, sources: sources.collect::<Result<_>>()? });
    }
    Ok(all)
}

/// The same file for another language.
pub(super) fn is_twin(a: &Container, b: &Container) -> bool {
    a.language != b.language && a.file.name == b.file.name && a.folder == b.folder
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct SyncTexts {
    pub view: u32,
    pub source: TextContainerCategory,
    pub targets: Vec<TextContainerCategory>,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "SyncTextsFrom")]
pub struct SyncFrom {
    pub view: u32,
    /// The container to bring texts into.
    pub target: u32,
    /// That to take them from.
    pub source: u32,
    /// Only for this file, and those that belong to it when entries are edited together.
    pub fmg: Option<DocId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "SyncedTexts")]
pub struct Synced {
    pub added: usize,
    pub changed: usize,
    /// What was done to each container, and what couldn't be.
    pub messages: Vec<String>,
}

fn run(cx: &TaskContext, args: SyncTexts) -> Result<Synced> {
    let words = cx.shared().get::<Localization>();
    cx.title(words.get("TEXT_Tools_Language_Sync"));
    if args.source == TextContainerCategory::None {
        return Err(AppError::invalid(words.get("TEXT_LanguageSync_No_Source_Language")));
    }
    let pairs = cx.read(|project| {
        let containers = project.parts.get::<TextBanks>()?.primary.containers();
        let sources = containers.iter().filter(|container| container.language == args.source);
        let wanted = &args.targets;
        let targets = |source| {
            let is_wanted = move |target: &&Container| wanted.contains(&target.language) && is_twin(source, target);
            containers.iter().filter(is_wanted).map(|target| (target.id, source.id))
        };
        Ok(sources.flat_map(targets).collect::<Vec<_>>())
    })?;
    sync(cx, args.view, pairs, None)
}

fn run_from(cx: &TaskContext, args: SyncFrom) -> Result<Synced> {
    sync(cx, args.view, vec![(args.target, args.source)], args.fmg)
}

/// Pairs of a target and a source.
fn sync(cx: &TaskContext, view: u32, pairs: Vec<(u32, u32)>, only: Option<DocId>) -> Result<Synced> {
    let mut containers: Vec<_> = pairs.iter().flat_map(|(target, source)| [*target, *source]).collect();
    containers.sort_unstable();
    containers.dedup();
    read_all(cx, &containers)?;
    cx.edit(|project| {
        use sb_edit::Edit;
        project.take_back()?;
        let (mut new, mut texts, mut messages) = (Vec::new(), Vec::new(), Vec::new());
        for (target, source) in &pairs {
            plan(project, *target, *source, only, &mut new, &mut texts, &mut messages)?;
        }
        let name = words(project).get("TEXT_Tools_Language_Sync").to_owned();
        let (added, changed) = change(project, view, &name, new, texts)?;
        for message in &messages {
            tracing::info!("{message}");
        }
        Ok(Synced { added, changed, messages })
    })
}

/// `SyncLanguage`. What is new or changed is so compared with the game in the language of the source.
fn plan(
    project: &Project,
    target: u32,
    source: u32,
    only: Option<DocId>,
    new: &mut Vec<NewEntry>,
    texts: &mut Vec<(u32, Option<String>)>,
    messages: &mut Vec<String>,
) -> Result<()> {
    let (banks, words, settings) =
        (project.parts.get::<TextBanks>()?, words(project), project.shared.get::<Settings>());
    let settings = &settings.text_editor;
    let found = |id: u32| banks.primary.container(id).filter(|container| container.is_read());
    let (Some(target), Some(source)) = (found(target), found(source)) else { return Ok(()) };
    let only: Option<HashSet<DocId>> = match only.and_then(|fmg| banks.doc(fmg)) {
        Some(fmg) => Some(group_fmgs(project, fmg)?.iter().map(|fmg| fmg.id).chain([fmg.id]).collect()),
        None if only.is_some() => return Ok(()),
        None => None,
    };
    let source_language = words.get(language_key(source.language));
    let before = (new.len(), texts.len());
    for own in target.fmgs().iter().filter(|fmg| only.as_ref().is_none_or(|only| only.contains(&fmg.id))) {
        let Some(from) = source.fmg(own.fmg_id) else { continue };
        let Some(diff) = banks.diff(from.id) else {
            messages.push(words.format("TEXT_LanguageSync_No_Vanilla_Source", &[&from.name, &source_language]));
            continue;
        };
        let mut seen = HashSet::new();
        for (entry, uid) in from.entries().iter().zip(from.uids()) {
            // Of several with an ID the first one counts, here and there
            if !seen.insert(entry.id) {
                continue;
            }
            let is_new = diff.added.contains(uid);
            let is_wanted = match () {
                () if is_new => settings.TextEditor_LanguageSync_IncludeUniqueEntries,
                () if diff.modified.contains(uid) => settings.TextEditor_LanguageSync_IncludeModifiedEntries,
                () => settings.TextEditor_LanguageSync_IncludeDefaultEntries,
            };
            if !is_wanted {
                continue;
            }
            match own.first_with_id(entry.id) {
                Some(index) => {
                    let text = SetTexts::to_translate(project, entry.text.clone());
                    if own.entries()[index].text != text {
                        texts.push((own.uids()[index], text));
                    }
                }
                None if is_new => new.push(NewEntry { fmg: own.id, id: entry.id, text: entry.text.clone() }),
                None => {}
            }
        }
    }
    let language = words.get(language_key(target.language));
    let (added, changed) = (new.len() - before.0, texts.len() - before.1);
    let counts = words.format(
        "TEXT_LanguageSync_Sync_Operation_Counts",
        &[&language, &&*target.file.name, &source_language, &added, &changed],
    );
    messages.push(counts);
    Ok(())
}
