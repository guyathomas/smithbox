//! How the files beside the MSB take part in a map: their packages register a [`MapBank`] each.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::Arc;

use sb_contract::{AppError, DocId, Project, Result, Shared, TaskContext};
use sb_edit::{PendingFile, SaveFiles};
use sb_maps::read::MapInfo;
use sb_project::project_model::ProjectModel;
use sb_project::vfs::{Text, VfsPath};
use sb_settings::Settings;

use super::{FileKind, OpenMap};

/// Puts what a bank read into the map, which was just opened. It has the lock of the project, so it must be short.
/// The document is that of the map, for [`MapSession::open_file`](super::MapSession::open_file).
pub type Publish = Box<dyn FnOnce(&mut Project, DocId) -> Result<()> + Send>;

/// Writes the files that belong to an MSB. It runs without the lock of the project.
pub type WriteWithMsb = Box<dyn FnOnce(&SaveFiles) -> Result<()> + Send>;

/// Reads and writes one kind of file beside the MSB. Registered with `r.service::<dyn MapBank>(Arc::new(..))`, one for
/// each kind.
///
/// A file that is missing or damaged isn't an error of the bank: it logs it and goes on with the others. When a method
/// fails or panics all the same, that is logged and the map loads without the bank.
pub trait MapBank: Send + Sync {
    /// The place of its files among those of a map, which are opened and saved in the order of [`FileKind`]. `MSB` is
    /// for a bank that has no files of its own and comes last.
    fn kind(&self) -> FileKind;

    /// Reads the files of a map, without a lock. The map shows when every bank is done. `None` when it has none.
    fn read(&self, cx: &TaskContext, map: &MapSource) -> Result<Option<Publish>>;

    /// What to write for an open map. `due` has the documents of its kind to save: the unsaved ones, or all if the user
    /// wants that. It isn't called without any. After an error they stay unsaved.
    ///
    /// [`PendingFile::on_saved`] tells the bank that a file was written.
    fn save(&self, project: &Project, map: &OpenMap, due: &[DocId]) -> Result<Vec<PendingFile>> {
        let _ = (project, map, due);
        Ok(Vec::new())
    }

    /// What belongs to the MSB but is in other files, such as the generators of Dark Souls II. After an error the MSB
    /// isn't written either.
    fn save_with_msb(&self, project: &Project, map: &OpenMap) -> Result<Option<WithMsb>> {
        let _ = (project, map);
        Ok(None)
    }

    /// The map is about to be closed: drops what the bank has of it.
    fn unload(&self, project: &mut Project, map: DocId) {
        let _ = (project, map);
    }
}

/// Files that a tool edits and that belong to no map. They are documents of this editor, which its save writes too.
/// Registered with `r.service::<dyn ToolFiles>(Arc::new(..))`.
pub trait ToolFiles: Send + Sync {
    /// What to write for those that are unsaved.
    fn save(&self, project: &Project) -> Vec<PendingFile>;

    /// The editor closes: drops them.
    fn unload(&self, project: &mut Project);
}

/// Files that are written right after the MSB. When one can't be, the map stays unsaved.
pub struct WithMsb {
    /// They are saved together with the map.
    pub docs: Vec<DocId>,
    pub paths: Vec<VfsPath>,
    pub write: WriteWithMsb,
}

/// What the files of a map are read with.
#[derive(Clone)]
pub struct MapSource {
    pub map: MapInfo,
    pub model: ProjectModel,
    pub settings: Arc<Settings>,
    /// The texts for errors.
    pub text: Text,
}

/// In the order of their files.
pub(super) fn banks(shared: &Shared) -> Vec<Arc<dyn MapBank>> {
    let mut banks = shared.services::<dyn MapBank>();
    banks.sort_by_key(|bank| bank.kind());
    banks
}

/// Runs something of a bank or of a load. A panic is an error, so that what runs after it isn't left out.
pub(super) fn guarded<R>(run: impl FnOnce() -> Result<R>) -> Result<R> {
    catch_unwind(AssertUnwindSafe(run))
        .unwrap_or_else(|_| Err(AppError::internal("Something went wrong inside Smithbox")))
}
