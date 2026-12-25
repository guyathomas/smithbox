//! Global Search: a text or pattern in the lines of all scripts, with what isn't saved (`LuaGlobalSearch.cs`).

use std::collections::HashSet;
use std::sync::Arc;

use sb_contract::event::ViewChange;
use sb_contract::list::{ListContent, ListSelection, SelectMode};
use sb_contract::{AppError, ListRow, ListSource, Part, Project, Registry, Result, TaskContext};
use sb_core::filter::{Candidate, Filter};
use sb_core::pattern::{Clock, Pattern, PatternError};
use sb_settings::Localization;
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use ts_rs::TS;

use super::loading::{open, read_text};
use super::view::{emit, LuaView};
use super::{words, BinderKind, LuaBank, LuaText};

pub(super) fn register(r: &mut Registry) {
    r.task("lua/search/run", |cx: TaskContext, args: RunSearch| run(&cx, &args));
    r.query("lua/search/state", |project, (): ()| Ok(project.parts.get::<Searches>()?.state.clone()));
    r.edit("lua/search/clear", |project, (): ()| {
        prepare(project);
        emit(project, ViewChange::Filter);
        Ok(())
    });
    r.edit("lua/search/fold", |project, args: FoldResults| fold(project, &args));
    r.list("lua/search", Arc::new(Results));
}

/// The search stops there, because a short text such as `0` is in nearly every line.
const MOST_LINES: usize = 10_000;
/// How much of a line is shown at either side of what was found.
const PREVIEW: usize = 80;

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "RunLuaSearch")]
pub struct RunSearch {
    pub text: String,
    /// A part of the names of the binders to look through. Empty for all.
    pub binder: String,
    pub match_case: bool,
    pub whole_word: bool,
    pub regex: bool,
    pub battle: bool,
    pub logic: bool,
    pub common: bool,
    pub other: bool,
}

impl RunSearch {
    fn includes(&self, kind: BinderKind) -> bool {
        match kind {
            BinderKind::Battle => self.battle,
            BinderKind::Logic => self.logic,
            BinderKind::Common => self.common,
            BinderKind::Map | BinderKind::Other => self.other,
        }
    }

    fn pattern(&self) -> std::result::Result<Pattern, PatternError> {
        let text = if self.regex { self.text.clone() } else { escaped(&self.text) };
        // Not `\b`, which a text that starts or ends with a symbol would never have beside it
        let text = match self.whole_word {
            true => format!("(?<![A-Za-z0-9_]){text}(?![A-Za-z0-9_])"),
            false => text,
        };
        Pattern::with(text, !self.match_case)
    }
}

/// `Regex.Escape`
fn escaped(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for letter in text.chars() {
        match letter {
            '\n' => escaped += r"\n",
            '\r' => escaped += r"\r",
            '\t' => escaped += r"\t",
            '\\' | '*' | '+' | '?' | '|' | '{' | '[' | '(' | ')' | '^' | '$' | '.' | '#' | ' ' => {
                escaped.extend(['\\', letter]);
            }
            _ => escaped.push(letter),
        }
    }
    escaped
}

/// What was found last. It grows while the search runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "LuaSearchState")]
pub struct SearchState {
    /// For the list `lua/search`. Each search has another.
    pub run: u32,
    pub lines: usize,
    pub scripts: usize,
    /// There are more, but the search stopped.
    pub truncated: bool,
}

#[derive(Default)]
struct Searches {
    state: Option<SearchState>,
    groups: Vec<Group>,
    lines: Vec<Line>,
    /// The scripts whose lines aren't listed.
    folded: HashSet<u32>,
}

impl Part for Searches {}

/// The lines of one script.
struct Group {
    script: u32,
    /// Where they are in all lines.
    first: usize,
    count: usize,
    hits: usize,
}

struct Line {
    script: u32,
    /// From 1.
    number: usize,
    before: String,
    found: String,
    after: String,
    hits: usize,
}

pub(super) fn prepare(project: &mut Project) {
    project.parts.insert(Searches::default());
}

pub(super) fn forget(project: &mut Project) {
    project.parts.remove::<Searches>();
}

