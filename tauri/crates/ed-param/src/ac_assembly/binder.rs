//! Reading and writing the binder of the designs (`AcDesignBank.cs`).

use std::sync::Arc;

use sb_containers::binder::FileFlags;
use sb_containers::{BinderFile, Bnd4, DcxType, Game, ReadOptions};
use sb_contract::{AppError, Project, ProjectType, Registry, Result, SaveReport, TaskContext};
use sb_edit::{DocKey, Edit, PendingFile, UnsavedRule};
use sb_io::SoulsFile;
use sb_params::parse_integer;
use sb_project::project_model::ProjectModel;
use sb_project::vfs::{FileSystem, VfsPath};
use sb_settings::{Localization, Settings};

use super::designs::{read_all, Change, Designs};
use crate::bank::ParamBanks;
use crate::edit_core::HISTORY;

const FILE: &str = "asmparam.designbnd.dcx";
/// Where the game's entries are.
const ENTRY_FOLDER: &str = r"W:\FNR\data\Target\INTERROOT_win64\param\AsmParam\";

pub fn register(r: &mut Registry) {
    r.task("param/ac-assembly/load", load);
    r.task("param/ac-assembly/save", save);
}

fn path() -> Result<VfsPath> {
    VfsPath::new(&format!("param/asmparam/{FILE}"))
}

/// Only Armored Core VI has designs.
pub(super) fn is_available(project: &Project) -> Result<bool> {
    Ok(project.parts.get::<ProjectModel>()?.descriptor.project_type == ProjectType::AC6)
}

/// How the binder is read and written, outside of a lock.
struct Access {
    path: VfsPath,
    options: ReadOptions,
    words: Arc<Localization>,
}

impl Access {
    fn new(project: &Project) -> Result<Self> {
        let settings = project.shared.get::<Settings>();
        let fallback = settings.program.System_Apply_DCX_Heuristic.then(|| DcxType::fallback_for(Game::Ac6));
        let options = ReadOptions {
            ignore_asserts: settings.program.System_Ignore_Read_Asserts,
            dcx_fallback: fallback.flatten(),
        };
        Ok(Self { path: path()?, options, words: project.shared.get() })
    }

    /// The project's, or else the game's.
    fn read(&self, files: &dyn FileSystem) -> Result<(Bnd4, DcxType)> {
        let missing =
            || AppError::not_found(self.words.format("PARAM_AcAssembly_Error_No_Binder", &[&self.path.as_str()]));
        let data = files.try_read(&self.path)?.ok_or_else(missing)?;
        sb_containers::read_file_with(&data, &self.options).map_err(|error| {
            let error = AppError::from(error);
            let message = self.words.format("PARAM_AcAssembly_Error_Read_Binder", &[&error.message]);
            AppError { message, ..error }
        })
    }

    fn write(&self, binder: &Bnd4, compression: DcxType) -> Result<Vec<u8>> {
        let plain = binder.to_bytes()?;
        if compression == DcxType::None {
            return Ok(plain);
        }
        let data = sb_containers::compress(&plain, compression)?;
        // Another program's library did it
        let is_kraken = matches!(compression, DcxType::DcxKrak | DcxType::DcxKrakMax);
        if is_kraken && sb_containers::decompress(&data)?.0 != plain {
            return Err(AppError::internal(self.words.get("PARAM_Save_Compression_Failed")));
        }
        Ok(data)
    }
}

/// The name of an entry without its folder: `09990004.design`.
fn name_of(entry: &BinderFile) -> Option<&str> {
    entry.name.as_deref()?.rsplit(['/', '\\']).next()
}

/// `09990004.design` is 9990004. `None` for an entry that isn't a design.
fn id_of(name: &str) -> Option<i32> {
    let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
    parse_integer(stem).ok()
}

