//! Long lists. Rust filters and sorts and keeps the order; the page asks for the rows on screen.

use std::collections::BTreeMap;
use std::sync::Arc;

use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use ts_rs::TS;

use crate::edit::DocId;
use crate::host::Project;
use crate::registry::Registry;
use crate::{AppError, Result};

/// An open list. One of the project's ids.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, TS)]
pub struct ListId(pub u32);

/// Fills one kind of list. `args` is what the page opened it with: the view, a filter, an order.
#[allow(unused_variables)]
pub trait ListSource: Send + Sync {
    /// The ids of all rows in order, filtered and sorted. A heading is a row with an id of its own.
    fn build(&self, project: &Project, args: &Json) -> Result<ListContent>;

    /// The rows for these ids, in the same order. For an object that is gone since, [`ListRow::gone`].
    fn rows(&self, project: &Project, args: &Json, ids: &[u32]) -> Result<Vec<ListRow>>;

    /// What typing in the list searches. The first cell unless the source says otherwise.
    fn text(&self, project: &Project, args: &Json, id: u32) -> Result<String> {
        let rows = self.rows(project, args, &[id])?;
        Ok(rows.into_iter().next().and_then(|row| row.cells.into_iter().next()).unwrap_or_default())
    }

    /// Changes the selection, which is kept in the view. Send `view-changed` when it did.
    fn select(&self, project: &mut Project, args: &Json, selection: ListSelection) -> Result<()> {
        Err(AppError::unsupported("Nothing can be selected in this list"))
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ListContent {
    pub rows: Vec<u32>,
    /// The documents it was made from. The page refreshes the list when one of them changes.
    pub docs: Vec<DocId>,
}

/// What [`ListSource::select`] gets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListSelection {
    pub ids: Vec<u32>,
    pub mode: SelectMode,
    /// The row that was clicked or moved to.
    pub active: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum SelectMode {
    Replace,
    Add,
    /// Selects those that aren't and the other way round.
    Toggle,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ListRow {
    pub id: u32,
    /// The texts to show. An empty one keeps its place.
    pub cells: Vec<String>,
    pub vanilla: VanillaStatus,
    pub depth: u8,
    /// Whether a branch of a tree is open. Null for a row without children.
    pub open: Option<bool>,
    pub heading: bool,
    pub selected: bool,
    /// The one of the selected rows that the other panels show.
    pub active: bool,
}

impl ListRow {
    pub fn new(id: u32, cells: Vec<String>) -> Self {
        Self {
            id,
            cells,
            vanilla: VanillaStatus::None,
            depth: 0,
            open: None,
            heading: false,
            selected: false,
            active: false,
        }
    }

    pub fn gone(id: u32) -> Self {
        Self::new(id, Vec::new())
    }
}

/// How something compares with the game's own copy, as `VanillaStatus.cs`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, TS)]
pub enum VanillaStatus {
    /// Not compared, or not yet.
    #[default]
    None,
    /// The file it is in has no vanilla copy, or it couldn't be read.
    NoVanilla,
    Unchanged,
    Modified,
    /// The game has nothing like it.
    Added,
}

/// The answer of `list/open` and `list/refresh`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ListInfo {
    pub list: ListId,
    pub version: u32,
    pub count: usize,
    pub docs: Vec<DocId>,
}

/// The rows on screen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ListWindow {
    pub list: ListId,
    /// The rows are from this version of the list. Drop them when a refresh has given a newer one.
    pub version: u32,
    pub count: usize,
    pub first: usize,
    pub rows: Vec<ListRow>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
pub struct OpenList {
    pub source: String,
    #[serde(default)]
    #[ts(type = "unknown")]
    pub args: Json,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
pub struct RefreshList {
    pub list: ListId,
    /// Null keeps those the list has.
    #[serde(default)]
    #[ts(type = "unknown")]
    pub args: Json,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, TS)]
pub struct ListArgs {
    pub list: ListId,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, TS)]
pub struct WindowOfList {
    pub list: ListId,
    pub first: usize,
    pub count: usize,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, TS)]
