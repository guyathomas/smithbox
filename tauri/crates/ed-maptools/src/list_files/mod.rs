//! The small files that list something for each map: what is loaded with it, and what its enemies are given. Package
//! `maptools-list-files` (tauri/docs/packages/maptools-list-files.md).

mod ai_threads;
mod entry_lists;
mod load_list;
mod load_lists;
mod part_tokens;
pub(crate) mod store;

pub use ai_threads::make_threads;
pub use load_list::{LoadList, LoadListLine};
pub use part_tokens::{read_tokens, write_tokens};
pub use store::ListFile;

use std::sync::Arc;

use ed_map::session::{MapSession, OpenMap, ToolFiles};
use ed_param::bank::ParamBanks;
use sb_contract::{AppError, Project, Registry, Result, SaveReport, TaskContext};
use sb_edit::PendingFile;
use sb_project::project_model::{FileKind, ProjectModel};
use sb_project::vfs::VfsPath;
use sb_settings::localization::Argument;
use sb_settings::Localization;
use serde::Deserialize;
use ts_rs::TS;

use ai_threads::AiThreads;
use entry_lists::EntryList;
use part_tokens::PartTokens;

pub fn register(r: &mut Registry) {
    r.service::<dyn ToolFiles>(Arc::new(Files));
    r.query("map/list-files/kinds", |project, (): ()| kinds(project));
    r.task("map/list-files/open", |cx, args: OfFile| open(&cx, args));
    r.task("map/list-files/save", |cx, args: OfKind| save(&cx, args.kind));
    r.edit("map/list-files/revert", |project, args: OfFile| revert(project, args));
    load_lists::register(r);
    entry_lists::register(r);
    part_tokens::register(r);
    ai_threads::register(r);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, Deserialize, TS)]
#[ts(rename = "MapListFileKind")]
pub enum Kind {
    LoadLists,
    EntryLists,
    /// Of Armored Core VI, as the next one.
    PartTokens,
    AiThreads,
}

impl Kind {
    fn files(self) -> FileKind {
        match self {
            Self::LoadLists => FileKind::LoadLists,
            Self::EntryLists => FileKind::EntryFileLists,
            Self::PartTokens => FileKind::PartsTokenIdLists,
            Self::AiThreads => FileKind::AiThreadInfos,
        }
    }
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "MapListFilesOfKind")]
pub struct OfKind {
    pub kind: Kind,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "MapListFile")]
pub struct OfFile {
    pub kind: Kind,
    /// Without it all of the kind.
    pub path: Option<String>,
}

/// Which of them the project has.
fn kinds(project: &Project) -> Result<Vec<Kind>> {
    let locator = &project.parts.get::<ProjectModel>()?.locator;
    let all = [Kind::LoadLists, Kind::EntryLists, Kind::PartTokens, Kind::AiThreads];
    Ok(all.into_iter().filter(|kind| !locator.list(kind.files()).is_empty()).collect())
}

/// Reads what isn't open yet. One that can't be read is in the log, and its tool says so.
fn open(cx: &TaskContext, OfFile { kind, path }: OfFile) -> Result<()> {
    let paths = match path {
        Some(path) => vec![VfsPath::new(&path)?],
        None => cx.read(|project| {
            let files = project.parts.get::<ProjectModel>()?.locator.list(kind.files()).iter();
            Ok(files.map(|file| file.path.clone()).collect())
        })?,
    };
    match kind {
        Kind::LoadLists => store::open::<LoadList>(cx, &paths),
        Kind::EntryLists => store::open::<EntryList>(cx, &paths),
        Kind::PartTokens => store::open::<PartTokens>(cx, &paths),
        Kind::AiThreads => store::open::<AiThreads>(cx, &paths),
    }
}

