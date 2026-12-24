//! Used By (`EmevdCalledByTool.cs`): the lines that start the event of a view.
//!
//! The game looks for an event in the file of the line first, then in the shared ones. So an event of a map can only be started
//! from its own file, which is looked through at once, and a shared one from every file, which takes a search.

use std::sync::Arc;

use sb_contract::list::{ListContent, ListSelection};
use sb_contract::{ListRow, ListSource, Project, Registry, Result, TaskContext};
use sb_settings::Localization;
use serde::Serialize;
use serde_json::Value as Json;
use ts_rs::TS;

use super::{docs_of, found_rows, of_view, of_view_mut, parsed, scan_files, show_clicked, Found, ListArgs};
use crate::emevd_core::{call_lines, At, EmevdData};
use crate::ui::{event_label, EmevdViews, OfView};

pub(super) fn register(r: &mut Registry) {
    r.query("emevd/callers", |project, args: OfView| callers(project, args.view));
    r.task("emevd/callers/find", |cx, args: OfView| find(&cx, args.view));
    r.list("emevd/callers", Arc::new(Results));
}

/// Who starts the event of a view. There are no `docs`, as names come from many editors.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "EmevdCallers")]
pub struct Callers {
    pub version: u32,
    /// `10002000 name`
    pub event: String,
    #[ts(type = "number")]
    pub id: i64,
    pub file: String,
    /// Other files start it too, so `emevd/callers/find` has to look through them.
    pub shared: bool,
    /// For the list `emevd/callers`. Null for one that isn't shared.
    pub run: Option<u32>,
    /// Null when nobody has looked yet.
    pub found: Option<usize>,
}

pub(super) struct Last {
    event: u32,
    run: u32,
    found: Vec<Found>,
}

fn shown(project: &Project, view: u32) -> Result<Option<At<'_>>> {
    EmevdViews::of(project, view)?.event(project)
}

fn last(project: &Project, view: u32, event: u32) -> Option<&Last> {
    of_view(project, view)?.callers.as_ref().filter(|last| last.event == event)
}

/// The lines of an event that start `target` when they name its ID.
fn calls_in(data: &EmevdData, at: &At, id: i64) -> Vec<Found> {
    let script = data.script(at.content, at.event.event());
    let lines = call_lines(&script, id);
    lines.map(|line| Found { line: at.event.lines()[line.index], what: line.name() }).collect()
}

/// Whether an ID in a file leads to this event, and not to another one with the same ID.
fn leads_to(data: &EmevdData, from: &At, target: u32, id: i64) -> bool {
    data.resolve(from.file, id).is_some_and(|(_, event)| event.uid == target)
}

fn in_own_file(data: &EmevdData, target: &At) -> Vec<Found> {
    let (uid, id) = (target.event.uid, target.event.event().id);
    if !leads_to(data, target, uid, id) {
        return Vec::new();
    }
    let At { file, content, .. } = *target;
    content.events().iter().flat_map(|event| calls_in(data, &At { file, content, event, line: None }, id)).collect()
}

fn callers(project: &Project, view: u32) -> Result<Option<Callers>> {
    let Some(at) = shown(project, view)? else { return Ok(None) };
    let data = EmevdData::of(project)?;
    let (event, shared) = (at.event.event(), data.is_shared(at.file));
    let last = last(project, view, at.event.uid).filter(|_| shared);
    let found = match shared {
        true => last.map(|last| last.found.len()),
        false => Some(in_own_file(data, &at).len()),
    };
    Ok(Some(Callers {
        version: project.version(),
        event: event_label(project, at.file, event),
        id: event.id,
        file: at.file.name.clone(),
        shared,
        run: last.map(|last| last.run),
        found,
    }))
}

/// Looks through all files. How many there were.
fn find(cx: &TaskContext, view: u32) -> Result<usize> {
    let words = cx.shared().get::<Localization>();
    let Some((event, id, files)) = cx.read(|project| {
        let files = EmevdData::of(project)?.files().iter().map(|file| file.id).collect::<Vec<_>>();
        Ok(shown(project, view)?.map(|at| (at.event.uid, at.event.event().id, files)))
    })?
    else {
        return Ok(0);
    };
    cx.title(words.get("EMEVD_CalledByTool_Header"));
    let found = scan_files(cx, &files, |data, at| match leads_to(data, at, event, id) {
        true => Ok(calls_in(data, at, id)),
        false => Ok(Vec::new()),
    })?;
    let count = found.len();
    cx.uncancellable().edit(|project| {
        let run = project.new_id();
        of_view_mut(project, view)?.callers = Some(Last { event, run, found });
        Ok(count)
    })
}

/// `emevd/callers` with `{ view, run }`. Cells: where, and the name of the instruction. A click goes there.
struct Results;

fn found(project: &Project, args: ListArgs) -> Result<Vec<Found>> {
    let Some(at) = shown(project, args.view)? else { return Ok(Vec::new()) };
    let data = EmevdData::of(project)?;
    Ok(match args.run {
        Some(run) => {
            let last = last(project, args.view, at.event.uid).filter(|last| last.run == run);
            last.map(|last| last.found.clone()).unwrap_or_default()
        }
        None if data.is_shared(at.file) => Vec::new(),
        None => in_own_file(data, &at),
    })
}

impl ListSource for Results {
    fn build(&self, project: &Project, args: &Json) -> Result<ListContent> {
        let args: ListArgs = parsed(args)?;
        let rows: Vec<_> = found(project, args)?.iter().map(|found| found.line).collect();
        let mut docs = docs_of(EmevdData::of(project)?, rows.iter().copied());
        // A first call can come
        docs.extend(shown(project, args.view)?.map(|at| at.content.doc).filter(|doc| !docs.contains(doc)));
        Ok(ListContent { docs, rows })
    }

    fn rows(&self, project: &Project, args: &Json, ids: &[u32]) -> Result<Vec<ListRow>> {
        let args: ListArgs = parsed(args)?;
        found_rows(project, args.view, &found(project, args)?, ids)
    }

    fn select(&self, project: &mut Project, args: &Json, selection: ListSelection) -> Result<()> {
        show_clicked(project, parsed::<ListArgs>(args)?.view, &selection)
    }
}