/// Reads the scripts that aren't text yet, so that the first search takes a while. What was found before it is cancelled stays.
fn run(cx: &TaskContext, args: &RunSearch) -> Result<Option<SearchState>> {
    let words = cx.shared().get::<Localization>();
    cx.title(words.get("LUA_Tool_Global_Search"));
    let pattern = args.pattern().map_err(|error| {
        let (key, text) = error.text();
        AppError::invalid(words.format("LUA_GlobalSearch_Bad_Regex", &[&words.format(key, &[&text])]))
    })?;
    let binder = args.binder.trim().to_lowercase();
    let (id, containers) = cx.edit(|project| {
        prepare(project);
        let id = project.new_id();
        let state = SearchState { run: id, lines: 0, scripts: 0, truncated: false };
        project.parts.get_mut::<Searches>()?.state = Some(state);
        emit(project, ViewChange::Filter);
        // A map's binder has scripts of several kinds, which count by their own
        let containers = project.parts.get::<LuaBank>()?.containers();
        let is_wanted = |kind| kind == BinderKind::Map || args.includes(kind);
        let containers = containers.filter(|container| is_wanted(container.kind));
        let containers = containers.filter(|container| container.name.to_lowercase().contains(&binder));
        let containers: Vec<_> = containers.map(|container| (container.doc, container.name.clone())).collect();
        Ok((id, containers))
    })?;

    for (done, (container, name)) in containers.iter().enumerate() {
        cx.progress(done, containers.len())?;
        cx.message(words.format("LUA_GlobalSearch_Searching", &[name]));
        if open(cx, *container).is_err() {
            cx.check()?;
            continue;
        }
        let scripts: Vec<_> = cx.read(|project| {
            let bank = project.parts.get::<LuaBank>()?;
            let Ok(container) = bank.container(*container) else { return Ok(Vec::new()) };
            let is_wanted = |kind| container.kind != BinderKind::Map || args.includes(kind);
            Ok(bank.scripts_of(container).filter(|script| is_wanted(script.kind)).map(|script| script.id).collect())
        })?;
        for script in scripts {
            let Ok(text) = read_text(cx, script) else {
                cx.check()?;
                continue;
            };
            let found = find(script, &text, &pattern);
            if !found.is_empty() && !add(cx, id, script, found)? {
                return state(cx);
            }
        }
    }
    state(cx)
}

fn state(cx: &TaskContext) -> Result<Option<SearchState>> {
    cx.read(|project| Ok(project.parts.get::<Searches>()?.state.clone()))
}

/// `false` when the search has to stop.
fn add(cx: &TaskContext, run: u32, script: u32, mut found: Vec<Line>) -> Result<bool> {
    cx.edit(|project| {
        let searches = project.parts.get_mut::<Searches>()?;
        // Another one runs by now, or the results were cleared
        let Some(state) = searches.state.as_mut().filter(|state| state.run == run) else { return Ok(false) };
        found.truncate(MOST_LINES - searches.lines.len());
        let hits = found.iter().map(|line| line.hits).sum();
        searches.groups.push(Group { script, first: searches.lines.len(), count: found.len(), hits });
        searches.lines.extend(found);
        (state.lines, state.scripts) = (searches.lines.len(), searches.groups.len());
        state.truncated = searches.lines.len() >= MOST_LINES;
        let goes_on = !state.truncated;
        emit(project, ViewChange::Filter);
        Ok(goes_on)
    })
}

fn find(script: u32, text: &LuaText, pattern: &Pattern) -> Vec<Line> {
    let mut found = Vec::new();
    for (number, line) in (1..).zip(text.as_str().split('\n')) {
        let line = line.strip_suffix('\r').unwrap_or(line);
        // One that takes too long isn't found, as in C#
        let Ok(places) = pattern.find_all(line, &Clock::default()) else { continue };
        let Some(first) = places.first() else { continue };
        let indent = line.len() - line.trim_start().len();
        let start = indent.min(first.start);
        let (before, after) = (&line[start..first.start], &line[first.end..]);
        let before = match before.char_indices().rev().nth(PREVIEW - 1) {
            Some((place, _)) if place > 0 => format!("...{}", &before[place..]),
            _ => before.to_owned(),
        };
        let after = match after.char_indices().nth(PREVIEW) {
            Some((place, _)) => format!("{}...", &after[..place]),
            None => after.to_owned(),
        };
        let of = line[first.clone()].to_owned();
        found.push(Line { script, number, before, found: of, after, hits: places.len() });
        if found.len() >= MOST_LINES {
            break;
        }
    }
    found
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "FoldLuaResults")]
pub struct FoldResults {
    /// The row of a script. Null for all.
    pub row: Option<u32>,
    pub open: bool,
}

fn fold(project: &mut Project, args: &FoldResults) -> Result<()> {
    let searches = project.parts.get_mut::<Searches>()?;
    let scripts: Vec<_> = match args.row {
        Some(row) => searches.group(row).map(|group| group.script).into_iter().collect(),
        None => searches.groups.iter().map(|group| group.script).collect(),
    };
    for script in scripts {
        match args.open {
            true => drop(searches.folded.remove(&script)),
            false => drop(searches.folded.insert(script)),
        }
    }
    emit(project, ViewChange::Filter);
    Ok(())
}

