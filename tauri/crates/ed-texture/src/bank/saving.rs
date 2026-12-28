//! Writes the containers with unsaved textures (`BinderContents.Save`). A binder is read again and only the edited TPFs are put
//! into it, so that everything else keeps its bytes.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, OnceLock};

use rayon::prelude::*;
use sb_assets::Tpf;
use sb_containers::{unwrap_dcx, BinderFile};
use sb_contract::event::TexturesSaved;
use sb_contract::{AppError, DocId, Event, Project, Result, Shared, TaskContext, UnsavedFile};
use sb_edit::{Edit, PendingFile};
use sb_io::encoding::to_lower_invariant;
use sb_io::SoulsFile;
use sb_project::project_model::compress_for_save;
use sb_project::vfs::VfsPath;

use super::container::{fingerprint, Container, ContainerFile, ContainerKind, Members, Original, Place, Places};
use super::loading::Joined;
use super::reading::{data_path, is_tpf_name, Reader};
use super::{text_of, TextureBank, VanillaTextures, EDITOR};
use crate::icons::Icons;

/// Something that is loaded, saved and unloaded with the textures, such as the layouts of icon sheets and the Scaleform movies.
/// `r.service::<dyn SavedWithTextures>(..)` registers it. Its documents have the keys of this editor.
#[allow(unused_variables)]
pub trait SavedWithTextures: Send + Sync {
    /// Runs after the containers are known.
    fn load(&self, cx: &TaskContext) -> Result<()> {
        Ok(())
    }

    fn unload(&self, project: &mut Project) {}

    fn unsaved(&self, project: &Project) -> Vec<UnsavedFile>;

    /// What the next save writes. Send `textures-saved` in their `on_saved` when others show what is in them.
    fn pending_files(&self, project: &Project) -> Result<Vec<PendingFile>>;

    fn mark_unsaved(&self, project: &mut Project);
}

pub(super) fn joined(shared: &Shared) -> Joined {
    shared.services()
}

/// All containers with unsaved edits, and what is saved with them.
pub(super) fn pending_files(project: &Project) -> Result<Vec<PendingFile>> {
    let bank = project.parts.get::<TextureBank>()?;
    let unsaved = project.documents().unsaved(EDITOR).map(|(doc, _)| doc);
    let unsaved: Vec<_> = unsaved.filter(|doc| bank.container(*doc).is_ok()).collect();
    let mut files = unsaved.into_iter().map(|doc| pending_file(project, doc)).collect::<Result<Vec<_>>>()?;
    for part in joined(&project.shared) {
        files.extend(part.pending_files(project)?);
    }
    Ok(files)
}

/// The files of one open container, for a save of another editor that edited it, such as the Map Editor's Texture Transfer. Once
/// they are written the container counts as saved, and `textures-saved` tells the scenes and icons.
pub fn pending_file(project: &Project, doc: DocId) -> Result<PendingFile> {
    let container = Arc::new(project.parts.get::<TextureBank>()?.container(doc)?.clone());
    let reader = Reader::new(project)?;
    let (paths, saved) = (container.paths(), container.clone());
    let members = Arc::new(OnceLock::new());
    let retained = members.clone();
    let write = move |files: &sb_edit::SaveFiles| {
        let review = files.files().review_write(&container.paths())?;
        let built = build(&reader, &container, None).map_err(|error| {
            let words = &reader.words;
            let message = words.format("TEXVIEW_Save_Log_Failed_Container", &[&container.entry.path.as_str()]);
            AppError { message, ..error.clone().with_details(error.message) }
        })?;
        let writes: Vec<_> = built.parts.iter().map(|(path, data)| (path, data.as_slice())).collect();
        files.write_reviewed(review, &writes)?;
        let _ = retained.set(built.members);
        Ok(())
    };
    let name = saved.entry.path.as_str().to_owned();
    Ok(PendingFile::new(name, vec![doc], paths, write).on_saved(move |project| {
        let Ok(bank) = project.parts.get_mut::<TextureBank>() else { return };
        if let Some(container) = bank.containers.iter_mut().find(|container| container.doc == doc) {
            let gone = bank.gone_files.values_mut().filter(|(of, _)| *of == doc).map(|(_, file)| file);
            container.saved(&saved, gone);
            if let Some(members) = members.get() {
                container.members = members.clone();
            }
        }
        written(project, &saved.paths());
    }))
}

