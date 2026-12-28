//! Per-view merge sessions for the editor tools. Only the driver needs to understand a file, its
//! entries and its edit history. Analysing and opening targets run without holding the project lock.
mod controls;
mod files;
pub use controls::{Control, Details};
pub use files::Extra;

use std::marker::PhantomData;
use std::sync::Arc;

use sb_contract::list::{ListContent, ListSelection};
use sb_contract::services::full_mod_merger::{Conflict, MergeOutput};
use sb_contract::{AppError, ListRow, ListSource, Project, Registry, Result, TaskContext};
use sb_edit::Edit;
use sb_settings::Localization;
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use ts_rs::TS;

use super::{
    is_outdated, ChooseMerge, IncludeMerge, MergeChoice, MergeConflicts, MergeFrom, MergeKind, MergeNotice, MergeRows,
    MergeState, NewItem, OfMerge, Plan, Plans,
};

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "AnalyseEditorMerge")]
pub struct Analyse {
    pub view: u32,
    pub from: MergeFrom,
    pub conflicts: MergeConflicts,
    pub removals: bool,
    /// The Material Editor allows additions to be unticked as well.
    #[serde(default = "yes")]
    pub additions: bool,
    /// Include associated clips in a Time Act merge.
    #[serde(default = "yes")]
    pub clips: bool,
}

fn yes() -> bool {
    true
}

/// Which changes to offer and what is taken before the user makes choices.
#[derive(Debug, Clone, Copy)]
pub struct Policy {
    pub conflicts: MergeConflicts,
    pub removals: bool,
    pub additions: bool,
    /// Only a whole source can tell us something has been removed.
    pub whole: bool,
}

impl Policy {
    pub const FULL_MOD: Self =
        Self { conflicts: MergeConflicts::AskEach, removals: false, additions: true, whole: true };

    pub fn of(args: &Analyse, whole: bool) -> Self {
        Self { conflicts: args.conflicts, removals: args.removals, additions: args.additions, whole }
    }

    pub fn classify<T: ?Sized>(
        self,
        base: Option<&T>,
        mine: Option<&T>,
        theirs: Option<&T>,
        same: impl Fn(&T, &T) -> bool,
    ) -> Option<(MergeKind, MergeChoice)> {
        use MergeKind::*;
        let take = |on| if on { MergeChoice::Theirs } else { MergeChoice::Mine };
        let Some(theirs) = theirs else {
            return self.whole.then_some((Removed, take(self.removals && same(base?, mine?))));
        };
        if mine.is_some_and(|m| same(m, theirs)) || base.is_some_and(|v| same(v, theirs)) {
            return None;
        }
        if base.is_none() && mine.is_none() {
            return Some((Added, take(self.additions)));
        }
        if base.zip(mine).is_some_and(|(v, m)| same(v, m)) {
            return Some((Changed, MergeChoice::Theirs));
        }
        Some((Conflict, self.conflicts.choice()))
    }
}

/// The data needed by the driver and the three descriptions shown in the review.
#[derive(Debug, Clone)]
pub struct Row<I> {
    pub name: String,
    pub detail: String,
    pub values: [Option<String>; 3],
    pub change: I,
    /// None when this item cannot be copied to another ID. Empty until an ID is chosen.
    pub new_id: Option<String>,
}

impl<I> Row<I> {
    pub fn new(name: impl Into<String>, detail: impl Into<String>, values: [Option<String>; 3], change: I) -> Self {
        Self { name: name.into(), detail: detail.into(), values, change, new_id: None }
    }

    pub fn takes_new_id(mut self) -> Self {
        self.new_id = Some(String::new());
        self
    }
}

pub type Difference<I> = NewItem<Row<I>>;

