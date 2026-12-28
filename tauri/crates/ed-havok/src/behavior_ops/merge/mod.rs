//! Three-way graph merge for the Behavior Editor. Each review belongs to one view and one
//! saved revision of its selected file. The comparison and preparation of edits run outside
//! the project lock.
mod apply;
mod compare;
mod import;
mod index;
mod lists;
mod plan;
mod rows;
mod tree;

use std::path::Path;
use std::sync::Arc;

use sb_contract::{AppError, DocId, HistoryId, Project, Registry, Result, TaskContext};
use sb_edit::Edit;
use sb_project::vfs::VfsPath;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::bank::{file_name, HavokBank, Source, BEHAVIOR};
use crate::behavior_core::{Behavior, Symbols};
use crate::behavior_ops::{open_character_file, Context};
use crate::behavior_ui::{OfBehaviorView, Shown};
use crate::doc_model::{gone, HavokDocs, HavokMeta};
use crate::editor_ui::{text, HavokViews};

use apply::BehaviorMergeResult;
use plan::{BehaviorMergeChoice, BehaviorMergeKind, Choices, Plan, Rule};

pub fn register(r: &mut Registry) {
    r.query("behavior/merge/state", state);
    r.task("behavior/merge/files", |cx, args: BehaviorMergeFile| {
        let source = cx.read(Source::of)?;
        source.external_behaviors(Path::new(&args.path))
    });
    r.task("behavior/merge/analyse", |cx, args: BehaviorMergeSource| analyse(&cx, args));
    r.edit("behavior/merge/choose", choose);
    r.edit("behavior/merge/forget", |project, args: OfBehaviorView| {
        *work_mut(project, args.view)? = Work::default();
        Ok(())
    });
    r.task("behavior/merge/apply", |cx, args: BehaviorMergeRun| apply(&cx, args));
    r.list("behavior/merge/rows", Arc::new(rows::Rows));
}

#[derive(Debug, Default)]
pub(crate) struct Work {
    ticket: u32,
    review: Option<Review>,
}

#[derive(Debug)]
struct Review {
    target: Target,
    input: BehaviorMergeSource,
    run: u32,
    revision: u32,
    plan: Arc<Plan>,
    choices: Choices,
}

#[derive(Debug, PartialEq, Eq)]
struct Target {
    doc: DocId,
    changes: u64,
    file: u32,
    binder: VfsPath,
    entry: Arc<str>,
}

fn history(view: u32) -> HistoryId {
    HistoryId { editor: BEHAVIOR, view }
}

fn work(project: &Project, view: u32) -> Result<&Work> {
    Ok(&project.parts.get::<HavokViews>()?.get(history(view))?.tools.merge)
}

fn work_mut(project: &mut Project, view: u32) -> Result<&mut Work> {
    Ok(&mut project.parts.get_mut::<HavokViews>()?.get_mut(history(view))?.tools.merge)
}

fn target(project: &Project, view: u32) -> Result<Target> {
    let shown = Shown::need(project, view)?;
    let (binder, entry) = project.parts.get::<HavokBank>()?.file(shown.file)?;
    Ok(Target {
        doc: shown.doc.id,
        changes: shown.doc.changes(),
        file: shown.file,
        binder: binder.path.clone(),
        entry: entry.name.clone(),
    })
}

fn stale() -> AppError {
    AppError::conflict("The behavior, review or selected file changed. Analyse it again.")
}

#[derive(Debug, Deserialize, TS)]
struct BehaviorMergeFile {
    path: String,
}

#[derive(Debug, Clone, Deserialize, Serialize, TS)]
struct BehaviorMergeInput {
    path: String,
    entry: String,
}

#[derive(Debug, Clone, Deserialize, Serialize, TS)]
struct BehaviorMergeSource {
    view: u32,
    source: BehaviorMergeInput,
    base: Option<BehaviorMergeInput>,
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize, TS)]
struct BehaviorMergeRun {
    view: u32,
    run: u32,
    revision: u32,
}

#[derive(Debug, Deserialize, TS)]
struct BehaviorMergePick {
    review: BehaviorMergeRun,
    scope: BehaviorMergeScope,
    choice: BehaviorMergeChoice,
}

