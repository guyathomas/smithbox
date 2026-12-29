//! Taking over the texts of another project, a mod or an export (`TextMerge.cs`): a comparison of three sides, and one step of
//! undo for what the user takes. Package `script-text-merge` (tauri/docs/packages/script-text-merge.md).

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;

use sb_contract::list::{ListContent, ListSelection};
use sb_contract::{
    AppError, Description, DocId, HistoryId, ListRow, ListSource, Project, Registry, Result, TaskContext,
};
use sb_core::app_host;
use sb_core::merge::{
    is_outdated, mod_folder, other_project, ChooseMerge, IncludeMerge, MergeChoice, MergeConflicts, MergeFrom,
    MergeKind, MergeNotice, MergeRows, MergeState, OfMerge, Plan, Plans,
};
use sb_edit::Edit;
use sb_project::project_model::{FileKind, ProjectModel};
use sb_scripts::fmg::Entry;
use sb_settings::{Localization, Settings, TextContainerCategory};
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use ts_rs::TS;

use super::stored_files::read_file;
use super::sync::is_twin;
use super::{change, first_line, read_all, words, Names};
use crate::text_core::{
    add_other, language_key, language_name, language_named, primary_language_of, AddEntries, Container, DeleteEntries,
    FmgDoc, NewEntry, SetTexts, StoredFmgContainer, TextBank, TextBanks,
};
use crate::ui::{OfView, TextViews};

pub(super) fn register(r: &mut Registry) {
    r.query("text/merge/languages", languages);
    r.task("text/merge/analyse", |cx, args: AnalyseMerge| analyse(&cx, args));
    r.query("text/merge/state", |project, args: OfView| {
        find(project, args.view).map(|merge| merge.state(project)).transpose()
    });
    r.edit("text/merge/choose", |project, args: ChooseMerge| {
        known(project, args.view, args.run)?.choose(args.items.as_deref(), args.choice)
    });
    r.edit("text/merge/include", |project, args: IncludeMerge| {
        known(project, args.view, args.run)?.include(args.group, args.included);
        Ok(())
    });
    r.edit("text/merge/clear", |project, args: OfView| {
        forget(project, args.view);
        Ok(())
    });
    r.edit("text/merge/apply", apply);
    r.list("text/merge", Arc::new(Rows));
    r.task("text/merge/gaps", |cx, args: OfView| find_gaps(&cx, args.view));
    r.task("text/merge/fill", |cx, args: OfView| fill(&cx, args.view));
}

/// A language that the project has texts for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "TextMergeLanguage")]
pub struct Language {
    pub category: TextContainerCategory,
    /// How the setting `TextEditor_Merge_Languages` has it, separated by commas.
    pub key: String,
    pub name: String,
    /// Whether it is merged, by the setting. Without one it is the primary language.
    pub chosen: bool,
    pub primary: bool,
}

fn languages(project: &Project, (): ()) -> Result<Vec<Language>> {
    let (words, primary) = (words(project), primary_language_of(project)?);
    let settings = project.shared.get::<Settings>();
    let saved = settings.text_editor.TextEditor_Merge_Languages.split(',');
    let mut chosen: Vec<_> = saved.filter_map(|name| language_named(name.trim())).collect();
    if chosen.is_empty() {
        chosen.push(primary);
    }
    let mut all: Vec<_> =
        project.parts.get::<TextBanks>()?.primary.containers().iter().map(|container| container.language).collect();
    all.dedup();
    let language = |category: TextContainerCategory| Language {
        category,
        key: language_name(category).to_owned(),
        name: words.get(language_key(category)).to_owned(),
        chosen: chosen.contains(&category),
        primary: category == primary,
    };
    Ok(all.into_iter().map(language).collect())
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "AnalyseTextMerge")]
pub struct AnalyseMerge {
    pub view: u32,
    pub from: MergeFrom,
    /// Doesn't count for a file, which says itself what it is for.
    pub languages: Vec<TextContainerCategory>,
    pub conflicts: MergeConflicts,
}

