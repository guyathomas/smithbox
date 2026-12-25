//! Search and Problems (`HavokBehaviorSearchTool.cs`, `HavokBehaviorProblemsTool.cs`), which go through one or many files.

use std::collections::HashSet;
use std::sync::Arc;

use sb_contract::list::{ListContent, ListSelection};
use sb_contract::{AppError, DocId, ListRow, ListSource, Project, Registry, Result, TaskContext};
use sb_settings::Localization;
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use ts_rs::TS;

use super::{history, show};
use crate::behavior_core::{Found, KeptTarget, Problem, Scan, ScanScope, ScanState, Search, Target};
use crate::behavior_ui::Shown;
use crate::doc_model::{HavokDoc, HavokDocs, HavokMeta};
use crate::editor_ui::{args, HavokLinkTo, HavokViews};

pub(super) fn register(r: &mut Registry) {
    r.task("behavior/search", |cx: TaskContext, args: SearchBehaviors| run_search(&cx, args));
    r.task("behavior/check", |cx: TaskContext, args: CheckBehaviors| run_check(&cx, args));
    r.query("behavior/scan", |project, args: OfScan| info(project, args));
    r.list("behavior/scan/results", Arc::new(Results));
}

/// The last run of each tool.
#[derive(Debug, Default)]
pub(super) struct Scans {
    search: Kept<Found>,
    problems: Kept<Problem>,
}

#[derive(Debug)]
struct Kept<T> {
    scan: Scan<T>,
    scope: Option<ScanScope>,
    /// For the scope of one file.
    doc: Option<DocId>,
}

impl<T> Default for Kept<T> {
    fn default() -> Self {
        Self { scan: Scan::default(), scope: None, doc: None }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
enum BehaviorScanTool {
    Search,
    Problems,
}

#[derive(Debug, Clone, Deserialize, TS)]
struct SearchBehaviors {
    view: u32,
    scope: ScanScope,
    search: Search,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
struct CheckBehaviors {
    view: u32,
    scope: ScanScope,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "OfBehaviorScan")]
struct OfScan {
    view: u32,
    tool: BehaviorScanTool,
}

/// What a tool has to say about its last run, also while that isn't over.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
struct BehaviorScanInfo {
    /// Another number for each run. The list needs it, and `count`, to know that there are other rows.
    run: u32,
    state: ScanState,
    /// Null before the first run.
    scope: Option<ScanScope>,
    /// The file, when the scope was one.
    doc: Option<DocId>,
    count: usize,
    files: usize,
    /// That it was stopped, or that there is more.
    notes: Vec<String>,
    /// The first files that couldn't be read, with the reasons.
    failed: Vec<String>,
}

/// So many files that couldn't be read are named.
const FAILED: usize = 30;

fn scans(project: &Project, view: u32) -> Result<&Scans> {
    Ok(&project.parts.get::<HavokViews>()?.get(history(view))?.tools.scans)
}

/// The scan of a tool, for a new run of it.
fn begin<T>(
    cx: &TaskContext,
    view: u32,
    scope: ScanScope,
    kept: impl FnOnce(&mut Scans) -> &mut Kept<T>,
) -> Result<Scan<T>> {
    cx.edit(|project| {
        let doc = Shown::of(project, view)?.map(|shown| shown.doc.id).filter(|_| scope == ScanScope::File);
        let kept = kept(&mut project.parts.get_mut::<HavokViews>()?.get_mut(history(view))?.tools.scans);
        *kept = Kept { scope: Some(scope), doc, scan: kept.scan.clone() };
        Ok(kept.scan.clone())
    })
}

fn run_search(cx: &TaskContext, args: SearchBehaviors) -> Result<()> {
    cx.title(cx.shared().get::<Localization>().get("HAVOK_SearchTool_Header"));
    let SearchBehaviors { view, scope, search } = args;
    let scan = begin(cx, view, scope, |scans| &mut scans.search)?;
    let meta = HavokMeta::of(cx.shared());
    scan.run(cx, history(view), scope, |behavior, sink| search.find(behavior, &meta, sink))
}

fn run_check(cx: &TaskContext, args: CheckBehaviors) -> Result<()> {
    cx.title(cx.shared().get::<Localization>().get("HAVOK_ProblemsTool_Header"));
    let CheckBehaviors { view, scope } = args;
    let scan = begin(cx, view, scope, |scans| &mut scans.problems)?;
    let meta = HavokMeta::of(cx.shared());
    scan.run(cx, history(view), scope, |behavior, sink| {
        for problem in behavior.problems(&meta) {
            if sink.is_full() {
                return;
            }
            let object = problem.object.clone();
            sink.add(problem, Target::Object(object));
        }
    })
}

fn info(project: &Project, args: OfScan) -> Result<BehaviorScanInfo> {
    let scans = scans(project, args.view)?;
    match args.tool {
        BehaviorScanTool::Search => info_of(project, &scans.search),
        BehaviorScanTool::Problems => info_of(project, &scans.problems),
    }
}

fn info_of<T>(project: &Project, kept: &Kept<T>) -> Result<BehaviorScanInfo> {
    let words = project.shared.get::<Localization>();
    let doc = checked(project, kept);
    kept.scan.read(|scanned| {
        let results = || scanned.results.iter().filter(|result| is_there(doc, result.target.as_ref()));
        let files: HashSet<_> = results().map(|result| Arc::as_ptr(&result.file)).collect();
        let failed = scanned.failed.iter().take(FAILED);
        Ok(BehaviorScanInfo {
            run: scanned.run() as u32,
            state: scanned.state,
            scope: kept.scope,
            doc: kept.doc,
            count: results().count(),
            files: files.len(),
            notes: if scanned.state == ScanState::Running { Vec::new() } else { scanned.notes(&words) },
            failed: failed.map(|(name, error)| format!("{name}: {}", error.message)).collect(),
        })
    })
}

/// The file whose problems are listed as long as their objects are in it.
fn checked<'a, T>(project: &'a Project, kept: &Kept<T>) -> Option<&'a HavokDoc> {
    project.parts.get::<HavokDocs>().ok()?.get(kept.doc?).ok()
}

