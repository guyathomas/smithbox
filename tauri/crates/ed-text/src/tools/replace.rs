//! Global Text Replacement (`GlobalTextReplacement.cs`): what a pattern would change, first as a list to choose from.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use sb_contract::list::{ListContent, ListSelection};
use sb_contract::{AppError, DocId, ListRow, ListSource, Part, Project, Registry, Result, TaskContext};
use sb_core::pattern::{Clock, PatternError, Replacer};
use sb_settings::Localization;
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use ts_rs::TS;

use super::search::{docs, read_searched, ListArgs};
use super::{change, entry_row, first_line, parsed, show_clicked, words, Names};
use crate::text_core::{searched_id, SearchIn, SearchMatch, TextBanks};
use crate::ui::{OfView, TextViews};

pub(super) fn register(r: &mut Registry) {
    r.task("text/replace/preview", |cx, args: PreviewReplacement| preview(&cx, args));
    r.query("text/replace/state", |project, args: OfView| Ok(last(project, args.view).map(Last::state)));
    r.edit("text/replace/include", include);
    r.edit("text/replace/clear", |project, args: OfView| {
        forget(project, args.view);
        Ok(())
    });
    r.edit("text/replace/apply", apply);
    r.list("text/replace", Arc::new(Results));
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "TextReplacement")]
pub struct Replacement {
    /// A regular expression of .NET.
    pub pattern: String,
    /// `$1`, `${name}`, `$&` and so on stand for what was found.
    pub with: String,
    pub within: SearchIn,
    /// With `Id` the pattern is the ID of the entries to change, and is also looked for in their texts.
    pub by: SearchMatch,
    pub ignore_case: bool,
    /// `^` and `$` are the ends of a line.
    pub multi_line: bool,
    /// `.` is also a line break.
    pub single_line: bool,
    /// Spaces in the pattern don't count, and `#` begins a comment.
    pub ignore_space: bool,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "PreviewTextReplacement")]
pub struct PreviewReplacement {
    pub view: u32,
    pub replacement: Replacement,
}

/// The preview of a view.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "TextReplacementState")]
pub struct ReplacementState {
    /// For the list `text/replace`. Each preview has another.
    pub run: u32,
    /// What it was made with, and what is applied.
    pub replacement: Replacement,
    pub found: usize,
    /// How many of them are going to be changed.
    pub included: usize,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "IncludeTexts")]
pub struct Include {
    pub view: u32,
    pub run: u32,
    /// Null for all.
    pub entries: Option<Vec<u32>>,
    pub included: bool,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "OfTextReplacement")]
pub struct OfReplacement {
    pub view: u32,
    pub run: u32,
}

struct Last {
    run: u32,
    replacement: Replacement,
    replacer: Arc<Replacer>,
    found: Vec<(DocId, u32)>,
    left_out: HashSet<u32>,
}

impl Last {
    fn state(&self) -> ReplacementState {
        ReplacementState {
            run: self.run,
            replacement: self.replacement.clone(),
            found: self.found.len(),
            included: self.found.len() - self.left_out.len(),
        }
    }
}

#[derive(Default)]
pub(super) struct Previews(HashMap<u32, Last>);

impl Part for Previews {}

pub(super) fn forget(project: &mut Project, view: u32) {
    project.parts.get_or_default::<Previews>().0.remove(&view);
}

fn last(project: &Project, view: u32) -> Option<&Last> {
    project.parts.get::<Previews>().ok()?.0.get(&view)
}

fn known(project: &Project, view: u32, run: u32) -> Result<&Last> {
    let required = || AppError::refused(words(project).get("TEXT_TextReplacement_Preview_Required"));
    last(project, view).filter(|last| last.run == run).ok_or_else(required)
}

impl Replacement {
    fn compile(&self) -> std::result::Result<Replacer, PatternError> {
        let options =
            [(self.ignore_case, 'i'), (self.multi_line, 'm'), (self.single_line, 's'), (self.ignore_space, 'x')];
        let options: String = options.iter().filter(|(is_on, _)| *is_on).map(|(_, letter)| letter).collect();
        match options.is_empty() {
            true => Replacer::new(&self.pattern, &self.with),
            false => Replacer::new(&format!("(?{options}){}", self.pattern), &self.with),
        }
    }
}

fn failed(words: &Localization, error: &PatternError) -> AppError {
    if *error == PatternError::TooSlow {
        return AppError::refused(words.get("TEXT_TextReplacement_Regex_Timeout"));
    }
    let (key, text) = error.text();
    let reason = words.format(key, &[&text]);
    AppError::invalid(format!("{} {reason}", words.get("TEXT_TextReplacement_Invalid_Regex_Search")))
}