/// An FMG of the project.
struct File {
    container: u32,
    fmg: DocId,
}

/// An entry that isn't the same on both sides.
struct Text {
    id: i32,
    /// That of the project, with its text at the time of the analysis.
    mine: Option<(u32, Option<String>)>,
    theirs: Option<Option<String>>,
    vanilla: Option<Option<String>>,
}

/// An ID and the text that the other side has for it.
type Their<'a> = (i32, &'a Option<String>);
type Difference = (MergeKind, MergeChoice, Text);

struct Merge {
    plan: Plan<File, Text>,
    /// Entries that they left as the game has them, so that those of the project stay.
    untouched: usize,
    without_vanilla: usize,
    /// What the project has no place for.
    unmatched: Vec<String>,
    not_read: Vec<String>,
}

/// The entries that the last merge of a view added.
struct Added(Vec<u32>);

pub(super) fn forget(project: &mut Project, view: u32) {
    Plans::<Merge>::remove(project, view);
    Plans::<Added>::remove(project, view);
}

pub(super) fn forget_all(project: &mut Project) {
    project.parts.remove::<Plans<Merge>>();
    project.parts.remove::<Plans<Added>>();
}

fn find(project: &Project, view: u32) -> Option<&Merge> {
    Plans::find(project, view)
}

fn known(project: &mut Project, view: u32, run: u32) -> Result<&mut Plan<File, Text>> {
    let error = is_outdated(project);
    let merge = Plans::<Merge>::find_mut(project, view).filter(|merge| merge.plan.run == run);
    merge.map(|merge| &mut merge.plan).ok_or(error)
}

/// So many names are shown when the mouse is on a line. The log has all.
const MOST_NAMES: usize = 30;

impl Merge {
    fn state(&self, project: &Project) -> Result<MergeState> {
        let words = words(project);
        let counts = self.plan.counts();
        let summary = words.format(
            "TEXT_TextMerge_Plan_Summary",
            &[&self.plan.source, &counts.added, &counts.changed, &counts.conflicts, &counts.removed, &self.untouched],
        );
        let shown = |names: &[String]| {
            let mut shown = names.iter().take(MOST_NAMES).cloned().collect::<Vec<_>>();
            if names.len() > MOST_NAMES {
                shown.push(words.format("TEXT_TextMerge_Plan_Unmatched_More", &[&(names.len() - MOST_NAMES)]));
            }
            shown.join("\n")
        };
        let mut notices = Vec::new();
        if self.without_vanilla > 0 {
            let text = words.format("TEXT_TextMerge_Plan_No_Vanilla", &[&self.without_vanilla]);
            notices.push(MergeNotice { text, details: String::new() });
        }
        for (names, text, details) in [
            (&self.unmatched, "TEXT_TextMerge_Plan_Unmatched", "TEXT_TextMerge_Plan_Unmatched_TT"),
            (&self.not_read, "MERGE_Not_Read", "MERGE_Not_Read_TT"),
        ] {
            if !names.is_empty() {
                let details = words.format(details, &[&shown(names)]);
                notices.push(MergeNotice { text: words.format(text, &[&names.len()]), details });
            }
        }
        let (banks, mut names) = (project.parts.get::<TextBanks>()?, Names::new(project));
        self.plan.state(summary, notices, |file, counts| {
            let place = banks.primary.container(file.container).zip(banks.doc(file.fmg));
            let (container, fmg) = place.ok_or_else(|| is_outdated(project))?;
            let language = words.get(language_key(container.language));
            let name = format!("{language} - {} - {}", names.container(container)?, names.file(container, fmg)?);
            let counts: [&dyn sb_settings::localization::Argument; 5] =
                [&name, &counts.added, &counts.changed, &counts.conflicts, &counts.removed];
            Ok(words.format("TEXT_TextMerge_Group_Label", &counts))
        })
    }
}