/// Notes that the project has these containers, and tells everyone.
pub(super) fn written(project: &mut Project, paths: &[VfsPath]) {
    if let Ok(bank) = project.parts.get_mut::<TextureBank>() {
        bank.own.extend(paths.iter().map(|path| path.key().to_owned()));
        for container in &mut bank.containers {
            container.is_own |= paths.contains(&container.entry.path);
        }
    }
    if let Ok(vanilla) = project.parts.get_mut::<VanillaTextures>() {
        vanilla.forget(paths);
    }
    Icons::written(project);
    let files = paths.iter().map(|path| path.as_str().to_owned()).collect();
    project.emit(Event::TexturesSaved(TexturesSaved { project: project.id, files }));
}

/// Another name for a container and for the files in it that have its name.
pub(super) struct NewName<'a> {
    pub path: VfsPath,
    pub old: &'a str,
    pub new: &'a str,
}

/// The files of a container with its unsaved edits, and whether anything
/// outside the open document was kept from disk.
pub(super) struct Built {
    pub parts: Vec<(VfsPath, Vec<u8>)>,
    members: Arc<Members>,
}

pub(super) fn build(reader: &Reader, container: &Container, new_name: Option<&NewName>) -> Result<Built> {
    let path = &container.entry.path;
    let fs = reader.files.fs();
    let text = text_of(reader.words.clone());
    let written_path = new_name.map_or(path, |name| &name.path);
    if container.kind == ContainerKind::Loose {
        let (file, tpf) = container.tpfs().next().ok_or_else(super::gone)?;
        if new_name.is_none() && !reader.files.writes_redirected() {
            let original = file.place(container).and_then(|place| container.originals.get(place));
            if let Some(expected) = original.and_then(|file| file.tpf.as_deref()) {
                let current = reader.data(fs, path)?;
                if !matches_tpf(reader, expected, path.as_str(), &current)? {
                    return Err(AppError::conflict(format!(
                        "{path} changed outside this editor. Reload it before saving."
                    )));
                }
            }
        }
        let data = compress_for_save(tpf.tpf.to_bytes()?, tpf.compression, &text)?;
        return Ok(Built { parts: vec![(written_path.clone(), data)], members: Arc::default() });
    }

    // The overlay resolves each path separately. A surviving half is still project
    // data and must never be rebuilt using the game's offsets or texture bytes.
    let project = reader.files.project();
    let in_project = project.exists(path);
    if let Some(data) = data_path(path) {
        if project.exists(&data) != in_project {
            return Err(AppError::conflict(format!(
                "Only one of {path} and {data} is in the project. Restore the missing half before saving."
            )));
        }
    }
    // A lost binder must use the project's own format. The game can have
    // different name, ID, compression or offset tables, or no such file at all.
    let is_lost = container.is_own && !in_project;
    let (mut binder, compression) = if is_lost {
        let complete = !container.members.untracked && container.files().iter().all(|file| file.tpf().is_some());
        container.members.template.as_ref().filter(|_| complete).cloned().ok_or_else(|| {
            AppError::conflict(format!(
                "The original bytes of some members of {path} are unavailable. Restore the complete project binder before saving."
            ))
        })?
    } else {
        reader.binder(fs, path)?
    };
    // Compare the format itself. A stored ID of -1 is legal, as are binders
    // without an ID table, including those with new entries in this editor.
    if binder.has_ids() != container.has_ids {
        return Err(AppError::conflict(format!(
            "The ID table format of {path} changed outside this editor. Reload it before saving."
        )));
    }
    if !binder.format().has_names() && container.files().iter().any(|file| !file.name.is_empty()) {
        return Err(AppError::conflict(format!("The binder {path} cannot store named entries.")));
    }
    let on_disk = std::mem::take(binder.files_mut());
    let write = |file: &ContainerFile| -> Result<Option<Vec<u8>>> {
        // Missing entries need data, but an existing empty member can be an
        // intentional placeholder. Preserve it like any other untouched entry.
        let needs_data = is_lost || file.is_content_modified() || file.place(container).is_none();
        let Some(tpf) = file.tpf().filter(|_| needs_data) else { return Ok(None) };
        compress_for_save(tpf.tpf.to_bytes()?, tpf.compression, &text).map(Some)
    };
    let mut files = rebuild(reader, container, on_disk, is_lost, write)?;
    let mut members = captured_members(container, &files, is_lost);
    if let Some(name) = new_name {
        files.iter_mut().for_each(|file| rename(file, name));
    }
    *binder.files_mut() = files;
    let (first, second) = binder.write()?;
    drop(std::mem::take(binder.files_mut()));
    members.template = Some((binder, compression));
    let parts = match second {
        Some(second) => container.paths().into_iter().zip([first, second]).collect(),
        None => vec![(written_path.clone(), compress_for_save(first, compression, &text)?)],
    };
    Ok(Built { parts, members: Arc::new(members) })
}