/// Keep the order of the mods. All conclusive changes go through, deletions never do, and each
/// conflict has its own choice in the full mod report.
pub fn resolve_items<I>(
    items: Vec<Difference<I>>,
    source: &str,
    out: &mut MergeOutput,
    resolve: &mut dyn FnMut(Conflict<'_>) -> bool,
) -> Vec<I> {
    items
        .into_iter()
        .filter_map(|(kind, _, row)| {
            let take = match kind {
                MergeKind::Removed => false,
                MergeKind::Added | MergeKind::Changed => true,
                MergeKind::Conflict => {
                    out.conflicts.push(format!("{source}: {}", row.name));
                    resolve(Conflict {
                        source,
                        path: &row.name,
                        existing: row.values[1].as_deref().unwrap_or_default(),
                        incoming: row.values[2].as_deref().unwrap_or_default(),
                        reason: &row.detail,
                    })
                }
            };
            take.then_some(row.change)
        })
        .collect()
}

#[derive(Debug, Clone)]
pub struct File<G> {
    pub name: String,
    pub target: G,
}

pub struct Analysis<G, I> {
    pub source: String,
    pub files: Vec<(File<G>, Vec<Difference<I>>)>,
    pub notices: Vec<MergeNotice>,
    pub extras: Vec<Extra>,
}

impl<G, I> Analysis<G, I> {
    pub fn new(source: impl Into<String>) -> Self {
        Self { source: source.into(), files: vec![], notices: vec![], extras: vec![] }
    }

    pub fn add(&mut self, name: impl Into<String>, target: G, items: Vec<Difference<I>>) {
        if !items.is_empty() {
            self.files.push((File { name: name.into(), target }, items));
        }
    }

    pub fn notice(&mut self, text: impl Into<String>, details: impl Into<String>) {
        self.notices.push(MergeNotice { text: text.into(), details: details.into() });
    }

    pub fn problem(&mut self, file: &str, error: AppError) {
        self.notice(format!("{file}: {}", error.message), error.details.unwrap_or_default());
    }
}

pub type EditorGroup<D> = super::Group<File<<D as Driver>::Target>, Row<<D as Driver>::Change>>;
pub type EditorPlan<D> = Plan<File<<D as Driver>::Target>, Row<<D as Driver>::Change>>;
pub type EditorAnalysis<D> = Analysis<<D as Driver>::Target, <D as Driver>::Change>;

pub trait Driver: Sized + Send + Sync + 'static {
    type Target: Clone + Send + Sync + 'static;
    type Change: Clone + Send + Sync + 'static;

    fn analyse(cx: &TaskContext, args: &Analyse) -> Result<EditorAnalysis<Self>>;
    /// Open the files the user has chosen, if needed. Leave the edits to apply.
    fn prepare(cx: &TaskContext, plan: &EditorPlan<Self>) -> Result<()>;
    /// One step of undo. Recheck the live data against the snapshot.
    fn apply(project: &mut Project, view: u32, plan: &EditorPlan<Self>) -> Result<Vec<String>>;
    fn select(project: &mut Project, view: u32, file: &Self::Target, item: &Self::Change) -> Result<()>;

    fn include(_target: &Self::Target) -> bool {
        true
    }
    fn details(_project: &Project, _group: &EditorGroup<Self>) -> Result<Details> {
        Ok(Details::default())
    }
    fn set_option(_group: &mut EditorGroup<Self>, _key: &str, _value: &str) -> Result<()> {
        Err(AppError::unsupported("This file has no merge options"))
    }
    fn entry_chosen(_group: &mut EditorGroup<Self>, _all: bool, _choice: MergeChoice) {}

    /// Cross-file dependencies and choices which affect more than one row.
    fn after_choice(_plan: &mut EditorPlan<Self>, _items: Option<&[u32]>, _choice: MergeChoice) {}
    fn notices(_plan: &EditorPlan<Self>) -> Vec<MergeNotice> {
        Vec::new()
    }

    fn can_add(_project: &Project, _path: &sb_project::vfs::VfsPath) -> Result<bool> {
        Ok(true)
    }
    fn file_added(_project: &mut Project, _path: &sb_project::vfs::VfsPath) -> Result<()> {
        Ok(())
    }

    /// Index a newly published file outside the project lock when reading it can be expensive.
    fn index_added(_cx: &TaskContext, _path: &sb_project::vfs::VfsPath) -> Result<Vec<String>> {
        Ok(Vec::new())
    }

    fn new_id(_plan: &EditorPlan<Self>, _item: u32, _value: &str) -> Result<String> {
        Err(AppError::unsupported("This item cannot be renumbered"))
    }
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "EditorMergeView")]
struct View {
    view: u32,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "EditorMergeNewId")]
struct Rename {
    view: u32,
    run: u32,
    item: u32,
    value: String,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(rename = "AppliedEditorMerge")]
struct Applied {
    messages: Vec<String>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(rename = "EditorMergeState")]
struct State {
    #[serde(flatten)]
    plan: MergeState,
    extras: Vec<String>,
}

struct Session<D: Driver> {
    extras: Vec<Extra>,
    request: u32,
    // None while the worker is running. Arc identity also distinguishes choices during prepare.
    plan: Option<Arc<EditorPlan<D>>>,
    notices: Vec<MergeNotice>,
}

type Sessions<D> = Plans<Session<D>>;