#[derive(Debug, Deserialize, TS)]
#[serde(tag = "kind")]
enum BehaviorMergeScope {
    Strategy,
    Owner { row: u32 },
    Field { row: u32 },
    All { group: BehaviorMergeKind },
}

#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
struct BehaviorMergeState {
    file: String,
    original: Option<bool>,
    unsaved: bool,
    review: Option<BehaviorMergeReview>,
}

#[derive(Debug, Serialize, TS)]
struct BehaviorMergeReview {
    id: BehaviorMergeRun,
    input: BehaviorMergeSource,
    stale: bool,
    strategy: BehaviorMergeChoice,
    actions: usize,
    chosen: usize,
    conflicts: usize,
    unresolved: usize,
    groups: Vec<BehaviorMergeCount>,
    notes: Vec<String>,
}

#[derive(Debug, Serialize, TS)]
struct BehaviorMergeCount {
    group: BehaviorMergeKind,
    count: usize,
    chosen: usize,
}

fn state(project: &Project, args: OfBehaviorView) -> Result<Option<BehaviorMergeState>> {
    let Some(shown) = Shown::of(project, args.view)? else { return Ok(None) };
    let current = target(project, args.view)?;
    let unsaved = project.documents().is_unsaved(current.doc);
    let (binder, _) = project.parts.get::<HavokBank>()?.file(shown.file)?;
    let original = binder.original(shown.file).and_then(|o| o.document.as_ref().ok()).map(Option::is_some);
    let review =
        work(project, args.view)?.review.as_ref().map(|review| review.info(unsaved || current != review.target));
    Ok(Some(BehaviorMergeState { file: file_name(&current.entry).into(), original, unsaved, review }))
}

impl Review {
    fn info(&self, stale: bool) -> BehaviorMergeReview {
        let id = BehaviorMergeRun { view: self.input.view, run: self.run, revision: self.revision };
        let mut info = BehaviorMergeReview {
            id,
            input: self.input.clone(),
            stale,
            strategy: self.choices.strategy,
            actions: self.plan.changes.len(),
            chosen: 0,
            conflicts: 0,
            unresolved: 0,
            groups: Vec::new(),
            notes: self.plan.notes.clone(),
        };
        for (i, change) in self.plan.changes.iter().enumerate() {
            let pick = self.choices.effective(i, change);
            let take = usize::from(pick == BehaviorMergeChoice::Theirs);
            info.chosen += take;
            info.conflicts += usize::from(change.rule == Rule::Conflict);
            info.unresolved += usize::from(pick == BehaviorMergeChoice::Default);
            let group = change.kind();
            match info.groups.iter_mut().find(|c| c.group == group) {
                Some(count) => {
                    count.count += 1;
                    count.chosen += take;
                }
                None => info.groups.push(BehaviorMergeCount { group, count: 1, chosen: take }),
            }
        }
        info
    }
}

impl BehaviorMergeRun {
    fn check<'a>(&self, project: &'a Project) -> Result<&'a Review> {
        let review = work(project, self.view)?
            .review
            .as_ref()
            .filter(|r| r.run == self.run && r.revision == self.revision)
            .ok_or_else(stale)?;
        if project.documents().is_unsaved(review.target.doc) || target(project, self.view)? != review.target {
            return Err(stale());
        }
        Ok(review)
    }
}