fn is_there(doc: Option<&HavokDoc>, target: Option<&KeptTarget>) -> bool {
    doc.is_none_or(|doc| target.is_some_and(|target| target.find(doc).is_some()))
}

/// `{ view, tool, run, count }`. Cells: the file, the text, and the class and the name of the object. A click shows what the row is about, in its file.
struct Results;

#[derive(Debug, Clone, Copy, Deserialize)]
struct ResultArgs {
    view: u32,
    tool: BehaviorScanTool,
    run: u32,
}

/// What the rows need of a result.
type Line = [String; 3];

fn with_scan<R>(
    project: &Project,
    of: ResultArgs,
    read: impl FnOnce(&dyn AnyScan, Option<&HavokDoc>) -> R,
) -> Result<R> {
    let scans = scans(project, of.view)?;
    Ok(match of.tool {
        BehaviorScanTool::Search => read(&scans.search.scan, checked(project, &scans.search)),
        BehaviorScanTool::Problems => read(&scans.problems.scan, checked(project, &scans.problems)),
    })
}

/// A scan of whatever kind.
trait AnyScan {
    fn listed(&self, run: u32, doc: Option<&HavokDoc>) -> Vec<u32>;
    fn lines(&self, run: u32, rows: &[u32], words: &Localization) -> Vec<Option<Line>>;
    /// Where the binder is, the name of the file, and what is in it.
    fn place(&self, run: u32, row: u32) -> Option<(sb_project::vfs::VfsPath, String, Option<KeptTarget>)>;
}

trait Text {
    fn text(&self, words: &Localization) -> String;
}

impl Text for Found {
    fn text(&self, words: &Localization) -> String {
        Found::text(self, words)
    }
}

impl Text for Problem {
    fn text(&self, words: &Localization) -> String {
        Problem::text(self, words)
    }
}

impl<T: Text> AnyScan for Scan<T> {
    fn listed(&self, run: u32, doc: Option<&HavokDoc>) -> Vec<u32> {
        self.read(|scanned| {
            let results = scanned.results.iter().filter(|_| scanned.run() as u32 == run);
            (0..).zip(results).filter(|(_, result)| is_there(doc, result.target.as_ref())).map(|(row, _)| row).collect()
        })
    }

    fn lines(&self, run: u32, rows: &[u32], words: &Localization) -> Vec<Option<Line>> {
        self.read(|scanned| {
            let line = |row: &u32| {
                let result = scanned.results.get(*row as usize).filter(|_| scanned.run() as u32 == run)?;
                let object = match &result.target {
                    Some(KeptTarget::Object { locator, .. }) => format!("{}  {}", locator.class, locator.name),
                    _ => String::new(),
                };
                Some([result.file.label(), result.found.text(words), object])
            };
            rows.iter().map(line).collect()
        })
    }

    fn place(&self, run: u32, row: u32) -> Option<(sb_project::vfs::VfsPath, String, Option<KeptTarget>)> {
        self.read(|scanned| {
            let result = scanned.results.get(row as usize).filter(|_| scanned.run() as u32 == run)?;
            Some((result.file.binder.clone(), result.file.name.to_string(), result.target.clone()))
        })
    }
}

impl ListSource for Results {
    fn build(&self, project: &Project, of: &Json) -> Result<ListContent> {
        let of: ResultArgs = args(of)?;
        with_scan(project, of, |scan, doc| ListContent {
            rows: scan.listed(of.run, doc),
            docs: doc.map(|doc| doc.id).into_iter().collect(),
        })
    }

    fn rows(&self, project: &Project, of: &Json, rows: &[u32]) -> Result<Vec<ListRow>> {
        let of: ResultArgs = args(of)?;
        let words = project.shared.get::<Localization>();
        let lines = with_scan(project, of, |scan, _| scan.lines(of.run, rows, &words))?;
        let row = |(id, line): (&u32, Option<Line>)| match line {
            Some(cells) => ListRow::new(*id, cells.into()),
            None => ListRow::gone(*id),
        };
        Ok(rows.iter().zip(lines).map(row).collect())
    }

    fn select(&self, project: &mut Project, of: &Json, selection: ListSelection) -> Result<()> {
        let of: ResultArgs = args(of)?;
        let Some(row) = selection.active.or(selection.ids.first().copied()) else { return Ok(()) };
        let place = with_scan(project, of, |scan, _| scan.place(of.run, row))?;
        let (binder, path, target) = place.ok_or_else(|| AppError::not_found("The result isn't there any more"))?;
        show::go(project, of.view, &binder, HavokLinkTo::Path { path }, target)
    }
}