/// A normal save preserves unrelated edits from disk. Recovery after complete
/// file loss is safe only when the document still represents the written bytes.
/// Don't adopt an outside edit as the new baseline for the editor's older TPF.
fn captured_members(container: &Container, files: &[BinderFile], lost: bool) -> Members {
    let mut members = Members { untracked: files.len() != container.files().len(), ..Members::default() };
    for (file, stored) in container.files().iter().zip(files) {
        if file.tpf().is_none() {
            members.untracked = true;
            continue;
        }
        let actual = fingerprint(&stored.bytes);
        let expected = if lost || file.is_content_modified() || file.place(container).is_none() {
            actual
        } else if let Some(expected) = container.members.hashes.get(&file.id) {
            *expected
        } else {
            members.untracked = true;
            continue;
        };
        members.untracked |= actual != expected
            || stored.flags != file.flags
            || (container.has_ids && stored.id != file.number)
            || (stored.flags.is_compressed() && stored.compression_type != file.compression);
        members.hashes.insert(file.id, expected);
    }
    members
}

/// Validate only entries this save would change or remove. Even the pair
/// (name, binder ID) can repeat, so a reordered binder needs a content check.
fn matches_original(
    reader: &Reader,
    original: &Original,
    source: &BinderFile,
    has_ids: bool,
    recover_content: bool,
) -> Result<bool> {
    if source.flags != original.flags || (has_ids && source.id != original.number) {
        return Ok(false);
    }
    let Some(tpf) = &original.tpf else { return Ok(true) };
    if recover_content {
        return Ok(true);
    }
    matches_tpf(reader, tpf, source.name.as_deref().unwrap_or_default(), &source.bytes)
}

fn matches_tpf(reader: &Reader, tpf: &Tpf, name: &str, bytes: &[u8]) -> Result<bool> {
    let Ok((bytes, _)) = unwrap_dcx(bytes, &reader.options) else { return Ok(false) };
    let expected = tpf.to_bytes()?;
    if bytes.as_ref() == expected {
        return Ok(true);
    }
    // A game file may have padding the writer normalizes. Compare both
    // decoded TPFs in that case, keeping all this work outside the edit lock.
    let Ok(actual) = reader.tpf(name, &bytes) else { return Ok(false) };
    Ok(actual.to_bytes().is_ok_and(|actual| actual == expected))
}

