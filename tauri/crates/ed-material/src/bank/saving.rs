//! Writes the binders with unsaved materials (`MaterialBinderWrapper.PrepareSave`). A binder is read again and rebuilt from
//! that, so that what the editor doesn't hold keeps its bytes.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use rayon::prelude::*;
use sb_containers::binder::FileFlags;
use sb_containers::{BinderFile, DcxType};
use sb_contract::{AppError, Project, Result, SaveScope};
use sb_edit::{is_automatic_save, Edit, PendingFile, SaveFiles};
use sb_project::project_model::{compress_for_save, ProjectModel};
use sb_project::vfs::Text;
use sb_resources::material_definitions::MaterialPreview;
use sb_settings::{Localization, Settings};

use super::binder::{Binder, Content, MaterialFile, Place, Places};
use super::{text_of, MaterialBank, EDITOR};
use crate::containers::Containers;
use crate::edit::MaterialViews;
use crate::material::{check, name_key, short_name, Material, MaterialSource, Severity};

/// What the binders of a save are written with.
struct Save {
    containers: Containers,
    text: Text,
    /// Of all binders, for one message after the last one.
    warnings: AtomicUsize,
    unfinished: AtomicUsize,
    /// The file that is written although nothing in it changed.
    forced: Option<u32>,
}

/// The binders with unsaved materials. They are saved together, whatever is selected. With `Allow Unmodified Save` that of
/// the selected material is saved too when that has no changes, but not automatically.
pub fn pending_files(project: &Project, scope: SaveScope) -> Result<Vec<PendingFile>> {
    let bank = project.parts.get::<MaterialBank>()?;
    let settings = project.shared.get::<Settings>();
    let selected = || {
        let views = project.parts.get::<MaterialViews>().ok()?;
        let view = match scope {
            SaveScope::Current { view } => view,
            SaveScope::All => views.active(),
        };
        let (_, _, file) = bank.find(views.get(view).ok()?.selection().file?)?;
        (!file.is_modified() && file.material().is_some()).then_some(file.id)
    };
    // An emergency save must keep unrelated live materials as found even if one was selected.
    let is_forced = settings.material_editor.MaterialEditor_Allow_Unmodified_Save
        && !is_automatic_save()
        && !project.parts.get::<ProjectModel>()?.files.writes_redirected();
    let forced = is_forced.then(selected).flatten();

    let mut docs: Vec<_> = project.documents().unsaved(EDITOR).map(|(doc, _)| doc).collect();
    docs.extend(forced.and_then(|file| bank.find(file)).map(|(binder, ..)| binder.doc));
    let binders: Vec<_> = bank.binders().iter().filter(|binder| docs.contains(&binder.doc)).collect();
    if binders.is_empty() {
        return Ok(Vec::new());
    }

    let game = project.parts.get::<ProjectModel>()?.descriptor.project_type;
    let save = Arc::new(Save {
        containers: Containers::new(game, &settings)?,
        text: text_of(project.shared.get::<Localization>()),
        warnings: AtomicUsize::new(0),
        unfinished: AtomicUsize::new(binders.len()),
        forced,
    });
    let pending = |binder: &Binder| {
        let (save, binder) = (save.clone(), Arc::new(binder.clone()));
        let (name, doc, path, saved) =
            (binder.path.relative().to_owned(), binder.doc, binder.path.clone(), binder.clone());
        PendingFile::new(name, vec![doc], vec![path], move |files| save.run(files, &binder)).on_saved(move |project| {
            let Ok(bank) = project.parts.get_mut::<MaterialBank>() else { return };
            if let Some(binder) = bank.binders.iter_mut().find(|binder| binder.doc == doc) {
                let gone = bank.gone.values_mut().filter(|(of, _)| *of == doc).map(|(_, file)| file);
                binder.saved(&saved, gone);
                // A concurrent edit is still pending, even when the older
                // snapshot was successfully written to disk.
                if !project.documents().is_unsaved(doc) {
                    MaterialPreview::saved(project, doc);
                }
            }
        })
    };
    Ok(binders.into_iter().map(pending).collect())
}