/// Reads the designs, unless they are there. They are closed with the params.
fn load(cx: TaskContext, (): ()) -> Result<()> {
    let start = cx.read(|project| {
        if !is_available(project)? {
            return Err(AppError::unsupported(project.shared.get::<Localization>().get("PARAM_AcAssembly_Other_Game")));
        }
        let is_loaded = project.parts.get::<Designs>().is_ok();
        let files = project.parts.get::<ProjectModel>()?.files.clone();
        Ok((!is_loaded).then_some((files, Access::new(project)?)))
    })?;
    let Some((files, access)) = start else { return Ok(()) };
    let (binder, _) = access.read(files.fs()).inspect_err(|error| tracing::error!("{error}"))?;
    cx.check()?;
    let entries = read_all(binder.files.into_iter().filter_map(|mut entry| {
        let bytes = std::mem::take(&mut entry.bytes);
        let name = name_of(&entry)?.to_owned();
        Some((id_of(&name)?, name, bytes))
    }));
    cx.edit(|project| {
        // Another view was faster, or the params were closed
        if project.parts.get::<Designs>().is_ok() || project.parts.get::<ParamBanks>().is_err() {
            return Ok(());
        }
        let doc = project.open_doc(DocKey::new(HISTORY.editor, FILE), UnsavedRule::Differs)?;
        project.parts.insert(Designs { doc, entries });
        Ok(())
    })
}

/// Does in a binder that was read again what was done to its designs.
fn replace(entries: &mut Vec<BinderFile>, changes: &[Change], words: &Localization) -> Result<()> {
    for change in changes {
        let place = entries.iter().position(|entry| name_of(entry) == Some(&change.name));
        match (place, &change.new) {
            (Some(place), Some(design)) => entries[place].bytes = design.bytes()?.into_owned(),
            (Some(place), None) => {
                entries.remove(place);
                number(entries);
            }
            (None, Some(design)) if change.is_added => insert(entries, &change.name, design.bytes()?.into_owned()),
            (None, Some(_)) => {
                return Err(AppError::not_found(words.format("PARAM_Save_Param_Gone", &[&change.name])));
            }
            (None, None) => {}
        }
    }
    Ok(())
}

/// The entries are in the order of their names, by UTF-16 units, and numbered so.
fn insert(entries: &mut Vec<BinderFile>, name: &str, bytes: Vec<u8>) {
    let name = format!("{ENTRY_FOLDER}{name}");
    let is_after =
        |entry: &BinderFile| entry.name.as_deref().is_some_and(|other| other.encode_utf16().gt(name.encode_utf16()));
    let place = entries.iter().position(is_after).unwrap_or(entries.len());
    let flags = entries.first().map_or(FileFlags::FLAG1, |first| first.flags);
    entries.insert(place, BinderFile::new(flags, -1, Some(name), bytes));
    number(entries);
}

fn number(entries: &mut [BinderFile]) {
    for (id, entry) in (0..).zip(entries) {
        entry.id = id;
    }
}

/// The binder, when it is unsaved. For a save of the params, which this belongs to.
pub fn pending_file(project: &Project) -> Result<Option<PendingFile>> {
    let Ok(designs) = project.parts.get::<Designs>() else { return Ok(None) };
    let doc = designs.doc;
    if !project.documents().is_unsaved(doc) {
        return Ok(None);
    }
    let changes = designs.changes();
    let written: Vec<_> = changes.iter().map(|change| (change.id, change.new.clone())).collect();
    let access = Access::new(project)?;
    let job = PendingFile::new(FILE, vec![doc], vec![access.path.clone()], move |files| {
        let (mut binder, compression) = access.read(files.files().fs())?;
        replace(&mut binder.files, &changes, &access.words)?;
        files.write(&access.path, &access.write(&binder, compression)?)?;
        tracing::info!("{}", access.words.format("PARAM_AcAssembly_Saved", &[&access.path.as_str()]));
        Ok(())
    });
    Ok(Some(job.on_saved(move |project| {
        let designs = project.parts.get_mut::<Designs>();
        if let Some(designs) = designs.ok().filter(|designs| designs.doc == doc) {
            designs.end_save(written);
        }
    })))
}

/// Writes only the binder.
fn save(cx: TaskContext, (): ()) -> Result<SaveReport> {
    sb_edit::save(&cx, |project| Ok(pending_file(project)?.into_iter().collect()))
}

/// Closes the designs, with what is unsaved in them.
pub fn close(project: &mut Project) -> Result<()> {
    if let Ok(designs) = project.parts.get::<Designs>() {
        project.close_doc(designs.doc)?;
        project.parts.remove::<Designs>();
    }
    Ok(())
}

pub fn mark_unsaved(project: &mut Project) {
    if let Ok(designs) = project.parts.get::<Designs>() {
        project.mark_unsaved(designs.doc);
    }
}