/// Null without a pattern.
fn preview(cx: &TaskContext, args: PreviewReplacement) -> Result<Option<ReplacementState>> {
    let PreviewReplacement { view, replacement } = args;
    let words = cx.shared().get::<Localization>();
    cx.title(words.get("TEXT_Tools_Text_Replacement"));
    if replacement.pattern.is_empty() {
        return Ok(None);
    }
    let replacer = replacement.compile().map_err(|error| failed(&words, &error))?;
    let wanted = searched_id(&replacement.pattern);
    let containers = read_searched(cx, replacement.within)?;
    let mut found = Vec::new();
    for container in containers {
        cx.check()?;
        cx.read(|project| {
            let Some(container) = project.parts.get::<TextBanks>()?.primary.container(container) else { return Ok(()) };
            // A container is about as much as a search in a param may take
            let clock = Clock::default();
            for fmg in container.fmgs() {
                for (entry, uid) in fmg.entries().iter().zip(fmg.uids()) {
                    let Some(text) = &entry.text else { continue };
                    if replacement.by == SearchMatch::Id && wanted != Some(entry.id) {
                        continue;
                    }
                    let new = replacer.replace(text, &clock).map_err(|error| failed(&words, &error))?;
                    if new != *text {
                        found.push((fmg.id, *uid));
                    }
                }
            }
            Ok(())
        })?;
    }
    cx.uncancellable().edit(|project| {
        // The view can have been closed meanwhile
        project.parts.get::<TextViews>()?.get(view)?;
        let (run, replacer) = (project.new_id(), Arc::new(replacer));
        let last = Last { run, replacement, replacer, found, left_out: HashSet::new() };
        let state = last.state();
        project.parts.get_or_default::<Previews>().0.insert(view, last);
        Ok(Some(state))
    })
}

fn include(project: &mut Project, args: Include) -> Result<ReplacementState> {
    known(project, args.view, args.run)?;
    let previews = project.parts.get_or_default::<Previews>();
    let last = previews.0.get_mut(&args.view).expect("it was just found");
    let entries = args.entries.unwrap_or_else(|| last.found.iter().map(|(_, entry)| *entry).collect());
    if args.included {
        let entries: HashSet<_> = entries.into_iter().collect();
        last.left_out.retain(|entry| !entries.contains(entry));
    } else {
        let found: HashSet<_> = last.found.iter().map(|(_, entry)| *entry).collect();
        last.left_out.extend(entries.into_iter().filter(|entry| found.contains(entry)));
    }
    Ok(last.state())
}

/// Changes the texts as they are now, which may not be those of the preview any more. How many there were. The preview is gone
/// then.
fn apply(project: &mut Project, args: OfReplacement) -> Result<usize> {
    use sb_edit::Edit;
    project.take_back()?;
    let words = words(project);
    let last = known(project, args.view, args.run)?;
    let banks = project.parts.get::<TextBanks>()?;
    let (mut clock, mut of) = (Clock::default(), None);
    let mut texts = Vec::new();
    for (doc, entry) in last.found.iter().filter(|(_, entry)| !last.left_out.contains(entry)) {
        let Some((fmg, index)) = banks.find(*entry) else { continue };
        let Some(text) = &fmg.entries()[index].text else { continue };
        // As much time as the preview had
        if of.replace(*doc) != Some(*doc) {
            clock = Clock::default();
        }
        let new = last.replacer.replace(text, &clock).map_err(|error| failed(&words, &error))?;
        if new != *text {
            texts.push((*entry, Some(new)));
        }
    }
    let (_, count) = change(project, args.view, words.get("TEXT_Tools_Text_Replacement"), Vec::new(), texts)?;
    tracing::info!("{}", words.format("TEXT_TextReplacement_Applied", &[&count]));
    forget(project, args.view);
    Ok(count)
}

/// `text/replace` with `{ view, run }`. The cells of a row: where the entry is, the first line of its text, its text and what
/// comes of it, both whole, and `1` when it is going to be changed.
struct Results;

impl ListSource for Results {
    fn build(&self, project: &Project, args: &Json) -> Result<ListContent> {
        let args: ListArgs = parsed(args)?;
        let last = last(project, args.view).filter(|last| last.run == args.run);
        let found = last.map(|last| last.found.as_slice()).unwrap_or_default();
        Ok(ListContent {
            rows: found.iter().map(|(_, entry)| *entry).collect(),
            docs: docs(found.iter().map(|(fmg, _)| *fmg)),
        })
    }

    fn rows(&self, project: &Project, args: &Json, ids: &[u32]) -> Result<Vec<ListRow>> {
        let args: ListArgs = parsed(args)?;
        let Some(last) = last(project, args.view).filter(|last| last.run == args.run) else {
            return Ok(ids.iter().map(|id| ListRow::gone(*id)).collect());
        };
        let banks = project.parts.get::<TextBanks>()?;
        let is_wide = last.replacement.within == SearchIn::AllLanguages;
        let (mut names, clock) = (Names::new(project), Clock::default());
        let row = |entry: &u32| {
            let found = banks.find(*entry);
            let found = found.and_then(|(fmg, index)| Some((banks.container_of(fmg.id)?, fmg, index)));
            let Some((container, fmg, index)) = found else { return Ok(ListRow::gone(*entry)) };
            let own = &fmg.entries()[index];
            let text = own.text.clone().unwrap_or_default();
            let new = last.replacer.replace(&text, &clock).unwrap_or_else(|_| text.clone());
            let is_included = if last.left_out.contains(entry) { "" } else { "1" };
            let place = names.entry(container, fmg, own.id, is_wide)?;
            let cells = vec![place, first_line(own.text.as_deref()), text, new, is_included.to_owned()];
            entry_row(project, args.view, *entry, cells)
        };
        ids.iter().map(row).collect()
    }

    fn select(&self, project: &mut Project, args: &Json, selection: ListSelection) -> Result<()> {
        show_clicked(project, parsed::<ListArgs>(args)?.view, &selection)
    }
}