/// The other side.
enum Side {
    /// The name of a bank in [`TextBanks::others`].
    Bank(String),
    /// With the container for it, when it doesn't say itself.
    Export(StoredFmgContainer, Option<u32>),
}

fn analyse(cx: &TaskContext, args: AnalyseMerge) -> Result<()> {
    let words = cx.shared().get::<Localization>();
    cx.title(words.get("TEXT_TextMerge_Analysing"));
    // Two views can be at it at the same time
    let bank = format!(
        "merge {}",
        cx.edit(|project| {
            forget(project, args.view);
            Ok(project.new_id())
        })?
    );
    let result = compare(cx, &args, &bank);
    // The plan has a copy of all it needs
    cx.uncancellable().edit(|project| {
        if let Ok(banks) = project.parts.get_mut::<TextBanks>() {
            banks.remove_other(&bank);
        }
        let merge = result?;
        // The view can have been closed meanwhile
        project.parts.get::<TextViews>()?.get(args.view)?;
        let counts = merge.plan.counts();
        let done = words.format(
            "TEXT_TextMerge_Log_Analysed",
            &[&merge.plan.source, &counts.added, &counts.changed, &counts.conflicts, &counts.removed],
        );
        tracing::info!("{done}");
        if !merge.unmatched.is_empty() {
            let names = merge.unmatched.join(", ");
            tracing::warn!("{}", words.format("TEXT_TextMerge_Log_Unmatched", &[&merge.unmatched.len(), &names]));
        }
        Plans::insert(project, args.view, merge);
        Ok(())
    })
}

fn compare(cx: &TaskContext, args: &AnalyseMerge, bank: &str) -> Result<Merge> {
    let (source, side) = open(cx, args, bank)?;
    cx.progress(2, 10)?;
    let pairs = cx.read(|project| side.pairs(project, &args.languages))?;
    let wanted: Vec<_> = pairs.iter().flat_map(|(mine, theirs)| [Some(*mine), *theirs]).flatten().collect();
    read_all(cx, &wanted)?;
    cx.progress(8, 10)?;

    let choice = args.conflicts.choice();
    let (mut files, mut untouched, mut without_vanilla) = (Vec::new(), 0, 0);
    let (mut not_read, mut matched) = (Vec::new(), HashSet::new());
    // One after another, so that edits don't wait for all of them
    for (mine, theirs) in &pairs {
        cx.check()?;
        cx.read(|project| {
            let banks = project.parts.get::<TextBanks>()?;
            let Some(own) = banks.primary.container(*mine) else { return Ok(()) };
            let other = theirs.and_then(|id| side.bank(banks)?.container(id));
            if !own.is_read() || other.is_some_and(|other| !other.is_read()) {
                not_read.push(place(own));
                return Ok(());
            }
            for fmg in own.fmgs() {
                let Some(theirs) = side.entries(other, fmg, &mut matched) else { continue };
                let vanilla = banks.vanilla_doc(fmg);
                without_vanilla += usize::from(vanilla.is_none());
                let (found, same) = differences(fmg, theirs, vanilla, matches!(side, Side::Bank(_)), choice);
                untouched += same;
                files.push((File { container: own.id, fmg: fmg.id }, found));
            }
            Ok(())
        })?;
    }
    cx.read(|project| {
        let unmatched = side.unmatched(project.parts.get::<TextBanks>()?, &args.languages, &matched);
        let plan = Plan::new(project, source, files);
        Ok(Merge { plan, untouched, without_vanilla, unmatched, not_read })
    })
}