fn pending(project: &Project, kind: Kind) -> Vec<PendingFile> {
    match kind {
        Kind::LoadLists => store::pending::<LoadList>(project),
        Kind::EntryLists => store::pending::<EntryList>(project),
        Kind::PartTokens => store::pending::<PartTokens>(project),
        Kind::AiThreads => store::pending::<AiThreads>(project),
    }
}

/// Writes the unsaved ones of a kind, without the maps.
fn save(cx: &TaskContext, kind: Kind) -> Result<SaveReport> {
    sb_edit::save(cx, |project| Ok(pending(project, kind)))
}

/// Drops the changes, and the steps that made them. A file that was never written goes.
fn revert(project: &mut Project, OfFile { kind, path }: OfFile) -> Result<()> {
    let path = path.as_deref().map(VfsPath::new).transpose()?;
    match kind {
        Kind::LoadLists => store::revert::<LoadList>(project, path.as_ref()),
        Kind::EntryLists => store::revert::<EntryList>(project, path.as_ref()),
        Kind::PartTokens => store::revert::<PartTokens>(project, path.as_ref()),
        Kind::AiThreads => store::revert::<AiThreads>(project, path.as_ref()),
    }?;
    ed_map::page::tell_all(project);
    Ok(())
}

struct Files;

impl ToolFiles for Files {
    fn save(&self, project: &Project) -> Vec<PendingFile> {
        let all = [Kind::LoadLists, Kind::EntryLists, Kind::PartTokens, Kind::AiThreads];
        all.into_iter().flat_map(|kind| pending(project, kind)).collect()
    }

    fn unload(&self, project: &mut Project) {
        store::close::<LoadList>(project);
        store::close::<EntryList>(project);
        store::close::<PartTokens>(project);
        store::close::<AiThreads>(project);
    }
}

fn words(project: &Project, key: &str, values: &[&dyn Argument]) -> String {
    project.shared.get::<Localization>().format(key, values)
}

fn refused(project: &Project, key: &str, values: &[&dyn Argument]) -> AppError {
    AppError::refused(words(project, key, values))
}

/// A map that is loaded in the view.
fn loaded_map<'a>(project: &'a Project, view: u32, name: &str) -> Result<Option<&'a OpenMap>> {
    Ok(project.parts.get::<MapSession>()?.find(name).filter(|map| map.view() == view))
}

/// `None` when the param has no such row, and `Err` when it isn't loaded.
fn row_name(project: &Project, param: &str, id: i32) -> Result<Option<String>, ()> {
    let banks = project.parts.get::<ParamBanks>().map_err(|_| ())?;
    let param = banks.primary.get(param).ok_or(())?.param();
    let row = param.rows().iter().find(|row| row.id == id);
    Ok(row.map(|row| row.name.clone().unwrap_or_default().to_string()))
}

/// Without regard to case, as the lists of C# are filtered.
fn contains(text: &str, search: &str) -> bool {
    text.to_uppercase().contains(&search.to_uppercase())
}

/// `m10_00_00_00`.
fn is_map_name(name: &str) -> bool {
    let part = |part: &str| part.len() == 2 && part.bytes().all(|byte| byte.is_ascii_digit());
    name.strip_prefix('m').is_some_and(|name| name.split('_').count() == 4 && name.split('_').all(part))
}

/// Swaps one with the one before or after it, if there is one.
fn move_one<T>(all: &mut [T], at: usize, is_down: bool) {
    let other = if is_down { Some(at + 1) } else { at.checked_sub(1) };
    if let Some(other) = other.filter(|other| at.max(*other) < all.len()) {
        all.swap(at, other);
    }
}

/// The document that a list of the page is about.
fn docs<T: store::ListFile>(project: &Project, path: Option<&str>) -> Result<Vec<sb_contract::DocId>> {
    let Some(path) = path else { return Ok(Vec::new()) };
    let file = store::find::<T>(project, &VfsPath::new(path)?).and_then(Result::ok);
    Ok(file.map(|file| file.doc).into_iter().collect())
}
