//! What Variable Assignment and Mass Edit begin with: the objects of one behavior file, or of all in its binder, that fit some
//! conditions (`Find` of `HavokVariableAssignmentPlanner` and `HavokMassEditPlanner`), and the lists of both tools.

use std::cmp::Ordering;
use std::collections::HashSet;
use std::sync::Arc;

use sb_contract::list::{ListContent, ListSelection};
use sb_contract::{AppError, DocId, ErrorCode, ListRow, ListSource, Project, Registry, Result, TaskContext};
use sb_core::filter::{Candidate, Filter};
use sb_core::matching::{contains_ignore_case, eq_ignore_case};
use sb_maps::query_core::parse_number;
use sb_project::vfs::VfsPath;
use sb_settings::Localization;
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use ts_rs::TS;

use super::fields::compared;
use super::{history, show, ToolState};
use crate::bank::{file_name, is_behavior_graph, open_file, Category, HavokBank};
use crate::behavior_core::{is_state, is_state_machine, Behavior, KeptTarget, Locators, OpenObject, Symbols};
use crate::behavior_ui::Shown;
use crate::doc_model::{class_of, gone, HavokDoc, HavokDocs, Place};
use crate::editor_ui::{args, text, HavokLinkTo, HavokViews};

pub(super) fn register(r: &mut Registry) {
    r.task("behavior/edit/find", |cx, args: FindObjects| find(&cx, args));
    r.query("behavior/edit/found", |project, args: OfTool| {
        let Some(found) = args.tool.found(tools(project, args.view)?) else { return Ok(None) };
        Ok(Some(found.info(is_stale(project, args.view, found)?)))
    });
    r.edit("behavior/edit/forget", |project, args: OfTool| {
        args.tool.keep(tools_mut(project, args.view)?, None);
        Ok(())
    });
    r.list("behavior/edit/matches", Arc::new(Matches));
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
pub(super) enum BehaviorEditTool {
    Assign,
    MassEdit,
}

/// What a tool found last, and what it would do with that.
#[derive(Debug)]
pub(super) struct Work<P> {
    pub found: Option<Arc<Found>>,
    /// With its id.
    pub plan: Option<(u32, Arc<P>)>,
}

impl<P> Default for Work<P> {
    fn default() -> Self {
        Self { found: None, plan: None }
    }
}

impl<P> Work<P> {
    /// The plan with an id, with what it was made for.
    pub fn planned(&self, id: u32) -> Option<(&Arc<Found>, &Arc<P>)> {
        let plan = self.plan.as_ref().filter(|(plan, _)| *plan == id);
        self.found.as_ref().zip(plan.map(|(_, plan)| plan))
    }
}

pub(super) fn tools(project: &Project, view: u32) -> Result<&ToolState> {
    Ok(&project.parts.get::<HavokViews>()?.get(history(view))?.tools)
}

pub(super) fn tools_mut(project: &mut Project, view: u32) -> Result<&mut ToolState> {
    Ok(&mut project.parts.get_mut::<HavokViews>()?.get_mut(history(view))?.tools)
}

impl BehaviorEditTool {
    fn found(self, tools: &ToolState) -> Option<&Arc<Found>> {
        match self {
            Self::Assign => tools.assign.found.as_ref(),
            Self::MassEdit => tools.mass_edit.found.as_ref(),
        }
    }

    fn keep(self, tools: &mut ToolState, found: Option<Arc<Found>>) {
        match self {
            Self::Assign => tools.assign = Work { found, plan: None },
            Self::MassEdit => tools.mass_edit = Work { found, plan: None },
        }
    }
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "OfBehaviorEditTool")]
struct OfTool {
    view: u32,
    tool: BehaviorEditTool,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "FindBehaviorObjects")]
struct FindObjects {
    view: u32,
    tool: BehaviorEditTool,
    query: Query,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "BehaviorObjectQuery")]