pub fn forget<D: Driver>(project: &mut Project, view: u32) {
    Sessions::<D>::remove(project, view);
}

pub fn unload<D: Driver>(project: &mut Project) {
    project.parts.remove::<Sessions<D>>();
}

fn current<D: Driver>(project: &Project, view: u32, run: u32) -> Option<&Arc<EditorPlan<D>>> {
    Sessions::<D>::find(project, view)?.plan.as_ref().filter(|plan| plan.run == run)
}

fn mutable<D: Driver>(project: &mut Project, view: u32, run: u32) -> Result<&mut EditorPlan<D>> {
    let words = project.shared.get::<Localization>();
    let plan = Sessions::<D>::find_mut(project, view)
        .and_then(|entry| entry.plan.as_mut())
        .filter(|plan| plan.run == run)
        .ok_or_else(|| AppError::refused(words.get("MERGE_Outdated")))?;
    Ok(Arc::make_mut(plan))
}

fn analyse<D: Driver>(cx: TaskContext, args: Analyse) -> Result<()> {
    let request = cx.edit(|project| {
        project.take_back()?;
        let request = project.new_id();
        Sessions::<D>::insert(project, args.view, Session { request, plan: None, notices: vec![], extras: vec![] });
        Ok(request)
    })?;
    let analysis = D::analyse(&cx, &args)?;
    cx.edit(|project| {
        if !Sessions::<D>::find(project, args.view).is_some_and(|old| old.request == request) {
            return Err(is_outdated(project));
        }
        let mut plan = Plan::new(project, analysis.source, analysis.files);
        for group in &mut plan.groups {
            group.is_included = D::include(&group.of.target);
        }
        let plan = Arc::new(plan);
        Sessions::<D>::insert(
            project,
            args.view,
            Session { request, plan: Some(plan), notices: analysis.notices, extras: analysis.extras },
        );
        Ok(())
    })
}

fn state<D: Driver>(project: &Project, args: View) -> Result<Option<State>> {
    let Some(session) = Sessions::<D>::find(project, args.view) else { return Ok(None) };
    let Some(plan) = &session.plan else { return Ok(None) };
    let words = project.shared.get::<Localization>();
    let counts = plan.counts();
    let summary = words.format(
        "MERGE_Summary",
        &[&plan.source, &plan.groups.len(), &counts.added, &counts.changed, &counts.conflicts, &counts.removed],
    );
    let group = |file: &File<D::Target>, counts: &super::MergeCounts| {
        Ok(format!("{}  (+{} ~{} !{} −{})", file.name, counts.added, counts.changed, counts.conflicts, counts.removed))
    };
    let mut notices = session.notices.clone();
    notices.extend(D::notices(plan));
    let plan = plan.state(summary, notices, group)?;
    let extras = session.extras.iter().map(|extra| extra.path.to_string()).collect();
    Ok(Some(State { plan, extras }))
}

fn choose<D: Driver>(project: &mut Project, args: ChooseMerge) -> Result<()> {
    let plan = mutable::<D>(project, args.view, args.run)?;
    let items = args.items.as_deref();
    plan.choose(items, args.choice)?;
    for group in &mut plan.groups {
        let mut touched = false;
        for item in &mut group.items {
            if items.map_or(item.kind == MergeKind::Conflict, |items| items.contains(&item.id)) {
                touched = true;
                if let Some(id) = &mut item.of.new_id {
                    id.clear();
                }
            }
        }
        if touched {
            D::entry_chosen(group, items.is_none(), args.choice);
        }
    }
    D::after_choice(plan, items, args.choice);
    Ok(())
}

fn rename<D: Driver>(project: &mut Project, args: Rename) -> Result<()> {
    let plan = mutable::<D>(project, args.view, args.run)?;
    let value = D::new_id(plan, args.item, &args.value)?;
    for group in &mut plan.groups {
        if let Some(item) = group.items.iter_mut().find(|item| item.id == args.item && item.of.new_id.is_some()) {
            item.of.new_id = Some(value);
            item.choice = MergeChoice::Theirs;
            D::after_choice(plan, Some(&[args.item]), MergeChoice::Theirs);
            return Ok(());
        }
    }
    Err(AppError::invalid("This item cannot be renumbered"))
}

