//! Problems (`EmevdProblemsTool.cs`): the checks of every event of a file, as it is now.

use std::sync::Arc;

use indexmap::IndexMap;
use parking_lot::Mutex;
use sb_contract::list::{ListContent, ListSelection};
use sb_contract::{ListRow, ListSource, Project, Registry, Result};
use sb_core::filter::{Candidate, Filter};
use sb_process::event_flags::EventFlags;
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use ts_rs::TS;

use super::{active_line, clicked, parsed, words, Tools};
use crate::emevd_core::{check, check_own_flags, Content, EmevdData, EventFile, Problem, ProblemKind, Script};
use crate::ui::{EmevdViews, OfView};

pub(super) fn register(r: &mut Registry) {
    r.query("emevd/problems", |project, args: OfView| problems(project, args.view));
    r.list("emevd/problems", Arc::new(Problems));
}

/// The problems of the file that a view shows. There are no `docs`: a line can start an event of another file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "EmevdProblems")]
pub struct FileProblems {
    pub version: u32,
    pub file: String,
    pub count: usize,
    /// How many there are of each kind.
    pub kinds: Vec<(ProblemKind, usize)>,
}

/// One of an event, or of a line of it.
struct Found {
    event: u32,
    line: Option<u32>,
    problem: Problem,
}

type FoundInFile = Arc<Vec<Found>>;

/// The problems that were asked for last. A page asks for the count, the rows and each window of them.
#[derive(Default)]
pub(super) struct Checked(Mutex<Option<(Key, FoundInFile)>>);

/// The file, the version of the project and whether it is known which flags the game stores.
type Key = (u32, u32, bool);

fn found(project: &Project, view: u32) -> Result<Option<(&EventFile, FoundInFile)>> {
    let data = EmevdData::of(project)?;
    let Some(file) = EmevdViews::of(project, view)?.file(project)? else { return Ok(None) };
    let Some(content) = file.content() else { return Ok(None) };
    let flags = project.parts.get::<EventFlags>().ok().and_then(EventFlags::allocation);
    let key = (file.id, project.version(), flags.is_some());
    let kept = project.parts.get::<Tools>().ok().map(|tools| &tools.problems.0);
    let known = kept.and_then(|kept| kept.lock().as_ref().filter(|(of, _)| *of == key).map(|(_, found)| found.clone()));
    if let Some(found) = known {
        return Ok(Some((file, found)));
    }
    let is_stored = flags.map(|flags| move |flag: i64| flags.is_stored(flag));
    let is_stored = is_stored.as_ref().map(|is_stored| is_stored as &dyn Fn(i64) -> bool);
    let found = Arc::new(check_file(data, file, content, is_stored));
    if let Some(kept) = kept {
        *kept.lock() = Some((key, found.clone()));
    }
    Ok(Some((file, found)))
}

/// Problems in a loaded file, including event-flag checks when the allocation is known.
/// Event IDs here are the ones in the file, independent of the selected view.
pub fn file_problems(project: &Project, id: u32) -> Result<Vec<(i64, Problem)>> {
    let data = EmevdData::of(project)?;
    let file = data.file(id)?;
    let flags = project.parts.get::<EventFlags>().ok().and_then(EventFlags::allocation);
    let stored = flags.map(|flags| move |flag: i64| flags.is_stored(flag));
    let stored = stored.as_ref().map(|s| s as &dyn Fn(i64) -> bool);
    check_file(data, file, file.read()?, stored)
        .into_iter()
        .map(|found| Ok((data.find_event(found.event)?.event.event().id, found.problem)))
        .collect()
}

fn check_file(
    data: &EmevdData,
    file: &EventFile,
    content: &Content,
    is_stored: Option<&dyn Fn(i64) -> bool>,
) -> Vec<Found> {
    let layouts = data.layouts(content);
    let find_event = |id: i64| data.resolve(file, id).map(|(_, event)| event.event());
    let of_event = |event: usize, problem: Problem| {
        let event = &content.events()[event];
        Found { event: event.uid, line: problem.line.and_then(|line| event.lines().get(line).copied()), problem }
    };
    let mut found = Vec::new();
    for (index, event) in content.events().iter().enumerate() {
        let problems = check(&Script::new(layouts, event.event()), Some(&find_event), is_stored);
        found.extend(problems.into_iter().map(|problem| of_event(index, problem)));
    }
    if let Some(is_stored) = is_stored {
        let events: Vec<_> = content.events().iter().map(|event| event.event()).collect();
        let own = check_own_flags(layouts, &file.name, &events, &find_event, is_stored);
        found.extend(own.into_iter().map(|(event, problem)| of_event(event, problem)));
    }
    found
}

