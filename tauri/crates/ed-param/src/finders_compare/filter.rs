//! The Modified Filter: which of the modified rows the user's rules match (`ParamModifiedFilter.cs`).

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use parking_lot::Mutex;
use sb_contract::{AppError, DocId, ErrorCode, Part, Project, Registry, Result, TaskContext, VanillaStatus};
use sb_project::project_model::ProjectModel;
use sb_project::vfs::ProjectFiles;
use sb_settings::Localization;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::filter_file::{MatchMode, Rule, Rules, FILE};
use super::filter_list::ResultList;
use super::refresh_views;
use crate::bank::{Against, ParamBanks, ParamDoc};
use crate::edit_core::ParamViews;
use crate::search_engine::{help, ParamSearch, RowRef, RowSearch, SearchContext, SearchKind};
use crate::workflow_file::WorkflowFile;

pub fn register(r: &mut Registry) {
    r.task("param/filter/load", |cx, (): ()| {
        with_file(&cx, |_, _, _| Ok(()))?;
        cx.read(panel)
    });
    r.task("param/filter/change", |cx, args: ChangeFilter| change(&cx, args.change));
    r.query("param/filter/panel", |project, (): ()| panel(project));
    r.query("param/filter/marks", marks);
    r.list("param/filter/results", Arc::new(ResultList));
}

/// The filter of a project. It isn't there before the page has asked for it to be loaded.
#[derive(Debug)]
pub(super) struct ModifiedFilter {
    rules: Rules,
    /// Goes up with every change of the rules.
    version: u64,
    is_loaded: bool,
    /// What the user has to know about the file.
    problem: Option<String>,
    /// Goes up when the results may be others for another reason than an edit.
    pub round: u32,
    /// Locked while it is read and written, but never by one who has the project locked.
    file: Arc<Mutex<WorkflowFile>>,
    results: Mutex<HashMap<DocId, Arc<Matches>>>,
}

impl Part for ModifiedFilter {}

impl Default for ModifiedFilter {
    fn default() -> Self {
        Self {
            rules: Rules::default(),
            version: 0,
            is_loaded: false,
            problem: None,
            round: 0,
            file: Arc::new(Mutex::new(WorkflowFile::new(FILE))),
            results: Mutex::default(),
        }
    }
}

/// What the rules match in one param.
#[derive(Debug)]
pub(super) struct Matches {
    of: State,
    /// The rows that the rules together match, in their order.
    pub rows: Vec<u32>,
    set: Arc<HashSet<u32>>,
    /// For each rule how many rows it matches by itself, or why it failed.
    rules: Vec<Result<usize>>,
}

/// Everything that a result depends on.
#[derive(Debug, PartialEq, Eq)]
struct State {
    rules: u64,
    changes: u64,
    vanilla: Option<(DocId, u64)>,
    /// The first param of each project it is compared with, which is another when it was loaded again.
    others: Vec<Option<DocId>>,
    /// How many changes there were to any param, when a rule looks at others than its own.
    all: Option<u64>,
}

/// The filters that look at other params of the project.
const FAR: [&str; 2] = ["semijoin", "propref"];

impl State {
    fn of(filter: &ModifiedFilter, banks: &ParamBanks, doc: &ParamDoc) -> Self {
        let looks_far = |rule: &Rule| rule.enabled && FAR.iter().any(|name| rule.rows.contains(name));
        let all = || banks.primary.docs().map(ParamDoc::changes).sum();
        Self {
            rules: filter.version,
            changes: doc.changes(),
            vanilla: banks.vanilla.get(&doc.name).map(|vanilla| (vanilla.id, vanilla.changes())),
            others: banks.others.iter().map(|bank| bank.docs().next().map(|doc| doc.id)).collect(),
            all: filter.rules.rules.iter().any(looks_far).then(all),
        }
    }
}

impl ModifiedFilter {
    fn is_active(&self) -> bool {
        self.rules.enabled && self.rules.rules.iter().any(|rule| rule.enabled)
    }

    fn replace(&mut self, rules: Rules) {
        self.rules = rules;
        self.version += 1;
        self.results.get_mut().clear();
    }
}