/// Finds the other side, and what to call it.
fn open(cx: &TaskContext, args: &AnalyseMerge, bank: &str) -> Result<(String, Side)> {
    let words = cx.shared().get::<Localization>();
    let name_of = |path: &str| Path::new(path).file_name().unwrap_or_default().to_string_lossy().into_owned();
    match &args.from {
        MergeFrom::Project { guid } => {
            let model = other_project(cx, guid)?;
            add_other(cx, bank, &model.files, model.locator.list(FileKind::Texts))?;
            Ok((model.descriptor.project_name.clone(), Side::Bank(bank.to_owned())))
        }
        MergeFrom::Folder { path } => {
            let model = cx.read(|project| project.parts.get::<ProjectModel>().cloned())?;
            // Texts that only the mod has can't be merged, so the files of this project are the ones to look for
            let list = model.locator.list(FileKind::Texts);
            let text = app_host::text(cx.shared());
            let found =
                mod_folder(Path::new(path), &text, |files| list.iter().any(|file| files.fs().exists(&file.path)))?;
            let none = || AppError::refused(words.format("TEXT_TextMerge_Log_Folder_No_Text", &[path]));
            let (root, files) = found.ok_or_else(none)?;
            let root = root.to_string_lossy().into_owned();
            tracing::info!("{}", words.format("TEXT_TextMerge_Log_Folder_Root", &[&root]));
            let there: Vec<_> = list.iter().filter(|file| files.fs().exists(&file.path)).cloned().collect();
            add_other(cx, bank, &files, &there)?;
            Ok((name_of(&root), Side::Bank(bank.to_owned())))
        }
        MergeFrom::File { path } => {
            let stored = read_file(Path::new(path))?;
            let invalid = || AppError::refused(words.format("TEXT_TextMerge_Log_Json_Invalid", &[path]));
            let stored = stored.ok_or_else(invalid)?;
            if stored.source_container.as_ref().is_some_and(|name| !name.is_empty()) {
                return Ok((name_of(path), Side::Export(stored, None)));
            }
            let selected = cx.read(|project| {
                let view = project.parts.get::<TextViews>()?.get(args.view)?;
                Ok(view.container(project)?.map(|container| (container.id, container.file.name.to_string())))
            })?;
            let missing = || AppError::refused(words.format("TEXT_TextMerge_Log_Json_No_Container", &[path]));
            let (container, name) = selected.ok_or_else(missing)?;
            tracing::warn!("{}", words.format("TEXT_TextMerge_Log_Json_Selected_Container", &[&name]));
            Ok((name_of(path), Side::Export(stored, Some(container))))
        }
    }
}

fn place(container: &Container) -> String {
    format!("{} - {}", language_name(container.language), container.file.name)
}