fn apply<D: Driver>(cx: TaskContext, args: OfMerge) -> Result<Applied> {
    let plan = cx.read(|project| {
        let plan = current::<D>(project, args.view, args.run).ok_or_else(|| is_outdated(project))?;
        if plan.unresolved() > 0 {
            return Err(AppError::refused(project.shared.get::<Localization>().get("MERGE_Unresolved_First")));
        }
        Ok(plan.clone())
    })?;
    D::prepare(&cx, &plan)?;
    cx.edit(|project| {
        project.take_back()?;
        if !current::<D>(project, args.view, args.run).is_some_and(|now| Arc::ptr_eq(now, &plan)) {
            return Err(is_outdated(project));
        }
        let messages = D::apply(project, args.view, &plan)?;
        forget::<D>(project, args.view);
        Ok(Applied { messages })
    })
}

struct Rows<D>(PhantomData<D>);

impl<D: Driver> ListSource for Rows<D> {
    fn build(&self, project: &Project, args: &Json) -> Result<ListContent> {
        let args = MergeRows::parse(args)?;
        let rows = current::<D>(project, args.view, args.run).map(|plan| plan.rows(&args)).unwrap_or_default();
        Ok(ListContent { rows, docs: vec![] })
    }

    fn rows(&self, project: &Project, args: &Json, ids: &[u32]) -> Result<Vec<ListRow>> {
        let args = MergeRows::parse(args)?;
        let words = project.shared.get::<Localization>();
        let plan = current::<D>(project, args.view, args.run);
        let row = |id: &u32| {
            let Some(item) = plan.and_then(|plan| plan.item(args.group, *id)) else { return ListRow::gone(*id) };
            let descriptions =
                item.of.values.iter().map(|value| {
                    value.as_deref().unwrap_or_else(|| words.get("TEXT_TextMerge_Row_Missing")).to_owned()
                });
            let cells = item.cells(
                [item.of.name.clone(), item.of.detail.clone()]
                    .into_iter()
                    .chain(descriptions)
                    .chain(item.of.new_id.iter().cloned()),
            );
            ListRow::new(*id, cells)
        };
        Ok(ids.iter().map(row).collect())
    }

    fn text(&self, project: &Project, args: &Json, id: u32) -> Result<String> {
        let args = MergeRows::parse(args)?;
        Ok(current::<D>(project, args.view, args.run)
            .and_then(|plan| plan.item(args.group, id))
            .map(|item| item.of.name.clone())
            .unwrap_or_default())
    }

    fn select(&self, project: &mut Project, args: &Json, selection: ListSelection) -> Result<()> {
        let args = MergeRows::parse(args)?;
        let Some(row) = selection.active.or(selection.ids.first().copied()) else { return Ok(()) };
        let plan = current::<D>(project, args.view, args.run).cloned().ok_or_else(|| is_outdated(project))?;
        let Some((group, item)) = plan.group(args.group).zip(plan.item(args.group, row)) else { return Ok(()) };
        D::select(project, args.view, &group.of.target, &item.of.change)
    }
}

/// The macro supplies static names, as required by the command registry.
#[doc(hidden)]
pub fn register<D: Driver>(r: &mut Registry, names: [&'static str; 11]) {
    let [source, analyse_name, state_name, choose_name, include, clear, apply_name, new_id, add_files, details, set_option] =
        names;
    r.task(analyse_name, analyse::<D>);
    r.query(state_name, state::<D>);
    r.edit(choose_name, choose::<D>);
    r.edit(include, |project, args: IncludeMerge| {
        mutable::<D>(project, args.view, args.run)?.include(args.group, args.included);
        Ok(())
    });
    r.edit(clear, |project, args: View| {
        forget::<D>(project, args.view);
        Ok(())
    });
    r.task(apply_name, apply::<D>);
    r.edit(new_id, rename::<D>);
    r.task(add_files, files::add_files::<D>);
    r.query(details, controls::details::<D>);
    r.edit(set_option, controls::update::<D>);
    r.list(source, Arc::new(Rows::<D>(PhantomData)));
}

#[macro_export]
macro_rules! register_editor_merge {
    ($registry:expr, $editor:literal, $driver:ty) => {
        $crate::merge::editor::register::<$driver>(
            $registry,
            [
                concat!($editor, "/merge"),
                concat!($editor, "/merge/analyse"),
                concat!($editor, "/merge/state"),
                concat!($editor, "/merge/choose"),
                concat!($editor, "/merge/include"),
                concat!($editor, "/merge/clear"),
                concat!($editor, "/merge/apply"),
                concat!($editor, "/merge/new-id"),
                concat!($editor, "/merge/add-files"),
                concat!($editor, "/merge/details"),
                concat!($editor, "/merge/option"),
            ],
        )
    };
}
