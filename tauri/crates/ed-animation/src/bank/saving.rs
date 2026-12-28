//! Writes the [work files](crate::work).

use std::sync::atomic::Ordering::Relaxed;

use indexmap::IndexMap;
use sb_contract::{AppError, Project, Result};
use sb_edit::{Edit, PendingFile, SaveFiles};
use sb_project::vfs::{ProjectFiles, WriteOptions};

use super::{is_same, AnimationBank, Version};
use crate::work::{write_base, write_keys, Manifest, ManifestClip, ManifestImport, WorkFolder};

/// The work files as one file of a save: the clips whose work changed, and the manifest last. The files of clips without work
/// are taken out, which moves them to the project's backups. `always` writes the manifest although nothing is unsaved.
pub(super) fn pending_files(project: &Project, always: bool) -> Result<Vec<PendingFile>> {
    let bank = project.parts.get::<AnimationBank>()?;
    let Ok(open) = bank.open() else { return Ok(Vec::new()) };
    if !always && !project.documents().is_unsaved(open.doc) {
        return Ok(Vec::new());
    }
    let folder = WorkFolder::new(&open.character.set)?;
    let manifest_path = folder.manifest()?;
    let has_folder = !open.stored.is_empty() || !open.unreadable.is_empty();
    let is_half_saved = open.is_half_saved.clone();
    let recovering = project.parts.get::<ProjectFiles>()?.writes_redirected();

    let mut edited: Vec<_> = open.edited.values().cloned().collect();
    edited.sort_by_key(|version| version.source.animation_id);
    let is_edited = |name: &str| edited.iter().any(|version| version.source.name.eq_ignore_ascii_case(name));
    let clips = edited.iter().map(|Version { source, clip }| ManifestClip {
        name: source.name.clone(),
        template: Some(source.template().map(|template| template.name.clone()).unwrap_or_default()),
        exported: !open.state(source.id).is_unexported,
        import: clip.imported_from.as_ref().map(|import| ManifestImport::of(import)),
    });
    // Work that couldn't be read is kept, unless there is new work on the clip
    let unreadable = open.unreadable.iter().filter(|clip| !is_edited(&clip.name)).cloned();
    let unavailable = if recovering { unreadable.clone().next() } else { None };
    let manifest = Manifest {
        clips: clips.chain(unreadable).collect(),
        deleted: open.deleted.iter().map(|clip| clip.name.clone()).collect(),
        ..Manifest::default()
    };

    // A recovery folder starts empty. Even a clip unchanged since loading
    // needs its base and keys there when the manifest refers to it.
    let is_stored = |version: &Version| {
        let stored = open.stored.get(&version.source.id).map(|stored| &stored.clip);
        !recovering && !is_half_saved.load(Relaxed) && is_same(Some(&version.clip), stored)
    };
    let changed: Vec<_> = edited.iter().filter(|version| !is_stored(version)).cloned().collect();
    let gone = open.stored.values().map(|version| version.source.name.clone()).filter(|name| !is_edited(name));
    let gone: Vec<_> = gone.collect();

    let mut paths = vec![manifest_path.clone()];
    for name in changed.iter().map(|version| &version.source.name).chain(&gone) {
        paths.extend([folder.base(name)?, folder.keys(name)?]);
    }
    let words = open.character.format.words.clone();
    let character = open.character.clone();
    let name = folder.path().as_str().to_owned();
    let is_writing = is_half_saved.clone();
    let write = move |files: &SaveFiles| {
        let files = files.files();
        let is_there = has_folder || files.project().exists(&manifest_path);
        if !is_there && manifest.clips.is_empty() && manifest.deleted.is_empty() {
            return Ok(());
        }
        is_writing.store(true, Relaxed);
        let write = || -> Result<()> {
            for name in &gone {
                files.remove(&folder.base(name)?)?;
                files.remove(&folder.keys(name)?)?;
            }
            // Written again after each save, so that copies of the old ones would only pile up
            let options = WriteOptions::NO_COPIES;
            for Version { source, clip } in &changed {
                files.write(&folder.base(&source.name)?, &write_base(clip)?, &options)?;
                let keys = write_keys(&source.name, clip, character.skeleton())?;
                files.write(&folder.keys(&source.name)?, keys.as_bytes(), &options)?;
            }
            files.write(&manifest_path, manifest.write()?.as_bytes(), &options)?;
            // Keep all recoverable work, but don't claim the character was
            // recovered in full when a listed clip was never loaded.
            if let Some(entry) = &unavailable {
                let path = folder.path().as_str();
                let message = words.format("ANIM_Work_Clip_Load_Failed", &[&entry.name.as_str(), &path]);
                return Err(AppError::not_found(message));
            }
            Ok(())
        };
        write().map_err(|error| {
            let message = words.format("ANIM_Work_Save_Failed", &[&folder.path().as_str()]);
            AppError { message, ..error.clone().with_details(error.to_string()) }
        })
    };
    let (doc, saved) = (open.doc, edited.iter().map(|version| (version.source.id, version.clone())));
    let saved: IndexMap<_, _> = saved.collect();
    Ok(vec![PendingFile::new(name, vec![doc], paths, write).on_saved(move |project| {
        AnimationBank::sources_changed(project);
        let Ok(bank) = project.parts.get_mut::<AnimationBank>() else { return };
        if let Some(open) = bank.open.as_mut().filter(|open| open.doc == doc) {
            is_half_saved.store(false, Relaxed);
            open.stored = saved;
        }
    })])
}