impl Side {
    fn bank<'a>(&self, banks: &'a TextBanks) -> Option<&'a TextBank> {
        let Self::Bank(name) = self else { return None };
        banks.others.iter().find(|bank| bank.name() == name)
    }

    /// The containers of the project that the other side has something for, with its own.
    fn pairs(&self, project: &Project, languages: &[TextContainerCategory]) -> Result<Vec<(u32, Option<u32>)>> {
        let banks = project.parts.get::<TextBanks>()?;
        let own = banks.primary.containers().iter();
        Ok(match self {
            Self::Bank(_) => {
                let bank = self.bank(banks).ok_or_else(AppError::cancelled)?;
                let wanted = own.filter(|own| languages.contains(&own.language));
                wanted.filter_map(|own| Some((own.id, Some(bank.twin(own, own.language)?.id)))).collect()
            }
            Self::Export(_, Some(container)) => vec![(*container, None)],
            Self::Export(stored, None) => {
                let (name, language) = (stored.source_container.as_deref(), stored.source_category.as_deref());
                // One that doesn't say the language is for all of them
                let language = language.filter(|language| !language.is_empty());
                let is_it = |own: &&Container| {
                    name == Some(&*own.file.name) && language.is_none_or(|one| one == language_name(own.language))
                };
                own.filter(is_it).map(|own| (own.id, None)).collect()
            }
        })
    }

    /// Their version of an FMG. Notes which one of an export it was.
    fn entries<'a>(
        &'a self,
        other: Option<&'a Container>,
        fmg: &FmgDoc,
        matched: &mut HashSet<usize>,
    ) -> Option<Vec<Their<'a>>> {
        let Self::Export(stored, _) = self else {
            let entries = other?.fmg(fmg.fmg_id)?.entries().iter();
            return Some(entries.map(|entry| (entry.id, &entry.text)).collect());
        };
        stored.fmg_wrappers.iter().flatten().enumerate().find_map(|(at, stored)| {
            let has_name = stored.name.as_ref().is_some_and(|name| !name.is_empty() && *name != fmg.name);
            let entries = stored.fmg.as_ref()?.entries.as_deref()?;
            (stored.id == fmg.fmg_id && !has_name).then(|| {
                matched.insert(at);
                entries.iter().map(|entry| (entry.id, &entry.text)).collect()
            })
        })
    }

    /// Files and FMGs that only they have. A save writes the FMGs that are in a container already and the games look for fixed
    /// IDs, so these can't be merged.
    fn unmatched(
        &self,
        banks: &TextBanks,
        languages: &[TextContainerCategory],
        matched: &HashSet<usize>,
    ) -> Vec<String> {
        let mut names = Vec::new();
        match self {
            Self::Bank(_) => {
                let theirs = self.bank(banks).map(TextBank::containers).unwrap_or_default().iter();
                for theirs in theirs.filter(|theirs| languages.contains(&theirs.language)) {
                    let Some(own) = banks.primary.twin(theirs, theirs.language) else {
                        names.push(place(theirs));
                        continue;
                    };
                    let missing = theirs.fmgs().iter().filter(|fmg| own.is_read() && own.fmg(fmg.fmg_id).is_none());
                    names.extend(missing.map(|fmg| format!("{} - {} ({})", place(theirs), fmg.name, fmg.fmg_id)));
                }
            }
            Self::Export(stored, container) => {
                let own = container.and_then(|id| banks.primary.container(id)).map(|own| own.file.name.to_string());
                let container = own.or_else(|| stored.source_container.clone()).unwrap_or_default();
                for (at, stored) in stored.fmg_wrappers.iter().flatten().enumerate() {
                    if !matched.contains(&at) && stored.fmg.as_ref().is_some_and(|fmg| fmg.entries.is_some()) {
                        let name = stored.name.as_deref().unwrap_or_default();
                        names.push(format!("{container} - {name} ({})", stored.id));
                    }
                }
            }
        }
        names
    }
}

/// An entry without a text and one with an empty text are the same in the game.
fn norm(text: &Option<String>) -> &str {
    text.as_deref().unwrap_or_default()
}

/// `PlanFmg`. Of several entries with an ID the first one counts on every side. Also gives how many they left as they are in the
/// game. `is_whole` is whether an entry that they don't have was deleted by them.
fn differences(
    mine: &FmgDoc,
    theirs: Vec<Their>,
    vanilla: Option<&FmgDoc>,
    is_whole: bool,
    conflict: MergeChoice,
) -> (Vec<Difference>, usize) {
    let (mut found, mut untouched) = (Vec::new(), 0);
    let own = |id| {
        let index = mine.first_with_id(id)?;
        Some((mine.uids()[index], mine.entries()[index].text.clone()))
    };
    let of_game = |id| vanilla.and_then(|vanilla| Some(&vanilla.entries()[vanilla.first_with_id(id)?].text));
    let mut seen = HashSet::new();
    for (id, their) in theirs {
        if !seen.insert(id) {
            continue;
        }
        let (own, game) = (own(id), of_game(id));
        if own.as_ref().is_some_and(|(_, text)| norm(text) == norm(their)) {
            continue;
        }
        if game.is_some_and(|game| norm(game) == norm(their)) {
            untouched += 1;
            continue;
        }
        let kind = match (&own, game) {
            (None, None) => MergeKind::Added,
            (Some((_, text)), Some(game)) if norm(text) == norm(game) => MergeKind::Changed,
            _ => MergeKind::Conflict,
        };
        let choice = if kind == MergeKind::Conflict { conflict } else { MergeChoice::Theirs };
        let text = Text { id, mine: own, theirs: Some(their.clone()), vanilla: game.cloned() };
        found.push((kind, choice, text));
    }
    // A mod seldom means to delete a text of the game, and something may still use it
    for game in vanilla.filter(|_| is_whole).into_iter().flat_map(|vanilla| vanilla.entries()) {
        if !seen.insert(game.id) {
            continue;
        }
        if let Some(own) = own(game.id) {
            let text = Text { id: game.id, mine: Some(own), theirs: None, vanilla: Some(game.text.clone()) };
            found.push((MergeKind::Removed, MergeChoice::Mine, text));
        }
    }
    found.sort_by_key(|(_, _, text)| text.id);
    (found, untouched)
}

