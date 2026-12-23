use std::collections::HashMap;

use sb_contract::{Result, TaskContext, VanillaStatus};
use sb_io::encoding::to_lower_invariant;
use sb_project::vfs::{ProjectFiles, VfsPath};

use super::binder::Stored;
use super::container::data_path;
use super::source::{originals, From, Source};
use super::{HavokBank, HavokBinder};

/// How a saved binder compares with the game's (`HavokBank.BinderStatus`). `None` until that is known, see
/// [`ProjectFiles::status`].
pub fn binder_status(files: &ProjectFiles, binder: &VfsPath) -> VanillaStatus {
    match (files.status(binder), data_path(binder)) {
        (VanillaStatus::Unchanged, Some(data)) => match files.status(&data) {
            // C# has it as unchanged until the data is compared
            status @ (VanillaStatus::None | VanillaStatus::Modified) => status,
            _ => VanillaStatus::Unchanged,
        },
        (status, _) => status,
    }
}

impl HavokBinder {
    /// How a file, as it is saved, compares with the game's file of the same name (`HavokBank.EntryStatus`). `None` until
    /// [`refresh_statuses`] has compared them, and for a file that isn't saved yet.
    pub fn status(&self, files: &ProjectFiles, file: u32) -> VanillaStatus {
        let Some(Stored::Disk { name, .. }) = self.stored.get(&file) else { return VanillaStatus::None };
        let status = binder_status(files, &self.path);
        if status != VanillaStatus::Modified {
            return status;
        }
        let known = self.statuses.as_ref().and_then(|statuses| statuses.get(&to_lower_invariant(name)));
        known.copied().unwrap_or(VanillaStatus::None)
    }

    /// Whether [`refresh_statuses`] has something to do.
    pub fn needs_statuses(&self, files: &ProjectFiles) -> bool {
        self.statuses.is_none() && binder_status(files, &self.path) == VanillaStatus::Modified
    }
}

/// Compares the files of a saved binder with the game's. It reads both binders.
pub fn refresh_statuses(cx: &TaskContext, binder: &VfsPath) -> Result<()> {
    let (source, version) = cx.read(|project| {
        let version = project.parts.get::<HavokBank>()?.binder(binder).map(HavokBinder::version);
        Ok((Source::of(project)?, version))
    })?;
    let Some(ours) = source.container(From::Project, binder)? else { return Ok(()) };
    let game = source.container(From::Game, binder)?;
    let originals = game.as_ref().map(originals).unwrap_or_default();
    let status = |name: &str, data: &[u8]| match originals.get(name) {
        None => VanillaStatus::Added,
        Some(original) if *original == data => VanillaStatus::Unchanged,
        Some(_) => VanillaStatus::Modified,
    };
    let mut statuses = HashMap::with_capacity(ours.files().len());
    for file in ours.files() {
        let name = to_lower_invariant(file.name.as_deref().unwrap_or_default());
        let status = status(&name, &file.bytes);
        statuses.insert(name, status);
    }
    cx.edit(|project| {
        let binder = project.parts.get_mut::<HavokBank>()?.binders.get_mut(binder);
        // Saved in the meantime
        if let Some(binder) = binder.filter(|binder| Some(binder.version) == version) {
            binder.statuses = Some(statuses);
        }
        Ok(())
    })
}