struct Query {
    /// All behavior files of the binder, and not only the one that is shown.
    in_binder: bool,
    kind: BehaviorObjectKind,
    /// Texts to find. Empty ones don't count.
    class: String,
    name: String,
    /// Names of animations with commas or spaces between, where `*` and `?` stand for anything.
    animation: String,
    /// The state machine that the object is in.
    machine: String,
    conditions: Vec<Condition>,
    /// Whether the class, the name and the state machine must be the whole text.
    exact: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
enum BehaviorObjectKind {
    Clips,
    Selectors,
    /// Whatever can have bindings. The class is never compared as a whole here.
    AnyBindable,
    All,
    StateMachines,
    States,
    Generators,
    Modifiers,
}

/// A value that a field must have.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(rename = "BehaviorCondition")]
struct Condition {
    /// Its name, with or without `m_`.
    field: String,
    comparison: BehaviorComparison,
    value: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
enum BehaviorComparison {
    Equals,
    NotEquals,
    Less,
    Greater,
    Contains,
}

/// What was found, and whether it is still so.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
struct BehaviorObjectsFound {
    /// For the lists and plans.
    id: u32,
    query: Query,
    count: usize,
    /// In how many files, and in how many was looked.
    files: usize,
    searched: usize,
    /// Those that couldn't be read, with the reasons.
    failed: Vec<String>,
    /// Whether something was edited since, or the view shows another file.
    is_stale: bool,
}

#[derive(Debug)]
pub(super) struct Found {
    id: u32,
    query: Query,
    binder: VfsPath,
    /// The file that was shown. Another one can be when the whole binder was searched.
    shown: u32,
    pub files: Vec<FoundFile>,
    pub matches: Vec<Match>,
    failed: Vec<String>,
}

#[derive(Debug)]
pub(super) struct FoundFile {
    pub doc: DocId,
    uid: u32,
    /// `c0000.hkx`, and with the binder in front.
    name: String,
    pub label: String,
    changes: u64,
    moment: usize,
}

#[derive(Debug, Clone)]
pub(super) struct Match {
    pub file: usize,
    pub object: Place,
    label: String,
}

impl Found {
    pub fn id(&self) -> u32 {
        self.id
    }

    /// What a list says, with the file in front when there are several.
    pub fn label(&self, found: &Match) -> String {
        match self.files.len() {
            0 | 1 => found.label.clone(),
            _ => format!("{}  {}", self.files[found.file].name, found.label),
        }
    }

    /// In how many files they are.
    pub fn count_files<'m>(matches: impl Iterator<Item = &'m Match>) -> usize {
        matches.map(|found| found.file).collect::<HashSet<_>>().len()
    }

    fn info(&self, is_stale: bool) -> BehaviorObjectsFound {
        BehaviorObjectsFound {
            id: self.id,
            query: self.query.clone(),
            count: self.matches.len(),
            files: Self::count_files(self.matches.iter()),
            searched: self.files.len(),
            failed: self.failed.clone(),
            is_stale,
        }
    }
}

fn is_stale(project: &Project, view: u32, found: &Found) -> Result<bool> {
    let bank = project.parts.get::<HavokBank>()?;
    let shown = bank.shown(history(view)).filter(|shown| shown.binder == found.binder);
    let is_shown = shown.is_some_and(|shown| found.query.in_binder || shown.file == Some(found.shown));
    let docs = project.parts.get::<HavokDocs>()?;
    let is_same = |file: &FoundFile| docs.get(file.doc).is_ok_and(|doc| doc.changes() == file.changes);
    Ok(!is_shown || !found.files.iter().all(is_same))
}

/// What a tool found, for a plan. Refused when it isn't so any more: `stale` is the key of the reason.
pub(super) fn fresh<'a>(
    project: &'a Project,
    view: u32,
    found: Option<&'a Arc<Found>>,
    stale: &str,
) -> Result<&'a Found> {
    match found {
        Some(found) if !is_stale(project, view, found)? => Ok(found),
        _ => Err(AppError::conflict(text(project, stale, &[]))),
    }
}