/// What a merge did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "MergedTexts")]
pub struct Merged {
    /// Entries that are new, for which `text/merge/gaps` looks at the other languages.
    pub added: usize,
    /// What to say about it.
    pub messages: Vec<String>,
}

fn apply(project: &mut Project, args: OfMerge) -> Result<Merged> {
    project.take_back()?;
    let words = words(project);
    if known(project, args.view, args.run)?.unresolved() > 0 {
        return Err(AppError::refused(words.get("MERGE_Unresolved_First")));
    }
    let Some(merge) = find(project, args.view) else { return Err(is_outdated(project)) };
    let banks = project.parts.get::<TextBanks>()?;
    let (mut new, mut texts, mut gone) = (Vec::new(), Vec::new(), Vec::new());
    let (mut added, mut changed, mut conflicts, mut stale, mut files) = (0, 0, 0, 0, HashSet::new());
    for (file, item) in merge.plan.taken() {
        let Text { id, mine, theirs, .. } = &item.of;
        // Renumbering keeps the UID. Match the same first occurrence of the reviewed ID as in differences.
        let is_same = banks.doc(file.fmg).is_some_and(|fmg| match (mine, fmg.first_with_id(*id)) {
            (Some((entry, text)), Some(index)) => fmg.uids()[index] == *entry && fmg.entries()[index].text == *text,
            (None, None) => true,
            _ => false,
        });
        if !is_same {
            stale += 1;
            continue;
        }
        match (mine, theirs) {
            (Some((entry, _)), Some(text)) => texts.push((*entry, text.clone())),
            (Some((entry, _)), None) => gone.push(*entry),
            (None, text) => new.push(NewEntry { fmg: file.fmg, id: *id, text: text.clone().flatten() }),
        }
        match item.kind {
            MergeKind::Added => added += 1,
            MergeKind::Changed => changed += 1,
            MergeKind::Conflict => conflicts += 1,
            MergeKind::Removed => {}
        }
        files.insert(file.fmg);
    }
    let source = merge.plan.source.clone();
    let summary = words.format(
        "TEXT_TextMerge_Log_Summary",
        &[&added, &changed, &conflicts, &merge.plan.kept(), &gone.len(), &merge.untouched, &files.len()],
    );
    let entries = merge_step(project, args.view, new, texts, gone)?;

    let mut messages = vec![words.format("TEXT_TextMerge_Log_Merged_Text_PASS", &[&source]), summary];
    messages.iter().for_each(|message| tracing::info!("{message}"));
    if stale > 0 {
        messages.push(words.format("TEXT_TextMerge_Log_Stale", &[&stale]));
        tracing::warn!("{}", messages[2]);
    }
    forget(project, args.view);
    let added = entries.len();
    Plans::insert(project, args.view, Added(entries));
    Ok(Merged { added, messages })
}