/// `None` when the filter is off, and for a param without modified rows or of another bank.
pub(super) fn matches(project: &Project, doc: &ParamDoc) -> Result<Option<Arc<Matches>>> {
    let Ok(filter) = project.parts.get::<ModifiedFilter>() else { return Ok(None) };
    let banks = project.parts.get::<ParamBanks>()?;
    let is_own = banks.primary.get(&doc.name).is_some_and(|own| own.id == doc.id);
    if !is_own || !filter.is_active() || banks.changed_rows(doc.id, Against::Vanilla).is_empty() {
        return Ok(None);
    }
    let state = State::of(filter, banks, doc);
    let known = filter.results.lock().get(&doc.id).filter(|known| known.of == state).cloned();
    if known.is_some() {
        return Ok(known);
    }
    let new = Arc::new(run(project, filter, doc, state)?);
    let mut results = filter.results.lock();
    // Those of params that were loaded again since
    results.retain(|doc, _| banks.doc(*doc).is_some());
    results.insert(doc.id, new.clone());
    Ok(Some(new))
}

/// The rows for the row search `modifiedfilter`. None when the filter is off.
pub(crate) fn filtered_rows(project: &Project, doc: &ParamDoc) -> Result<Arc<HashSet<u32>>> {
    Ok(matches(project, doc)?.map(|matches| matches.set.clone()).unwrap_or_default())
}

fn run(project: &Project, filter: &ModifiedFilter, doc: &ParamDoc, of: State) -> Result<Matches> {
    let changed = project.parts.get::<ParamBanks>()?.changed_rows(doc.id, Against::Vanilla);
    let modified: Vec<_> = doc.rows().iter().copied().filter(|row| changed.contains(row)).collect();
    let mut found: Option<HashSet<u32>> = None;
    let mut rules = Vec::new();
    for rule in &filter.rules.rules {
        if !rule.enabled {
            rules.push(Ok(0));
            continue;
        }
        let result = run_rule(project, rule, doc, &modified);
        let rows: HashSet<_> = result.iter().flatten().copied().collect();
        rules.push(result.map(|rows| rows.len()));
        found = Some(match (found, filter.rules.mode) {
            (None, _) => rows,
            (Some(found), MatchMode::Any) => &found | &rows,
            (Some(found), MatchMode::All) => &found & &rows,
        });
    }
    let found = found.unwrap_or_default();
    let rows = modified.into_iter().filter(|row| found.contains(row)).collect();
    Ok(Matches { of, rows, set: Arc::new(found), rules })
}

/// The modified rows of a param that a rule matches by itself.
fn run_rule(project: &Project, rule: &Rule, doc: &ParamDoc, modified: &[u32]) -> Result<Vec<u32>> {
    let mut cx = SearchContext::new(project, project.parts.get::<ParamViews>()?.active())?;
    // The filter is that of the project, not of a view
    cx.selected.clear();
    cx.variables = None;
    let (params, rows) = (rule.params.trim(), rule.rows.trim());
    if !params.is_empty() && !ParamSearch::parse(params, false).matches(&cx, doc.id)? {
        return Ok(Vec::new());
    }
    if rows.is_empty() {
        return Ok(modified.to_vec());
    }
    if let Some(name) = unknown_command(rows) {
        return Err(AppError::invalid(cx.texts.format("PARAM_SE_Error_Unknown_Command", &[&name])));
    }
    let modified = modified.iter().filter_map(|row| RowRef::new(doc, doc.index(*row)?)).collect();
    // Use the ordinary context so that a rule cannot lead back here through `modifiedfilter`.
    let found = RowSearch::parse(rows, false).run_on(&cx, doc, modified)?;
    Ok(found.iter().filter_map(RowRef::uid).collect())
}