pub struct IndexInList {
    pub list: ListId,
    pub id: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
pub struct FindInList {
    pub list: ListId,
    pub text: String,
    /// Where to begin. The search goes on from the top after the last row.
    pub from: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
pub struct SelectInList {
    pub list: ListId,
    pub rows: SelectRows,
    pub mode: SelectMode,
}

/// Rows by id, because the page may show an older version of the list.
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(tag = "kind")]
pub enum SelectRows {
    One {
        id: u32,
    },
    /// All between two rows, in either order. `to` becomes the active row. It is the only one when `from` isn't there any more.
    Range {
        from: u32,
        to: u32,
    },
    All,
    Nothing,
}

/// The open lists of a project.
#[derive(Default)]
pub(crate) struct Lists(Mutex<BTreeMap<ListId, Arc<State>>>);

struct State {
    source: String,
    args: Json,
    version: u32,
    content: ListContent,
}

impl Lists {
    fn get(&self, list: ListId) -> Result<Arc<State>> {
        self.0.lock().get(&list).cloned().ok_or_else(closed)
    }
}

fn closed() -> AppError {
    AppError::not_found("The list is closed")
}

impl State {
    fn index(&self, id: u32) -> Option<usize> {
        self.content.rows.iter().position(|row| *row == id)
    }
}

pub fn register(r: &mut Registry) {
    r.query("list/open", |project, args: OpenList| {
        build(project, ListId(project.new_id()), args.source, args.args, true)
    });
    r.query("list/refresh", refresh);
    r.query("list/window", window);
    r.query("list/close", |project, args: ListArgs| {
        project.lists.0.lock().remove(&args.list);
        Ok(())
    });
    r.query("list/index", |project, args: IndexInList| Ok(project.lists.get(args.list)?.index(args.id)));
    r.query("list/find", find);
    r.edit("list/select", select);
}

fn build(project: &Project, list: ListId, source: String, args: Json, is_new: bool) -> Result<ListInfo> {
    // Before building: a change that comes in between leads to one refresh too many, not one too few
    let version = project.next_version();
    let content = project.shared.list_source(&source)?.build(project, &args)?;
    let info = ListInfo { list, version, count: content.rows.len(), docs: content.docs.clone() };
    let mut lists = project.lists.0.lock();
    let old = lists.get(&list).map(|old| old.version);
    if old.is_none() && !is_new {
        return Err(closed()); // while it was built, and nobody would close it again
    }
    // Two refreshes can overtake each other; the later one wins
    if old.is_none_or(|old| old < version) {
        lists.insert(list, Arc::new(State { source, args, version, content }));
    }
    Ok(info)
}

fn refresh(project: &Project, args: RefreshList) -> Result<ListInfo> {
    let old = project.lists.get(args.list)?;
    let new_args = if args.args.is_null() { old.args.clone() } else { args.args };
    build(project, args.list, old.source.clone(), new_args, false)
}

fn window(project: &Project, args: WindowOfList) -> Result<ListWindow> {
    let state = project.lists.get(args.list)?;
    let all = &state.content.rows;
    let first = args.first.min(all.len());
    let ids = &all[first..first.saturating_add(args.count).min(all.len())];
    let rows = project.shared.list_source(&state.source)?.rows(project, &state.args, ids)?;
    if rows.len() != ids.len() {
        return Err(AppError::internal(format!("\"{}\" gave {} rows for {}", state.source, rows.len(), ids.len())));
    }
    Ok(ListWindow { list: args.list, version: state.version, count: all.len(), first, rows })
}

fn find(project: &Project, args: FindInList) -> Result<Option<usize>> {
    let state = project.lists.get(args.list)?;
    let source = project.shared.list_source(&state.source)?;
    let wanted = args.text.to_lowercase();
    let count = state.content.rows.len();
    for index in (0..count).map(|step| (args.from % count + step) % count) {
        let text = source.text(project, &state.args, state.content.rows[index])?;
        if text.to_lowercase().starts_with(&wanted) {
            return Ok(Some(index));
        }
    }
    Ok(None)
}

fn select(project: &mut Project, args: SelectInList) -> Result<()> {
    let state = project.lists.get(args.list)?;
    let find = |id| state.index(id).ok_or_else(|| AppError::not_found("The row is gone"));
    let all = &state.content.rows;
    let (ids, active) = match args.rows {
        SelectRows::One { id } => (vec![all[find(id)?]], Some(id)),
        SelectRows::Range { from, to } => {
            let b = find(to)?;
            let a = state.index(from).unwrap_or(b);
            (all[a.min(b)..=a.max(b)].to_vec(), Some(to))
        }
        SelectRows::All => (all.clone(), None),
        SelectRows::Nothing => (Vec::new(), None),
    };
    let source = project.shared.list_source(&state.source)?.clone();
    source.select(project, &state.args, ListSelection { ids, mode: args.mode, active })
}