/// All of it as one step of undo. Gives the entries that are new.
fn merge_step(
    project: &mut Project,
    view: u32,
    new: Vec<NewEntry>,
    texts: Vec<(u32, Option<String>)>,
    gone: Vec<u32>,
) -> Result<Vec<u32>> {
    let history = HistoryId { editor: "text", view };
    let description = Description::new(words(project).get("TEXT_Tools_Text_Merge").to_owned());
    let mut entries = Vec::new();
    project.group(history, description, |project| {
        if let Some(action) = AddEntries::new(project, new)? {
            entries = action.entries();
            project.execute(history, Box::new(action.shown_in(view)))?;
        }
        if let Some(action) = SetTexts::new(project, texts)? {
            project.execute(history, Box::new(action.shown_in(view)))?;
        }
        if let Some(action) = DeleteEntries::new(project, gone)? {
            project.execute(history, Box::new(action.shown_in(view)))?;
        }
        Ok(())
    })?;
    Ok(entries)
}

/// `text/merge` with [`MergeRows`]. The cells of a row after those of every merge: the ID, the first line of the text, and the
/// texts of the game, of the project and of the other side.
struct Rows;

impl Rows {
    fn plan<'a>(project: &'a Project, args: &MergeRows) -> Option<&'a Plan<File, Text>> {
        find(project, args.view).map(|merge| &merge.plan).filter(|plan| plan.run == args.run)
    }
}

impl ListSource for Rows {
    fn build(&self, project: &Project, args: &Json) -> Result<ListContent> {
        let args = MergeRows::parse(args)?;
        let rows = Self::plan(project, &args).map(|plan| plan.rows(&args)).unwrap_or_default();
        Ok(ListContent { rows, docs: Vec::new() })
    }

    fn rows(&self, project: &Project, args: &Json, ids: &[u32]) -> Result<Vec<ListRow>> {
        let args = MergeRows::parse(args)?;
        let words = words(project);
        let plan = Self::plan(project, &args);
        let shown = project.parts.get::<TextViews>()?.get(args.view)?.active(project)?;
        let whole = |text: Option<&Option<String>>| match text {
            Some(text) => text.clone().unwrap_or_else(|| "<null>".to_owned()),
            None => words.get("TEXT_TextMerge_Row_Missing").to_owned(),
        };
        let row = |id: &u32| {
            let Some(item) = plan.and_then(|plan| plan.item(args.group, *id)) else { return ListRow::gone(*id) };
            let Text { id: entry, mine, theirs, vanilla } = &item.of;
            let mine_text = mine.as_ref().map(|(_, text)| text);
            let first = first_line(theirs.as_ref().or(mine_text).and_then(|text| text.as_deref()));
            let texts = [whole(vanilla.as_ref()), whole(mine_text), whole(theirs.as_ref())];
            let is_shown = shown.is_some() && mine.as_ref().map(|(entry, _)| *entry) == shown;
            let cells = item.cells([entry.to_string(), first].into_iter().chain(texts));
            ListRow { selected: is_shown, active: is_shown, ..ListRow::new(*id, cells) }
        };
        Ok(ids.iter().map(row).collect())
    }

    /// What typing in the list searches.
    fn text(&self, project: &Project, args: &Json, id: u32) -> Result<String> {
        let args = MergeRows::parse(args)?;
        let item = Self::plan(project, &args).and_then(|plan| plan.item(args.group, id));
        Ok(item.map(|item| item.of.id.to_string()).unwrap_or_default())
    }

    /// Shows the entry, or the file for one that the project doesn't have.
    fn select(&self, project: &mut Project, args: &Json, selection: ListSelection) -> Result<()> {
        let args = MergeRows::parse(args)?;
        let Some(row) = selection.active.or(selection.ids.first().copied()) else { return Ok(()) };
        let Some(plan) = Self::plan(project, &args) else { return Err(is_outdated(project)) };
        let place = plan.group(args.group).zip(plan.item(args.group, row));
        let Some((container, fmg, id)) = place.map(|(group, item)| (group.of.container, group.of.fmg, item.of.id))
        else {
            return Ok(());
        };
        // Also one that was added since, by this merge or by hand
        let fmgs = project.parts.get::<TextBanks>()?.doc(fmg);
        if let Some(entry) = fmgs.and_then(|fmg| Some(fmg.uids()[fmg.first_with_id(id)?])) {
            return TextViews::reveal_entry(project, args.view, entry);
        }
        let view = project.parts.get::<TextViews>()?.get(args.view)?;
        let is_open = view.fmg(project)?.is_some_and(|shown| shown.id == fmg);
        if is_open {
            return Ok(());
        }
        if view.container_id() != Some(container) {
            TextViews::select_container(project, args.view, container)?;
        }
        TextViews::select_fmg(project, args.view, fmg)
    }
}