/// The files of a container in the order of the editor. Those that didn't change keep their bytes, which is why they are found by
/// their place on the disk and not by the name they have now.
fn rebuild(
    reader: &Reader,
    container: &Container,
    on_disk: Vec<BinderFile>,
    is_lost: bool,
    write: impl Fn(&ContainerFile) -> Result<Option<Vec<u8>>> + Sync,
) -> Result<Vec<BinderFile>> {
    let has_ids = container.has_ids;
    let mut added_ids = HashSet::new();
    let mut unchanged = HashSet::new();
    let mut recover_content = HashSet::new();
    let redirected = reader.files.writes_redirected();
    for file in container.files() {
        if let Some(place) = file.place(container) {
            if !file.is_modified() {
                unchanged.insert(place);
            } else if redirected
                && file.is_content_modified()
                && file.name == place.name
                && !place.name.is_empty()
                && place.occurrence == 0
            {
                // A redirected write can keep our texture edits beside an external revision.
                // Renames, deletions and repeated names still need the original bytes.
                let second = Place { name: place.name.clone(), occurrence: 1 };
                if !container.originals.contains_key(&second) {
                    recover_content.insert(place);
                }
            }
        } else if file.number >= 0 {
            added_ids.insert(file.number);
        }
    }
    let mut places = Places::default();
    let mut known = HashMap::with_capacity(on_disk.len());
    let mut foreign = Vec::new();
    for file in on_disk {
        let place = places.next(&file.name.as_deref().unwrap_or_default().into());
        let original = container.originals.get(&place);
        // Existing duplicates and binders without IDs are valid. Reject
        // only an ID newly claimed elsewhere while an insertion was pending.
        if has_ids && !is_lost && added_ids.contains(&file.id) && original.is_none_or(|old| old.number != file.id) {
            return Err(AppError::conflict(format!(
                "ID {} is now used by {} in {}. Reload the container before saving.",
                file.id, place.name, container.entry.path
            )));
        }
        if original.is_some() {
            known.insert(place, file);
        } else {
            foreign.push(file);
        }
    }

    // The save now holds the binder reservation. A second project may have
    // added a TPF after this editor opened it. Use the editor's name rules,
    // which ignore the binder's directory, casing and compression suffix.
    if !foreign.is_empty() {
        let key = |name: &str| to_lower_invariant(crate::edit::split_name(name).1);
        let mut edited: HashSet<_> = container
            .files()
            .iter()
            .filter(|file| file.is_modified() && file.tpf().is_some())
            .map(|file| key(&file.name))
            .collect();
        // A deletion or rename must also protect the old occurrence.
        edited.extend(container.originals.keys().filter(|place| !unchanged.contains(*place)).map(|p| key(&p.name)));
        for file in &foreign {
            let Some(name) = file.name.as_deref().filter(|name| is_tpf_name(name)) else { continue };
            if edited.contains(&key(name)) {
                return Err(AppError::conflict(format!(
                    "{name} was added to {} outside this editor. Reload the container before saving.",
                    container.entry.path
                )));
            }
        }
    }

    // Include locally deleted entries. Recovering a missing project binder
    // from the game's original is a separate case.
    if !is_lost {
        for (place, original) in container.originals.iter() {
            let Some(source) = known.get(place) else {
                return Err(AppError::conflict(format!(
                    "{} was removed from or renamed in {} outside this editor. Reload the container before saving.",
                    place.name, container.entry.path
                )));
            };
            if !unchanged.contains(place)
                && !matches_original(reader, original, source, has_ids, recover_content.contains(place))?
            {
                return Err(AppError::conflict(format!(
                    "{} changed in {} outside this editor. Reload the container before saving.",
                    place.name, container.entry.path
                )));
            }
        }
    }

    let mut files = Vec::with_capacity(container.files().len());
    for file in container.files() {
        let source = file.place(container).and_then(|place| known.remove(place));
        // Another program can have removed one that can't be written anew
        if source.is_some() || file.tpf().is_some() {
            files.push((file, source));
        }
    }
    let mut files: Vec<_> = files
        .into_par_iter()
        .map(|(file, source)| {
            let written = write(file)?;
            let mut entry = match source {
                Some(source) => source,
                None => BinderFile {
                    compression_type: file.compression,
                    ..BinderFile::new(file.flags, file.number, Some(file.name.to_string()), Vec::new())
                },
            };
            if let Some(data) = written {
                entry.bytes = data;
            }
            if entry.name.as_deref().unwrap_or_default() != &*file.name {
                entry.name = Some(file.name.to_string());
            }
            Ok(entry)
        })
        .collect::<Result<_>>()?;

    // Unrelated external additions retain their original order and bytes.
    files.extend(foreign);
    Ok(files)
}

/// The old name can be anywhere in that of the file: `c2010_h.tpf` in Elden Ring, `AM_c1270_d.tpf` in Dark Souls II.
fn rename(file: &mut BinderFile, name: &NewName) {
    let Some(old) = file.name.as_deref().filter(|name| !name.is_empty()) else { return };
    let (folder, stem, extensions) = crate::edit::split_name(old);
    let Some(at) = find_ignoring_case(stem, name.old) else { return };
    let new = format!("{folder}{}{}{}{extensions}", &stem[..at], name.new, &stem[at + name.old.len()..]);
    debug_assert!(is_tpf_name(old) == is_tpf_name(&new));
    file.name = Some(new);
}

/// The names of the games are ASCII. Of others the letters outside of it have to be the same.
fn find_ignoring_case(text: &str, wanted: &str) -> Option<usize> {
    text.to_ascii_lowercase().find(&wanted.to_ascii_lowercase()).filter(|_| !wanted.is_empty())
}