/// The first word in a row selector that stands in place of a command's name. To the strict search that is no mistake, but a
/// condition that no row matches.
fn unknown_command(rows: &str) -> Option<&str> {
    let known: Vec<_> = help().into_iter().filter(|command| command.kind == SearchKind::Rows).collect();
    let mut conditions = rows.split("&&").map(str::trim).take_while(|condition| !condition.is_empty());
    conditions.find_map(|mut condition| loop {
        let text = condition.strip_prefix('!').unwrap_or(condition);
        let (name, args) = text.split_once(' ').unwrap_or((text, ""));
        if name.is_empty() || !known.iter().any(|command| command.name == name) {
            return Some(name);
        }
        // Its last argument is another condition
        let inner = args.splitn(4, ' ').nth(3).map(str::trim);
        condition = inner.filter(|inner| name == "semijoin" && !inner.is_empty())?;
    })
}

/// The state of the filter with its counts. It changes with `docs`, and with `view-changed` for `Filter`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, TS)]
pub struct FilterPanel {
    /// Before that, `param/filter/load` has to be called. Then there are no rules, and nothing matches.
    pub loaded: bool,
    /// What went wrong with the file of the rules, for the user.
    pub problem: Option<String>,
    pub enabled: bool,
    pub mode: MatchMode,
    /// Whether it is on and has a rule that is.
    pub active: bool,
    pub rules: Vec<FilterRule>,
    /// How many params have rows that match, and how many rows there are.
    pub params: usize,
    pub rows: usize,
    /// For the list of the results: it is another when the rules or the other projects changed.
    pub round: u32,
    pub version: u32,
    pub docs: Vec<DocId>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct FilterRule {
    pub id: u32,
    pub enabled: bool,
    /// Which params, and which of their modified rows, as in mass edit. Empty for all.
    pub params: String,
    pub rows: String,
    /// How many modified rows it matches by itself. 0 while it or the filter is off.
    pub count: usize,
    /// Why it failed in the first param where it did. There it matches nothing. With a `count` it may only be that not every
    /// param has the field.
    pub error: Option<String>,
    /// In how many params it failed.
    pub failed: usize,
}

fn panel(project: &Project) -> Result<FilterPanel> {
    let banks = project.parts.get::<ParamBanks>()?;
    let mut panel = FilterPanel {
        version: project.version(),
        docs: banks.primary.docs().map(|doc| doc.id).collect(),
        ..FilterPanel::default()
    };
    let Ok(filter) = project.parts.get::<ModifiedFilter>() else { return Ok(panel) };
    panel.loaded = filter.is_loaded;
    panel.problem = filter.problem.clone();
    panel.enabled = filter.rules.enabled;
    panel.mode = filter.rules.mode;
    panel.active = filter.is_active();
    panel.round = filter.round;
    let rule = |Rule { id, enabled, params, rows, .. }: &Rule| FilterRule {
        id: *id,
        enabled: *enabled,
        params: params.clone(),
        rows: rows.clone(),
        count: 0,
        error: None,
        failed: 0,
    };
    panel.rules = filter.rules.rules.iter().map(rule).collect();
    for doc in banks.primary.docs() {
        let Some(matches) = matches(project, doc)? else { continue };
        panel.rows += matches.rows.len();
        panel.params += usize::from(!matches.rows.is_empty());
        for (rule, result) in panel.rules.iter_mut().zip(&matches.rules) {
            match result {
                Ok(count) => rule.count += count,
                Err(error) => {
                    rule.failed += 1;
                    rule.error.get_or_insert_with(|| error.message.clone());
                }
            }
        }
    }
    Ok(panel)
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct Marks {
    /// The param that `rows` are of.
    #[serde(default)]
    pub param: Option<DocId>,
    #[serde(default)]
    pub rows: Vec<u32>,
    #[serde(default)]
    pub params: Vec<DocId>,
}

/// How the lists of rows and params mark those they were asked for, besides what `ListRow::vanilla` says. In a row's text a
/// `Conflict` comes before the filter, and the filter before the colours of a modified or added row (`PushRowDiffColors`).
/// Its background is that of the filter whenever it matches.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, TS)]
pub struct FilterMarks {
    /// As in `FilterPanel`, for lists whose search is about the filter or the other projects.
    pub round: u32,
    /// Only those with a mark.
    pub rows: Vec<RowMark>,
    /// Those of the params with a row that the filter matches.
    pub params: Vec<DocId>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
pub struct RowMark {
    pub row: u32,
    /// The filter matches it.
    pub filter: bool,
    pub others: Option<OthersMark>,
}

/// How a row, by its ID, is in the projects that this one is compared with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
pub enum OthersMark {
    /// This project changed it, and one of the others did in another way.
    Conflict,
    /// Only others changed it.
    Changed,
}

fn marks(project: &Project, args: Marks) -> Result<FilterMarks> {
    let banks = project.parts.get::<ParamBanks>()?;
    let round = project.parts.get::<ModifiedFilter>().map_or(0, |filter| filter.round);
    let mut marks = FilterMarks { round, ..FilterMarks::default() };
    if let Some(doc) = args.param.and_then(|param| banks.doc(param)) {
        let filtered = filtered_rows(project, doc)?;
        for row in args.rows {
            let Some(index) = doc.index(row) else { continue };
            let others = in_others(banks, doc, row, doc.param().rows()[index].id);
            let mark = RowMark { row, filter: filtered.contains(&row), others };
            if mark.filter || mark.others.is_some() {
                marks.rows.push(mark);
            }
        }
    }
    for param in args.params {
        let Some(doc) = banks.doc(param) else { continue };
        if matches(project, doc)?.is_some_and(|matches| !matches.rows.is_empty()) {
            marks.params.push(param);
        }
    }
    Ok(marks)
}

fn in_others(banks: &ParamBanks, doc: &ParamDoc, row: u32, id: i32) -> Option<OthersMark> {
    let (mut is_changed, mut is_different) = (false, false);
    for other in banks.others.iter().filter_map(|bank| bank.get(&doc.name)) {
        let changed = |against| {
            let changed = banks.changed_rows(other.id, against);
            other.rows_with_id(id).any(|index| changed.contains(&other.row_uid(index)))
        };
        if changed(Against::Vanilla) {
            is_changed = true;
            is_different |= changed(Against::Project);
        }
    }
    match banks.status(row) {
        VanillaStatus::Modified | VanillaStatus::Added => is_different.then_some(OthersMark::Conflict),
        _ => is_changed.then_some(OthersMark::Changed),
    }
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct ChangeFilter {
    pub change: FilterChange,
}

/// `rule` is the id of a rule.
#[derive(Debug, Clone, Deserialize, TS)]
#[serde(tag = "kind")]
pub enum FilterChange {
    Enabled {
        enabled: bool,
    },
    Mode {
        mode: MatchMode,
    },
    /// Without selectors, so it matches every modified row. At the end.
    Add,
    /// What is null or left out stays.
    Edit {
        rule: u32,
        #[serde(default)]
        #[ts(optional)]
        enabled: Option<bool>,
        #[serde(default)]
        #[ts(optional)]
        params: Option<String>,
        #[serde(default)]
        #[ts(optional)]
        rows: Option<String>,
    },
    /// Changes places with the one above or below.
    Move {
        rule: u32,
        up: bool,
    },
    Remove {
        rule: u32,
    },
    Clear,
}

fn apply(project: &Project, rules: &mut Rules, change: FilterChange) -> Result<()> {
    let position = |rules: &Rules, id: u32| {
        let gone = || AppError::not_found(project.shared.get::<Localization>().get("PARAM_ModifiedFilter_Rule_Gone"));
        rules.rules.iter().position(|rule| rule.id == id).ok_or_else(gone)
    };
    match change {
        FilterChange::Enabled { enabled } => rules.enabled = enabled,
        FilterChange::Mode { mode } => rules.mode = mode,
        FilterChange::Add => rules.rules.push(Rule::new(project.new_id())),
        FilterChange::Edit { rule, enabled, params, rows } => {
            let at = position(rules, rule)?;
            let rule = &mut rules.rules[at];
            rule.enabled = enabled.unwrap_or(rule.enabled);
            rule.params = params.unwrap_or_else(|| std::mem::take(&mut rule.params));
            rule.rows = rows.unwrap_or_else(|| std::mem::take(&mut rule.rows));
        }
        FilterChange::Move { rule, up } => {
            let at = position(rules, rule)?;
            let to = if up { at.checked_sub(1) } else { Some(at + 1).filter(|to| *to < rules.rules.len()) };
            if let Some(to) = to {
                rules.rules.swap(at, to);
            }
        }
        FilterChange::Remove { rule } => {
            rules.rules.remove(position(rules, rule)?);
        }
        FilterChange::Clear => rules.rules.clear(),
    }
    Ok(())
}

/// Does something with the file, one after the other. First reads it if it wasn't yet, or if another program wrote it since;
/// `act` is told about the latter.
fn with_file<R>(cx: &TaskContext, act: impl FnOnce(&ProjectFiles, &mut WorkflowFile, bool) -> Result<R>) -> Result<R> {
    let (files, file) = cx.edit(|project| {
        let files = project.parts.get::<ProjectModel>()?.files.clone();
        Ok((files, project.parts.get_or_default::<ModifiedFilter>().file.clone()))
    })?;
    let mut file = file.lock();
    let is_loaded = cx.read(|project| Ok(project.parts.get::<ModifiedFilter>()?.is_loaded))?;
    let has_changed = is_loaded && file.has_changed(&files)?;
    if !is_loaded || has_changed {
        let (mut rules, problem) = file.read(&files, Rules::read)?;
        let words = cx.shared().get::<Localization>();
        let problem = problem.map(|error| {
            let reason = [error.message, error.details.unwrap_or_default()].join(" ");
            words.format("PARAM_ModifiedFilter_File_Damaged", &[&FILE, &reason.trim()])
        });
        if let Some(problem) = &problem {
            tracing::warn!("{problem}");
        }
        cx.edit(|project| {
            for rule in &mut rules.rules {
                rule.id = project.new_id();
            }
            let filter = project.parts.get_mut::<ModifiedFilter>()?;
            filter.replace(rules);
            filter.is_loaded = true;
            filter.problem = problem;
            Ok(())
        })?;
        show_again(cx)?;
    }
    act(&files, &mut file, has_changed)
}

/// Lets everything that shows matches ask for them again. They are found before that, one param after the other, so that the
/// project isn't locked for as long as all of them take.
fn show_again(cx: &TaskContext) -> Result<()> {
    let docs: Vec<_> =
        cx.read(|project| Ok(project.parts.get::<ParamBanks>()?.primary.docs().map(|doc| doc.id).collect()))?;
    for doc in docs {
        cx.read(|project| match project.parts.get::<ParamBanks>()?.doc(doc) {
            Some(doc) => matches(project, doc).map(|_| ()),
            None => Ok(()),
        })?;
    }
    cx.edit(refresh_views)
}

/// Changes the rules and writes them. When that fails they are changed all the same, until the project is closed.
fn change(cx: &TaskContext, change: FilterChange) -> Result<FilterPanel> {
    let cx = &cx.uncancellable();
    with_file(cx, |files, file, has_changed| {
        let words = cx.shared().get::<Localization>();
        if has_changed {
            return Err(AppError::conflict(words.get("PARAM_ModifiedFilter_File_Changed")));
        }
        let rules = cx.edit(|project| {
            let mut rules = project.parts.get::<ModifiedFilter>()?.rules.clone();
            apply(project, &mut rules, change)?;
            project.parts.get_mut::<ModifiedFilter>()?.replace(rules.clone());
            Ok(rules)
        })?;
        let written = rules.to_json().and_then(|json| file.write(files, json)).map_err(|error| {
            let message = words.format("PARAM_ModifiedFilter_File_Not_Saved", &[&FILE, &error.message]);
            AppError { message, ..error }
        });
        cx.edit(|project| {
            let problem = written.as_ref().err().map(|error| error.message.clone());
            project.parts.get_mut::<ModifiedFilter>()?.problem = problem;
            Ok(())
        })?;
        show_again(cx)?;
        written
    })?;
    cx.read(panel)
}

/// A rule cannot run its own Modified Filter. C# treats the recursive match as
/// empty, so its negation could unintentionally select every modified row.
pub(crate) fn not_here(words: &Localization) -> AppError {
    AppError::new(ErrorCode::Unsupported, words.get("PARAM_ModifiedFilter_Not_Here"))
}