fn problems(project: &Project, view: u32) -> Result<Option<FileProblems>> {
    let Some((file, found)) = found(project, view)? else { return Ok(None) };
    let mut kinds = IndexMap::new();
    for found in found.iter() {
        *kinds.entry(found.problem.kind).or_default() += 1;
    }
    Ok(Some(FileProblems {
        version: project.version(),
        file: file.name.clone(),
        count: found.len(),
        kinds: kinds.into_iter().collect(),
    }))
}

/// `emevd/problems` with `{ view, filter, exact }`. Cells: where, the kind as a key, a number or name to it, and for a flag why the
/// game doesn't store it. A row is the place among all problems of the file. A click goes there.
struct Problems;

#[derive(Debug, Clone, Deserialize)]
struct Shown {
    view: u32,
    filter: String,
    exact: bool,
}

impl ListSource for Problems {
    fn build(&self, project: &Project, args: &Json) -> Result<ListContent> {
        let args: Shown = parsed(args)?;
        let (Some((_, found)), words) = (found(project, args.view)?, words(project)) else {
            return Ok(ListContent::default());
        };
        let (filter, data) = (Filter::parse(&args.filter, args.exact), EmevdData::of(project)?);
        let is_shown = |found: &Found| {
            let id = data.find_event(found.event).map(|at| at.event.event().id.to_string()).unwrap_or_default();
            filter.matches(&Candidate::new(&id).alias(words.get(&found.problem.kind.key())))
        };
        let rows = (0..).zip(found.iter()).filter(|(_, found)| is_shown(found)).map(|(row, _)| row).collect();
        Ok(ListContent { rows, docs: Vec::new() })
    }

    fn rows(&self, project: &Project, args: &Json, ids: &[u32]) -> Result<Vec<ListRow>> {
        let args: Shown = parsed(args)?;
        let Some((_, found)) = found(project, args.view)? else {
            return Ok(ids.iter().map(|id| ListRow::gone(*id)).collect());
        };
        let (data, words) = (EmevdData::of(project)?, words(project));
        let flags = project.parts.get::<EventFlags>().ok();
        let active = active_line(project, args.view);
        let row = |id: &u32| {
            let one = found.get(*id as usize);
            let at = one.and_then(|one| Some((one, data.find(one.line.unwrap_or(one.event)).ok()?)));
            let Some((Found { line, problem, .. }, at)) = at else { return ListRow::gone(*id) };
            let event = at.event.event().id;
            let place = match at.line {
                Some(line) => words.format("EMEVD_ProblemsTool_Where_Line", &[&event, &line]),
                None => words.format("EMEVD_ProblemsTool_Where_Event", &[&event]),
            };
            let flag = (problem.kind == ProblemKind::UnallocatedFlag).then(|| problem.detail.parse().ok()).flatten();
            let warning = flag.and_then(|flag| flags?.warning(flag)).unwrap_or_default();
            let is_active = line.is_some() && active == *line;
            let cells = vec![place, problem.kind.key(), problem.detail.clone(), warning];
            ListRow { selected: is_active, active: is_active, ..ListRow::new(*id, cells) }
        };
        Ok(ids.iter().map(row).collect())
    }

    fn select(&self, project: &mut Project, args: &Json, selection: ListSelection) -> Result<()> {
        let args: Shown = parsed(args)?;
        let Some(row) = clicked(&selection) else { return Ok(()) };
        let to = found(project, args.view)?.and_then(|(_, found)| {
            let found = found.get(row as usize)?;
            Some(found.line.unwrap_or(found.event))
        });
        to.map_or(Ok(()), |to| EmevdViews::jump_to(project, args.view, to))
    }
}