/// `lua/search` with `{ run, text, exact }`: the scripts and their lines. The id of a line is its place in the results; those of the
/// scripts are the last that there are. Cells of a script: its name, how many lines and matches, and a star when it isn't saved. Cells
/// of a line: its number, what is before the match, the match, what is behind it, and how many matches it has.
struct Results;

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
struct ListArgs {
    run: Option<u32>,
    text: String,
    exact: bool,
}

impl Searches {
    fn group(&self, row: u32) -> Option<&Group> {
        self.groups.get((u32::MAX - row) as usize)
    }
}

fn parsed(args: &Json) -> Result<ListArgs> {
    serde_json::from_value(args.clone()).map_err(|error| AppError::invalid(error.to_string()))
}

/// A binder with one script is named by the binder alone.
fn label(bank: &LuaBank, script: u32) -> Option<String> {
    let script = bank.script(script).ok()?;
    let container = bank.container_of(script)?;
    Some(match container.scripts() {
        [_] => container.name.clone(),
        _ => format!("{} / {}", container.name, script.entry_name),
    })
}

impl ListSource for Results {
    fn build(&self, project: &Project, args: &Json) -> Result<ListContent> {
        let args = parsed(args)?;
        let (searches, bank) = (project.parts.get::<Searches>()?, project.parts.get::<LuaBank>()?);
        if args.run.is_none() || searches.state.as_ref().map(|state| state.run) != args.run {
            return Ok(ListContent::default());
        }
        let filter = Filter::parse(&args.text, args.exact);
        let mut rows = Vec::new();
        for (index, group) in (0..).zip(&searches.groups) {
            let Some(label) = label(bank, group.script) else { continue };
            let is_named = filter.matches(&Candidate::new(&label));
            let is_match = |line: &usize| {
                let Some(line) = searches.lines.get(*line) else { return false };
                is_named || filter.matches(&Candidate::new(&format!("{}{}{}", line.before, line.found, line.after)))
            };
            let lines: Vec<_> = (group.first..group.first + group.count).filter(is_match).collect();
            if lines.is_empty() {
                continue;
            }
            rows.push(u32::MAX - index);
            if !searches.folded.contains(&group.script) {
                rows.extend(lines.into_iter().map(|line| line as u32));
            }
        }
        Ok(ListContent { rows, docs: Vec::new() })
    }

    fn rows(&self, project: &Project, _args: &Json, ids: &[u32]) -> Result<Vec<ListRow>> {
        let (searches, bank) = (project.parts.get::<Searches>()?, project.parts.get::<LuaBank>()?);
        let (view, words) = (project.parts.get::<LuaView>()?, words(project));
        let shown = view.shown(bank).map(|script| script.id);
        let row = |id: &u32| {
            if let Some(line) = searches.lines.get(*id as usize) {
                let hits = line.hits.to_string();
                let cells =
                    vec![line.number.to_string(), line.before.clone(), line.found.clone(), line.after.clone(), hits];
                return ListRow { depth: 1, ..ListRow::new(*id, cells) };
            }
            let group = searches.group(*id);
            let Some((group, label)) = group.and_then(|group| Some((group, label(bank, group.script)?))) else {
                return ListRow::gone(*id);
            };
            let is_unsaved = bank.script(group.script).is_ok_and(super::Script::is_unsaved);
            let hits = words.format("LUA_GlobalSearch_Script_Hits", &[&group.count, &group.hits]);
            let selected = shown == Some(group.script);
            ListRow {
                open: Some(!searches.folded.contains(&group.script)),
                selected,
                active: selected,
                ..ListRow::new(*id, vec![label, hits, if is_unsaved { "*" } else { "" }.to_owned()])
            }
        };
        Ok(ids.iter().map(row).collect())
    }

    /// Shows the script or the line.
    fn select(&self, project: &mut Project, _args: &Json, selection: ListSelection) -> Result<()> {
        let row = match selection.mode {
            SelectMode::Replace => selection.active.or(selection.ids.first().copied()),
            SelectMode::Add | SelectMode::Toggle => None,
        };
        let Some(row) = row else { return Ok(()) };
        let searches = project.parts.get::<Searches>()?;
        match (searches.lines.get(row as usize), searches.group(row)) {
            (Some(line), _) => {
                let (script, number) = (line.script, line.number);
                LuaView::show_line(project, script, number)
            }
            (None, Some(group)) => {
                let script = group.script;
                LuaView::select_script(project, script)
            }
            (None, None) => Ok(()),
        }
    }
}