impl Save {
    fn run(&self, files: &SaveFiles, binder: &Binder) -> Result<()> {
        let result = self.write(files, binder);
        // The files of a save are written one after the other
        if self.unfinished.fetch_sub(1, Ordering::Relaxed) == 1 {
            let warnings = self.warnings.load(Ordering::Relaxed);
            if warnings > 0 {
                files.warn((self.text)("MAT_Check_Save_Warnings", &[&warnings.to_string()]));
            }
        }
        result
    }

    /// A binder with a changed material that couldn't be written correctly isn't saved at all, so that the project's copy
    /// stays readable.
    fn check(&self, binder: &Binder, is_written_anew: impl Fn(&MaterialFile) -> bool) -> Result<()> {
        let changed: Vec<_> = binder.files().iter().filter(|file| is_written_anew(file)).collect();
        let findings = changed.par_iter().filter_map(|file| Some((*file, check(file.material()?))));
        let (mut blocked, mut warnings) = (Vec::new(), 0);
        for (file, findings) in findings.collect::<Vec<_>>() {
            if findings.iter().any(|finding| finding.severity == Severity::Error) {
                blocked.push(short_name(&file.key));
            }
            warnings += findings.iter().filter(|finding| finding.severity == Severity::Warning).count();
        }
        self.warnings.fetch_add(warnings, Ordering::Relaxed);
        if blocked.is_empty() {
            return Ok(());
        }
        Err(AppError::refused((self.text)("MAT_Check_Save_Blocked", &[&binder.name, &blocked.join(", ")])))
    }

    /// The files are numbered from 0 in their order, as in every binder of the games, and have the flags of the binder.
    fn write(&self, files: &SaveFiles, binder: &Binder) -> Result<()> {
        // The rebuilt bytes depend on the binder we are about to read. A retry must read it again.
        let review = files.files().review_write(std::slice::from_ref(&binder.path))?;
        // A vanished project binder leaves the game's as a template, without the user's previously saved edits.
        let is_lost = binder.is_own && !files.files().project().exists(&binder.path);
        let is_written_anew = |file: &MaterialFile| is_lost || file.is_modified() || self.forced == Some(file.id);
        self.check(binder, is_written_anew)?;
        let path = binder.path.as_str();
        let unreadable = || (self.text)("EDITOR_Data_Failed_Read_Container", &[path]);
        let data = files.files().fs().try_read(&binder.path)?.ok_or_else(|| AppError::not_found(unreadable()))?;
        let is_old = binder.source == MaterialSource::Mtd && self.containers.are_old();
        let (mut container, compression) = self.containers.read(&data, is_old).map_err(|error| {
            let message = format!("{}: {}", unreadable(), error.message);
            AppError { message, ..error }
        })?;
        drop(data);

        let on_disk = std::mem::take(container.files_mut());
        *container.files_mut() = rebuild(binder, on_disk, is_lost, files.files().writes_redirected(), is_written_anew)?;
        let plain = container.write()?;
        drop(container);
        let packed = compress_for_save(plain, compression, &self.text)?;
        files.write_reviewed(review, &[(&binder.path, &packed)])
    }
}

