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

impl HavokBank {
    /// How a file of a saved binder compares with the game's file of the same name (`HavokBank.EntryStatus`). The binder needn't
    /// be open. `None` until [`refresh_statuses`] has compared them.
    pub fn status(&self, files: &ProjectFiles, binder: &VfsPath, name: &str) -> VanillaStatus {
        match binder_status(files, binder) {
            VanillaStatus::Modified => {
                let known = self.statuses.get(binder).and_then(|statuses| statuses.get(&to_lower_invariant(name)));
                known.copied().unwrap_or(VanillaStatus::None)
            }
            status => status,
        }
    }

    /// The same for a file of an open binder, as it is saved. `None` for one that isn't saved yet.
    pub fn status_of(&self, files: &ProjectFiles, file: u32) -> VanillaStatus {
        let binder = self.binder_of(file).ok();
        match binder.and_then(|binder| Some((binder, binder.stored.get(&file)?))) {
            Some((binder, Stored::Disk { name, .. })) => self.status(files, &binder.path, name),
            _ => VanillaStatus::None,
        }
    }

    /// Whether [`refresh_statuses`] has something to do.
    pub fn needs_statuses(&self, files: &ProjectFiles, binder: &VfsPath) -> bool {
        !self.statuses.contains_key(binder) && binder_status(files, binder) == VanillaStatus::Modified
    }
}

/// Compares the files of a saved binder with the game's. It reads both binders. When one can't be read, that is in the log, and
/// the files have no status until the binder is saved.
pub fn refresh_statuses(cx: &TaskContext, binder: &VfsPath) -> Result<()> {
    let (source, version) = cx.read(|project| {
        let version = project.parts.get::<HavokBank>()?.binder(binder).map(HavokBinder::version);
        Ok((Source::of(project)?, version))
    })?;
    let statuses = compare(&source, binder).unwrap_or_else(|error| {
        tracing::error!("Failed to compare {binder} with the game's copy: {error}");
        HashMap::new()
    });
    cx.edit(|project| {
        let bank = project.parts.get_mut::<HavokBank>()?;
        // Unless it was saved in the meantime
        if bank.binder(binder).map(HavokBinder::version) == version {
            bank.statuses.insert(binder.clone(), statuses);
        }
        Ok(())
    })
}

fn compare(source: &Source, binder: &VfsPath) -> Result<HashMap<String, VanillaStatus>> {
    let Some(ours) = source.container(From::Project, binder)? else { return Ok(HashMap::new()) };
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
    Ok(statuses)
}