fn analyse(cx: &TaskContext, args: BehaviorMergeSource) -> Result<BehaviorMergeReview> {
    let view = args.view;
    let (ticket, current, source, doc, symbols) = cx.edit(|project| {
        project.take_back()?;
        let current = target(project, view)?;
        if project.documents().is_unsaved(current.doc) {
            return Err(AppError::refused(text(project, "HAVOK_Merge_Save_First", &[])));
        }
        let ticket = project.new_id();
        *work_mut(project, view)? = Work { ticket, review: None };
        let doc = project.parts.get::<HavokDocs>()?.get(current.doc)?;
        Ok((ticket, current, Source::of(project)?, doc.shared(), Symbols::of(doc).ok_or_else(gone)?))
    })?;
    cx.progress(0, 3)?;
    let external =
        |input: &BehaviorMergeInput| source.read_external(Path::new(&input.path), &input.entry, Some(&current.binder));
    let incoming = external(&args.source)?
        .ok_or_else(|| AppError::not_found("The selected behavior was not found in the other file."))?;
    cx.progress(1, 3)?;
    let base = match &args.base {
        Some(input) => external(input)?,
        None => source.read_original(&current.binder, &current.entry)?,
    }
    .ok_or_else(|| AppError::not_found("The base behavior is missing. Select an external base file."))?;
    if !std::ptr::eq(doc.objects.registry(), incoming.objects.registry())
        || !std::ptr::eq(doc.objects.registry(), base.objects.registry())
    {
        return Err(AppError::refused("The selected behaviors use different versions of Havok."));
    }
    let base_symbols =
        Symbols::new(&base).ok_or_else(|| AppError::invalid("The selected base has no behavior graph."))?;
    cx.progress(2, 3)?;
    let meta = HavokMeta::of(cx.shared());
    let plan = compare::analyse(
        Behavior::new(&base, &base_symbols),
        Behavior::new(&doc, &symbols),
        Arc::new(incoming),
        &meta,
    )?;
    cx.progress(3, 3)?;
    cx.edit(|project| {
        if target(project, view)? != current
            || project.documents().is_unsaved(current.doc)
            || work(project, view)?.ticket != ticket
        {
            return Err(stale());
        }
        let review = Review {
            target: current,
            input: args,
            run: ticket,
            revision: 0,
            plan: Arc::new(plan),
            choices: Choices::default(),
        };
        let info = review.info(false);
        work_mut(project, view)?.review = Some(review);
        Ok(info)
    })
}

fn choose(project: &mut Project, args: BehaviorMergePick) -> Result<BehaviorMergeReview> {
    args.review.check(project)?;
    let review = work_mut(project, args.review.view)?.review.as_mut().ok_or_else(stale)?;
    let row = |i: u32| review.plan.changes.get(i as usize).ok_or_else(stale);
    let choice = args.choice;
    match args.scope {
        BehaviorMergeScope::Strategy => review.choices.strategy = choice,
        BehaviorMergeScope::Owner { row: id } => {
            let change = row(id)?;
            if change.rule != Rule::Conflict {
                return Err(AppError::invalid("Only conflicting items can choose a side."));
            }
            review.choices.items.insert(change.owner.clone(), choice);
        }
        BehaviorMergeScope::Field { row: id } => {
            if row(id)?.rule == Rule::Always {
                return Err(AppError::invalid("This change is automatic."));
            }
            review.choices.rows.insert(id as usize, choice);
        }
        BehaviorMergeScope::All { group } => {
            for (i, change) in review.plan.changes.iter().enumerate() {
                if change.kind() == group && change.rule != Rule::Always {
                    review.choices.rows.insert(i, choice);
                }
            }
        }
    }
    review.revision += 1;
    Ok(review.info(false))
}

fn apply(cx: &TaskContext, args: BehaviorMergeRun) -> Result<BehaviorMergeResult> {
    let doc = cx.read(|project| Ok(args.check(project)?.target.doc))?;
    let character = open_character_file(cx, doc)?;
    let (ctx, doc, character, plan, choices) = cx.edit(|project| {
        project.take_back()?;
        let review = args.check(project)?;
        let docs = project.parts.get::<HavokDocs>()?;
        let character = character.map(|id| docs.get(id).cloned()).transpose()?;
        Ok((Context::of(project)?, docs.get(doc)?.clone(), character, review.plan.clone(), review.choices.clone()))
    })?;
    let (action, result) = apply::apply(ctx, &doc, character.as_ref(), &plan, &choices)?;
    cx.check()?;
    cx.edit(|project| {
        project.take_back()?;
        let review = args.check(project)?;
        if !Arc::ptr_eq(&review.plan, &plan) {
            return Err(stale());
        }
        if let Some(other) = character {
            if project.parts.get::<HavokDocs>()?.get(other.id)?.changes() != other.changes() {
                return Err(stale());
            }
        }
        if let Some(action) = action {
            project.execute(history(args.view), Box::new(action))?;
            *work_mut(project, args.view)? = Work::default();
        }
        Ok(result)
    })
}