/// How much of what a merge added the other languages don't have.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "TextMergeGaps")]
pub struct Gaps {
    pub entries: usize,
    pub gaps: usize,
}

/// The files of the other languages for the entries that the last merge added. Those that were undone since don't count.
fn read_twins(cx: &TaskContext, view: u32) -> Result<()> {
    let twins = cx.read(|project| {
        let banks = project.parts.get::<TextBanks>()?;
        let containers = banks.primary.containers();
        let added = Plans::<Added>::find(project, view).map(|added| added.0.as_slice()).unwrap_or_default();
        let own: HashSet<_> =
            added.iter().filter_map(|entry| Some(banks.container_of(banks.find(*entry)?.0.id)?.id)).collect();
        let own: Vec<_> = containers.iter().filter(|container| own.contains(&container.id)).collect();
        let is_wanted = |other: &&Container| own.iter().any(|own| is_twin(own, other));
        Ok(containers.iter().filter(is_wanted).map(|other| other.id).collect::<Vec<_>>())
    })?;
    read_all(cx, &twins)
}

/// The missing ones, with the texts as they are now, and how many entries they are of.
fn gaps(project: &Project, view: u32) -> Result<(usize, Vec<NewEntry>)> {
    let banks = project.parts.get::<TextBanks>()?;
    let added = Plans::<Added>::find(project, view).map(|added| added.0.as_slice()).unwrap_or_default();
    let (mut entries, mut missing, mut seen) = (0, Vec::new(), HashSet::new());
    let mut twins: HashMap<u32, Vec<&Container>> = HashMap::new();
    for entry in added {
        let Some((fmg, index)) = banks.find(*entry) else { continue };
        let Some(own) = banks.container_of(fmg.id) else { continue };
        entries += 1;
        let Entry { id, text } = &fmg.entries()[index];
        let twins = twins
            .entry(own.id)
            .or_insert_with(|| banks.primary.containers().iter().filter(|other| is_twin(own, other)).collect());
        for other in twins.iter().filter_map(|other| other.fmg(fmg.fmg_id)) {
            if !other.has_id(*id) && seen.insert((other.id, *id)) {
                // The mark is for something to translate
                let text = match text.as_deref().unwrap_or_default().is_empty() {
                    true => text.clone(),
                    false => SetTexts::to_translate(project, text.clone()),
                };
                missing.push(NewEntry { fmg: other.id, id: *id, text });
            }
        }
    }
    Ok((entries, missing))
}

/// Null when there is nothing to offer.
fn find_gaps(cx: &TaskContext, view: u32) -> Result<Option<Gaps>> {
    read_twins(cx, view)?;
    let (entries, missing) = cx.read(|project| gaps(project, view))?;
    Ok((!missing.is_empty()).then_some(Gaps { entries, gaps: missing.len() }))
}

/// Gives what to say about it.
fn fill(cx: &TaskContext, view: u32) -> Result<String> {
    read_twins(cx, view)?;
    cx.edit(|project| {
        project.take_back()?;
        let (_, missing) = gaps(project, view)?;
        let words = words(project);
        let (added, _) = change(project, view, words.get("TEXT_TextMerge_Action_Fill"), missing, Vec::new())?;
        Plans::<Added>::remove(project, view);
        let message = words.format("TEXT_TextMerge_Log_Filled", &[&added]);
        tracing::info!("{message}");
        Ok(message)
    })
}