/// What was found before is gone as soon as it begins, and stays so when it is stopped.
fn find(cx: &TaskContext, args: FindObjects) -> Result<()> {
    let FindObjects { view, tool, query } = args;
    let words = cx.shared().get::<Localization>();
    cx.title(words.get(match tool {
        BehaviorEditTool::Assign => "HAVOK_VarAssign_Header",
        BehaviorEditTool::MassEdit => "HAVOK_MassEdit_Header",
    }));
    let (id, binder, binder_name, shown, files) = cx.edit(|project| {
        tool.keep(tools_mut(project, view)?, None);
        let needs_file = || AppError::refused(text(project, "HAVOK_Scope_Needs_File", &[]));
        let shown = Shown::of(project, view)?.ok_or_else(needs_file)?.file;
        let (binder, _) = project.parts.get::<HavokBank>()?.file(shown)?;
        let files = binder.files(Category::Behavior).filter(|file| is_behavior_graph(&file.name));
        let files = files.filter(|file| query.in_binder || file.uid == shown);
        let mut files: Vec<_> = files.map(|file| (file.uid, file.name.clone())).collect();
        files.sort_by_cached_key(|(_, name)| name.to_uppercase());
        let (path, name) = (binder.path.clone(), binder.name.clone());
        Ok((project.new_id(), path, name, shown, files))
    })?;

    let test = Test::new(&query, tool);
    let (mut found, mut matches, mut failed) = (Vec::new(), Vec::new(), Vec::new());
    for (done, (uid, name)) in files.iter().enumerate() {
        cx.progress(done, files.len())?;
        let name = file_name(name).to_owned();
        cx.message(&name);
        let opened = open_file(cx, None, *uid).and_then(|doc| {
            cx.read(|project| {
                let doc = project.parts.get::<HavokDocs>()?.get(doc)?;
                Ok((doc.id, doc.changes(), doc.moment(), doc.shared(), Symbols::of(doc)))
            })
        });
        let (doc, changes, moment, document, symbols) = match opened {
            Ok(opened) => opened,
            Err(error) if error.code == ErrorCode::Cancelled => return Err(error),
            Err(error) => {
                failed.push(format!("{name}: {}", error.message));
                continue;
            }
        };
        let Some(symbols) = symbols else {
            failed.push(name);
            continue;
        };
        let behavior = Behavior::new(&document, &symbols);
        let objects = test.matches(&behavior).into_iter();
        let file = found.len();
        matches.extend(objects.map(|object| Match { file, label: describe(&behavior, &object), object }));
        let label = format!("{binder_name}/{name}");
        found.push(FoundFile { doc, uid: *uid, name, label, changes, moment });
    }
    let found = Found { id, query, binder, shown, files: found, matches, failed };
    cx.edit(|project| {
        let tools = tools_mut(project, view)?;
        if tool.found(tools).is_none_or(|other| other.id < id) {
            tool.keep(tools, Some(Arc::new(found)));
        }
        Ok(())
    })
}

/// The conditions of a query, ready to be compared.
struct Test<'a> {
    query: &'a Query,
    needs_bindings: bool,
    class: TextTest<'a>,
    name: TextTest<'a>,
    machine: TextTest<'a>,
    animations: Vec<Pattern>,
    conditions: Vec<(&'a Condition, Option<f64>)>,
}

#[derive(Clone, Copy)]
struct TextTest<'a> {
    text: &'a str,
    exact: bool,
}

impl TextTest<'_> {
    fn passes(&self, text: &str) -> bool {
        match self.exact {
            _ if self.text.is_empty() => true,
            true => eq_ignore_case(text, self.text),
            false => contains_ignore_case(text, self.text),
        }
    }
}

impl<'a> Test<'a> {
    fn new(query: &'a Query, tool: BehaviorEditTool) -> Self {
        let text = |text: &'a str| TextTest { text: text.trim(), exact: query.exact };
        let is_any = query.kind == BehaviorObjectKind::AnyBindable;
        let conditions = query.conditions.iter().filter(|condition| !condition.field.trim().is_empty());
        Self {
            query,
            needs_bindings: is_any || tool == BehaviorEditTool::Assign,
            class: TextTest { exact: query.exact && !is_any, ..text(&query.class) },
            name: text(&query.name),
            machine: text(&query.machine),
            animations: Pattern::all(&query.animation),
            conditions: conditions.map(|condition| (condition, parse_number(condition.value.trim()))).collect(),
        }
    }

    /// In the order of the file.
    fn matches(&self, behavior: &Behavior) -> Vec<Place> {
        let symbols = behavior.symbols;
        let objects = match self.query.kind {
            BehaviorObjectKind::Clips => symbols.clips.as_slice(),
            BehaviorObjectKind::Selectors => symbols.selectors.as_slice(),
            BehaviorObjectKind::Modifiers => symbols.modifiers.as_slice(),
            _ => symbols.objects(),
        };
        let mut seen = HashSet::new();
        objects.iter().filter(|object| seen.insert(*object) && self.passes(behavior, object)).cloned().collect()
    }

