//! The four map list tools own separate files. Opening a list does not open an MSB,
//! and two views editing the same file share one document and its unsaved flag.
mod edit;
mod formats;
mod load;
mod page;
#[cfg(test)]
mod reference;
mod storage;

use ed_map::session::ToolFiles;
use formats::Content;
use sb_containers::DcxType;
use sb_contract::{AppError, DocId, Part, Project, Registry, Result};
use sb_project::{project_model::FileKind, vfs::VfsPath};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::Arc;
use ts_rs::TS;

pub fn register(r: &mut Registry) {
    r.service::<dyn ToolFiles>(Arc::new(storage::Lists));
    r.query("map/lists/files", page::files);
    r.query("map/lists/show", page::show);
    r.task("map/lists/open", storage::open);
    r.edit("map/lists/create", storage::create);
    r.edit("map/lists/edit", edit::edit);
    r.task("map/lists/import", edit::import);
    r.edit("map/lists/revert", storage::revert);
    r.task("map/lists/save", storage::save);
    r.task("map/lists/save-kind", storage::save_kind);
    r.edit("map/lists/revert-kind", storage::revert_kind);
    r.task("map/lists/blocks", storage::blocks);
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq, TS)]
enum ListKind {
    Load,
    Entry,
    Tokens,
    Threads,
}

impl ListKind {
    fn kind(self) -> FileKind {
        match self {
            Self::Load => FileKind::LoadLists,
            Self::Entry => FileKind::EntryFileLists,
            Self::Tokens => FileKind::PartsTokenIdLists,
            Self::Threads => FileKind::AiThreadInfos,
        }
    }
}

#[derive(Default)]
struct Bank(BTreeMap<DocId, File>);
impl Part for Bank {}

struct File {
    path: VfsPath,
    kind: ListKind,
    content: Arc<Content>,
    saved: Option<Saved>,
    compression: DcxType,
}

/// The editor snapshot for Revert and the exact encoded list it came from.
/// Re-encoding the snapshot can change padding, compression and unknown fields.
struct Saved {
    content: Arc<Content>,
    bytes: Arc<[u8]>,
}

fn bank(project: &Project) -> Option<&Bank> {
    project.parts.get::<Bank>().ok()
}

fn file(project: &Project, doc: DocId) -> Result<&File> {
    bank(project).and_then(|b| b.0.get(&doc)).ok_or_else(closed)
}

fn closed() -> AppError {
    AppError::invalid("The list is no longer open")
}

fn find(project: &Project, path: &VfsPath) -> Option<DocId> {
    bank(project)?.0.iter().find_map(|(&doc, f)| (f.path == *path).then_some(doc))
}

#[derive(Deserialize, TS)]
struct Revision {
    doc: DocId,
    version: u32,
}
