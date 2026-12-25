//! The behaviors of Armored Core VI, which are `.bhv` state machines: loading, editing, checking, saving. Package
//! `havok-bhv-backend`. What the format is and what is known about it is in Claude/Documentation/Behavior.md.
//!
//! [`BhvBank`] is a part of the project. A file is changed by a [`BhvChange`], which is made from a [`BhvEdit`]; what a
//! deletion does to the rest of the file is asked before with [`delete_question`]. Objects go by their ids, see [`BhvFile`].
//! [`BhvSelection`] is the other part: what the windows show.

mod change;
mod checks;
mod edit;
mod enums;
mod file;
pub mod labels;
mod layout;
mod loading;
mod records;
mod remap;
mod saving;
mod selection;
mod status;

use std::collections::HashMap;
use std::sync::Arc;

use sb_contract::{AppError, DocId, HistoryId, Part, Registry, Result, VanillaStatus};
use sb_edit::IdBlocks;
use sb_project::vfs::{ProjectFiles, VfsPath};

pub use change::BhvChange;
pub use checks::{check, BhvCheckContext, BhvFinding, BhvProblem, BhvSeverity};
pub use edit::{delete_question, next_state_id, BhvDelete, BhvEdit, BhvValue, MAX_DATA_LENGTH};
pub use enums::{BhvEnum, BhvEnums};
pub use file::BhvFile;
pub use layout::{body_animation_slots, fields, preamble_state_slots, BhvField, BhvFieldType, BhvRefKind};
pub use loading::{load, unload, BhvEditor};
pub use records::{data, find_bytes, records, BhvPlace, BhvRecord, BhvRecordKind};
pub use remap::{count_animation_refs, count_state_refs, RefChange, RefSlot, Remap, Renumber};
pub use saving::pending_files;
pub use selection::BhvSelection;

use status::GameEntries;

/// The editor's id, also for the keys of its documents.
pub const EDITOR: &str = "behavior";

/// There is one view, and one history for all files.
pub const HISTORY: HistoryId = HistoryId { editor: EDITOR, view: 0 };

/// There are no commands: those are in the package of the user interface.
pub fn register(_: &mut Registry) {}

/// Every binder of the project with `.bhv` files.
#[derive(Debug, Default)]
pub struct BhvBank {
    binders: Vec<BhvBinder>,
    enums: Arc<BhvEnums>,
    /// The binder and the file in it.
    places: HashMap<DocId, (usize, usize)>,
    /// The file of each object, by blocks of ids.
    blocks: IdBlocks<DocId>,
    /// How often binders were saved, for [`load`], which reads them without a lock.
    saves: u32,
}

impl Part for BhvBank {}

/// A binder with behaviors, such as `/chr/c0200.behbnd.dcx`.
#[derive(Debug)]
pub struct BhvBinder {
    /// Without folder and extensions: `c0200`.
    pub name: String,
    pub path: VfsPath,
    files: Vec<BhvFile>,
    /// The `.bhv` entries that couldn't be read. They are saved as they are.
    pub unreadable: Vec<String>,
    /// How many entries of other types there are, such as the `.tae` files.
    pub other_entries: usize,
    game: Arc<GameEntries>,
}

impl BhvBinder {
    /// In the order of the binder.
    pub fn files(&self) -> &[BhvFile] {
        &self.files
    }
}

impl BhvBank {
    /// By name.
    pub fn binders(&self) -> &[BhvBinder] {
        &self.binders
    }

    pub fn enums(&self) -> &Arc<BhvEnums> {
        &self.enums
    }

    pub fn files(&self) -> impl Iterator<Item = &BhvFile> {
        self.binders.iter().flat_map(|binder| &binder.files)
    }

    pub fn file(&self, doc: DocId) -> Result<&BhvFile> {
        self.binder_and_file(doc).map(|(_, file)| file).ok_or_else(closed)
    }

    pub fn binder_of(&self, doc: DocId) -> Result<&BhvBinder> {
        self.binder_and_file(doc).map(|(binder, _)| binder).ok_or_else(closed)
    }

    /// The file of an object and where it is in it. `None` when the object is gone.
    pub fn find(&self, object: u32) -> Option<(&BhvFile, BhvPlace)> {
        let doc = self.blocks.get(object).copied().unwrap_or(DocId(object));
        let file = self.file(doc).ok()?;
        Some((file, file.place(object)?))
    }

    /// The file that a link names, and the state or animation record in it if there is one: `["select", "c0200", "w315.bhv",
    /// "11"]` or `[…, "animation", "4"]`. The last is an index, and what comes behind the file can be left out.
    pub fn linked(&self, command: &[&str]) -> Option<(&BhvFile, Option<u32>)> {
        let ["select", binder, file, rest @ ..] = command else { return None };
        let binder = self.binders.iter().find(|found| found.name.eq_ignore_ascii_case(binder))?;
        let file = binder.files.iter().find(|found| found.name().eq_ignore_ascii_case(file))?;
        let index = |text: &str| sb_params::parse_integer(text).ok();
        let place = match rest {
            ["animation", animation, ..] => index(animation).map(|animation| BhvPlace::Animation { animation }),
            [state, ..] => index(state).map(|state| BhvPlace::State { state }),
            [] => None,
        };
        Some((file, place.and_then(|place| file.object(place))))
    }

    /// How the saved file compares with the one in the game. `None` until that is known, and then [`status_version`]
    /// changes. That of a binder is [`ProjectFiles::status`] of its path.
    ///
    /// [`status_version`]: Self::status_version
    pub fn status(&self, files: &ProjectFiles, doc: DocId) -> VanillaStatus {
        let Some((binder, file)) = self.binder_and_file(doc) else { return VanillaStatus::None };
        match files.status(&binder.path) {
            // The others are true for every file of the binder
            VanillaStatus::Modified => binder.game.compare(files, &binder.path, file),
            status => status,
        }
    }

    /// Is another number whenever a [`status`](Self::status) or that of a binder may have changed.
    pub fn status_version(&self, files: &ProjectFiles) -> u32 {
        let of_files = self.binders.iter().map(|binder| binder.game.version());
        of_files.fold(files.status_version(), u32::wrapping_add)
    }

    fn binder_and_file(&self, doc: DocId) -> Option<(&BhvBinder, &BhvFile)> {
        let (binder, file) = *self.places.get(&doc)?;
        let binder = self.binders.get(binder)?;
        Some((binder, binder.files.get(file)?))
    }

    fn file_mut(&mut self, doc: DocId) -> Result<&mut BhvFile> {
        let place = self.places.get(&doc);
        let file = place.and_then(|(binder, file)| self.binders.get_mut(*binder)?.files.get_mut(*file));
        file.ok_or_else(closed)
    }
}

fn closed() -> AppError {
    AppError::not_found("The file isn't open any more")
}