    fn passes(&self, behavior: &Behavior, object: &Place) -> bool {
        let Some(record) = behavior.record(object) else { return false };
        let is_kind = match self.query.kind {
            BehaviorObjectKind::StateMachines => is_state_machine(record),
            // C# looks for a class name that they don't have, and finds none
            BehaviorObjectKind::States => is_state(record),
            BehaviorObjectKind::Generators => class_of(record.ty()).is_a("hkbGenerator"),
            _ => true,
        };
        let in_machine = || {
            let machine = behavior.owning_state_machine(object);
            machine.is_some_and(|machine| self.machine.passes(behavior.text(&machine, "name")))
        };
        is_kind
            && (!self.needs_bindings || behavior.is_bindable(object))
            && self.class.passes(behavior.class_name(object))
            && self.name.passes(behavior.text(object, "name"))
            && (self.animations.is_empty() || self.plays(behavior, object))
            && (self.machine.text.is_empty() || in_machine())
            && self.conditions.iter().all(|(condition, number)| condition.passes(behavior, object, *number))
    }

    /// A clip by its own animation, and a selector by those of its clips.
    fn plays(&self, behavior: &Behavior, object: &Place) -> bool {
        let is_one = |clip: &Place| {
            let name = behavior.text(clip, "animationName");
            self.animations.iter().any(|pattern| pattern.matches(name))
        };
        match behavior.class_name(object) {
            "hkbClipGenerator" => is_one(object),
            _ => behavior.clips_of(object).any(|clip| is_one(&clip)),
        }
    }
}

impl Condition {
    /// Numbers are compared as such, and all else as text.
    fn passes(&self, behavior: &Behavior, object: &Place, wanted: Option<f64>) -> bool {
        let Some(value) = compared(behavior, object, self.field.trim()) else { return false };
        let text = self.value.trim();
        if self.comparison == BehaviorComparison::Contains {
            return contains_ignore_case(&value.text, text);
        }
        let order = match value.number.zip(wanted) {
            Some((number, wanted)) => number.partial_cmp(&wanted),
            None if eq_ignore_case(&value.text, text) => Some(Ordering::Equal),
            // Neither more nor less
            None => None,
        };
        match self.comparison {
            BehaviorComparison::Equals => order == Some(Ordering::Equal),
            BehaviorComparison::NotEquals => order != Some(Ordering::Equal),
            BehaviorComparison::Less => order == Some(Ordering::Less),
            BehaviorComparison::Greater => order == Some(Ordering::Greater),
            BehaviorComparison::Contains => false,
        }
    }
}

/// The name of an animation, of which a part is enough, or one with `*` for any text and `?` for any letter.
struct Pattern {
    letters: Vec<char>,
    is_whole: bool,
}

impl Pattern {
    fn all(text: &str) -> Vec<Self> {
        let parts = text.split([',', ' ', ';']).filter(|part| !part.is_empty());
        let pattern = |part: &str| Self { letters: letters(part), is_whole: part.contains(['*', '?']) };
        parts.map(pattern).collect()
    }

    fn matches(&self, name: &str) -> bool {
        let name = letters(name);
        if !self.is_whole {
            return self.letters.len() <= name.len()
                && name.windows(self.letters.len()).any(|part| part == self.letters);
        }
        // Whether what is left of the pattern can match what is left of the name, for each place in the name
        let mut ends = vec![false; name.len() + 1];
        ends[0] = true;
        for letter in &self.letters {
            if *letter == '*' {
                let first = ends.iter().position(|end| *end).unwrap_or(ends.len());
                ends[first..].fill(true);
                continue;
            }
            for at in (0..name.len()).rev() {
                ends[at + 1] = ends[at] && (*letter == '?' || *letter == name[at]);
            }
            ends[0] = false;
        }
        ends[name.len()]
    }
}

fn letters(text: &str) -> Vec<char> {
    text.chars().flat_map(char::to_lowercase).collect()
}

/// What an object is, with its animation and its state machine.
fn describe(behavior: &Behavior, object: &Place) -> String {
    let (class, name) = (behavior.class_name(object), behavior.text(object, "name"));
    let what = match class {
        "hkbClipGenerator" => format!("{name}  ({})", behavior.text(object, "animationName")),
        "CustomManualSelectorGenerator" => format!("{name}  [anim {}]", behavior.int(object, "animId")),
        _ => format!("{class}  {name}"),
    };
    match behavior.owning_state_machine(object) {
        Some(machine) => format!("{what}  in {}", behavior.text(&machine, "name")),
        None => what,
    }
}