/// The files of a binder in the order of the editor. Those that didn't change keep their bytes, which is also why they are
/// found by their place on the disk: C# looks for the name that a file has now, and writes the bytes of another one when a
/// renamed file has its name, or when two have the same.
fn rebuild(
    binder: &Binder,
    on_disk: Vec<BinderFile>,
    is_lost: bool,
    recovering: bool,
    is_written_anew: impl Fn(&MaterialFile) -> bool + Sync,
) -> Result<Vec<BinderFile>> {
    let (flags, compression) =
        on_disk.first().map_or((FileFlags::FLAG1, DcxType::Zlib), |first| (first.flags, first.compression_type));
    // A rename claims both names. A removal claims its old occurrence even though
    // the corresponding editor file is no longer in the binder.
    let original = binder.on_disk();
    let mut unchanged = HashSet::new();
    let mut recoverable = HashSet::new();
    let mut claimed = HashSet::new();
    let mut additions = HashSet::new();
    for file in binder.files() {
        if is_written_anew(file) {
            claimed.insert(&*file.key);
            // Models resolve material names without the folder or case (MaterialBank::lookup).
            if !is_lost && file.place(binder).is_none_or(|place| place.key != file.key) {
                additions.insert(name_key(short_name(&file.key)));
            } else if recovering && file.is_modified() {
                // A recovery copy may carry the pending edit even if the live material was edited too.
                // Require the same unique name. The claimed-name check below rejects new duplicates.
                if let Some(place) = file.place(binder).filter(|place| {
                    place.key == file.key
                        && place.occurrence == 0
                        && !original.contains_key(&Place { key: place.key.clone(), occurrence: 1 })
                }) {
                    recoverable.insert(place);
                }
            }
        } else if let Some(place) = file.place(binder) {
            unchanged.insert(place);
        }
    }
    claimed.extend(original.keys().filter(|place| !unchanged.contains(place)).map(|place| &*place.key));

    let conflict = |key: &str| {
        AppError::conflict(format!(
            "{} changed on disk at {key}. Review the binder before saving.",
            binder.path.as_str()
        ))
    };
    let mut places = Places::default();
    let mut current = Vec::with_capacity(on_disk.len());
    for file in on_disk {
        let place = places.next(&file.name.as_deref().unwrap_or_default().into());
        // The game is only a template when the project's whole binder disappeared.
        if !is_lost {
            let collision = match original.get(&place) {
                None => {
                    claimed.contains(&*place.key)
                        || (!additions.is_empty() && additions.contains(&name_key(short_name(&place.key))))
                }
                Some(Content::Material(saved)) if !unchanged.contains(&place) => {
                    !Material::read(binder.source, &file.bytes)
                        .is_ok_and(|now| saved.is_same(&now) || recoverable.contains(&place))
                }
                _ => false,
            };
            if collision {
                return Err(conflict(&place.key));
            }
        }
        current.push((place, Some(file)));
    }
    let mut on_disk = current;
    let by_place: HashMap<Place, usize> =
        on_disk.iter().enumerate().map(|(index, (place, _))| (place.clone(), index)).collect();
    // If just one duplicate disappeared the surviving entries may have shifted.
    if !is_lost {
        for place in original.keys() {
            if !by_place.contains_key(place) && places.contains(&place.key) {
                return Err(conflict(&place.key));
            }
        }
    }

    let mut files = Vec::with_capacity(binder.files().len());
    for file in binder.files() {
        let index = file.place(binder).and_then(|place| by_place.get(place));
        let source = index.and_then(|index| on_disk[*index].1.take());
        // Another program can have removed one that isn't a material from the binder
        if source.is_none() && !matches!(file.content(), Content::Material(_)) {
            continue;
        }
        files.push((file, source));
    }
    let mut files: Vec<_> = files
        .into_par_iter()
        .map(|(file, source)| {
            let is_new = source.is_none();
            let mut entry = source.unwrap_or_else(|| BinderFile {
                compression_type: compression,
                ..BinderFile::new(flags, 0, Some(file.key.to_string()), Vec::new())
            });
            if let Content::Material(material) = file.content() {
                if is_new || is_written_anew(file) {
                    entry.bytes = material.write()?;
                }
                if entry.name.as_deref().unwrap_or_default() != &*file.key {
                    entry.name = Some(file.key.to_string());
                }
            }
            Ok(entry)
        })
        .collect::<Result<_>>()?;

    // Preserve foreign occurrences, including later copies of an untouched name.
    let is_foreign = |place: &Place| !original.contains_key(place) && !claimed.contains(&*place.key);
    files.extend(on_disk.into_iter().filter_map(|(place, file)| file.filter(|_| is_foreign(&place))));
    for (id, file) in (0..).zip(&mut files) {
        file.id = id;
    }
    Ok(files)
}