/// Shows a match in its file. Not when the file was closed since: it is another document then.
pub(super) fn show_match(project: &mut Project, view: u32, found: &Found, at: usize) -> Result<()> {
    let found_at = found.matches.get(at).ok_or_else(gone)?;
    let file = &found.files[found_at.file];
    let (path, target) = {
        let doc: &HavokDoc = project.parts.get::<HavokDocs>()?.get(file.doc)?;
        let place = doc.follow(&found_at.object, file.moment);
        let symbols = Symbols::of(doc).ok_or_else(gone)?;
        let locator = Locators::new(Behavior::new(doc.document(), &symbols)).get(&place).ok_or_else(gone)?;
        let open = OpenObject { doc: file.doc, place, moment: doc.moment() };
        let (_, entry) = project.parts.get::<HavokBank>()?.file(file.uid)?;
        (entry.name.to_string(), KeptTarget::Object { locator, open: Some(open) })
    };
    show::go(project, view, &found.binder, HavokLinkTo::Path { path }, Some(target))
}

/// Of so many rows, those that the text of a list's search box finds.
pub(super) fn filtered(count: usize, search: &str, exact: bool, label: impl Fn(usize) -> String) -> ListContent {
    let filter = Filter::parse(search, exact);
    let is_match = |row: &usize| filter.is_empty() || filter.matches(&Candidate::new(&label(*row)));
    ListContent { rows: (0..count).filter(is_match).map(|row| row as u32).collect(), docs: Vec::new() }
}

/// The arguments of the lists of a tool.
#[derive(Debug, Clone, Deserialize)]
pub(super) struct Listed {
    pub view: u32,
    /// Of what was found or planned. The lists of others are empty.
    pub id: u32,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub exact: bool,
}

/// `{ view, tool, id, text, exact }`. The cell is what the object is.
struct Matches;

#[derive(Debug, Clone, Deserialize)]
struct MatchArgs {
    tool: BehaviorEditTool,
    #[serde(flatten)]
    listed: Listed,
}

impl MatchArgs {
    fn found(&self, project: &Project) -> Result<Option<Arc<Found>>> {
        let found = self.tool.found(tools(project, self.listed.view)?);
        Ok(found.filter(|found| found.id == self.listed.id).cloned())
    }
}

impl ListSource for Matches {
    fn build(&self, project: &Project, of: &Json) -> Result<ListContent> {
        let of: MatchArgs = args(of)?;
        let Some(found) = of.found(project)? else { return Ok(ListContent::default()) };
        let label = |at: usize| found.label(&found.matches[at]);
        Ok(filtered(found.matches.len(), &of.listed.text, of.listed.exact, label))
    }

    fn rows(&self, project: &Project, of: &Json, rows: &[u32]) -> Result<Vec<ListRow>> {
        let found = args::<MatchArgs>(of)?.found(project)?;
        let row = |id: &u32| match found.as_ref().and_then(|found| Some((found, found.matches.get(*id as usize)?))) {
            Some((found, found_at)) => ListRow::new(*id, vec![found.label(found_at)]),
            None => ListRow::gone(*id),
        };
        Ok(rows.iter().map(row).collect())
    }

    fn select(&self, project: &mut Project, of: &Json, selection: ListSelection) -> Result<()> {
        let of: MatchArgs = args(of)?;
        match (clicked(&selection), of.found(project)?) {
            (Some(row), Some(found)) => show_match(project, of.listed.view, &found, row),
            _ => Ok(()),
        }
    }
}

pub(super) fn clicked(selection: &ListSelection) -> Option<usize> {
    selection.active.or(selection.ids.first().copied()).map(|row| row as usize)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patterns_of_animations() {
        let passes = |patterns: &str, name: &str| Pattern::all(patterns).iter().any(|pattern| pattern.matches(name));
        assert!(passes("3000", "a000_003000") && passes("A000_", "a000_003000"));
        assert!(!passes("3001", "a000_003000") && !passes("a000_0030000", "a000_003000"));
        assert!(passes("a0??_003*", "a000_003000") && passes("*3000", "a000_003000") && passes("*", ""));
        assert!(!passes("a000*1", "a000_003000") && !passes("3000*", "a000_003000") && !passes("?", ""));
        assert!(passes("x, a000_*;y", "a000_003000") && passes("*0*3*", "a000_003000"));
        assert!(Pattern::all(" , ;").is_empty());
    }
}
