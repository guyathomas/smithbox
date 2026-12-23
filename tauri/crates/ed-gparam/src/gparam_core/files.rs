//! Which files are open, and how they are opened (`GparamBank.cs`).

use std::ops::Range;
use std::sync::Arc;

use indexmap::IndexMap;
use sb_containers::{Bnd4, DcxType, Game, ReadOptions};
use sb_contract::{AppError, DocId, Part, Project, ProjectType, Result, TaskContext};
use sb_edit::{wait_for_saves, DocKey, Edit, IdBlocks, Replaced, UnsavedRule};
use sb_project::project_model::{FileEntry, FileKind, ProjectModel};
use sb_project::vfs::{FileSystem, VfsPath};
use sb_scripts::gparam::Gparam;
use sb_settings::{Localization, Settings};

use super::doc::GparamDoc;
use super::EDITOR;

/// The open GPARAM files of a project. A part, there as long as the editor is loaded.
#[derive(Debug, Default)]
pub struct GparamFiles {
    docs: IndexMap<DocId, GparamDoc>,
    /// The file of each group, field and row.
    blocks: IdBlocks<DocId>,
}

impl Part for GparamFiles {}

impl GparamFiles {
    /// In the order they were opened.
    pub fn docs(&self) -> impl ExactSizeIterator<Item = &GparamDoc> {
        self.docs.values()
    }

    pub fn doc(&self, doc: DocId) -> Option<&GparamDoc> {
        self.docs.get(&doc)
    }

    /// The file that a group, field or row is or was in.
    pub fn doc_of(&self, id: u32) -> Option<&GparamDoc> {
        self.doc(*self.blocks.get(id)?)
    }

    pub(super) fn doc_mut(&mut self, doc: DocId) -> Option<&mut GparamDoc> {
        self.docs.get_mut(&doc)
    }

    pub(super) fn add_blocks(&mut self, doc: DocId, blocks: &[Range<u32>]) {
        blocks.iter().for_each(|block| self.blocks.insert(block.clone(), doc));
    }

    fn insert(&mut self, doc: GparamDoc) {
        self.remove(doc.id);
        self.add_blocks(doc.id, doc.block_ids());
        self.docs.insert(doc.id, doc);
    }

    fn remove(&mut self, doc: DocId) {
        if self.docs.shift_remove(&doc).is_some() {
            self.blocks.retain(|owner| *owner != doc);
        }
    }
}

/// What is known of a file beside its content.
#[derive(Debug, Clone)]
pub(super) struct Loaded {
    pub compression: DcxType,
    /// As the game has it.
    pub vanilla: Option<Arc<Gparam>>,
}

/// The GPARAM files of the game and the project, open or not. Bloodborne has `x.gparam` and `x.gparambnd` with the same name.
pub fn list(project: &Project) -> Result<&[FileEntry]> {
    Ok(project.parts.get::<ProjectModel>()?.locator.list(FileKind::Gparams))
}

/// How files are read. Cheap to clone, for a task that reads many files that aren't open, such as a search.
#[derive(Clone)]
pub struct Reader {
    model: ProjectModel,
    options: ReadOptions,
    words: Arc<Localization>,
}

impl Reader {
    pub fn new(project: &Project) -> Result<Self> {
        let model = project.parts.get::<ProjectModel>()?.clone();
        let settings = project.shared.get::<Settings>();
        let is_guessed = settings.program.System_Apply_DCX_Heuristic;
        let game = containers_game(model.descriptor.project_type).filter(|_| is_guessed);
        let options = ReadOptions {
            ignore_asserts: settings.program.System_Ignore_Read_Asserts,
            dcx_fallback: game.and_then(DcxType::fallback_for),
        };
        Ok(Self { model, options, words: project.shared.get() })
    }

    /// As the project has it, or else the game (`GparamBank.TryReadGraphicsParam`).
    pub fn read(&self, file: &FileEntry) -> Result<Gparam> {
        Ok(self.read_from(self.model.files.fs(), file)?.0)
    }

    fn read_from(&self, fs: &dyn FileSystem, file: &FileEntry) -> Result<(Gparam, DcxType)> {
        let failed = |key: &str, path: &str, error: AppError| {
            let details = match &error.details {
                Some(details) => format!("{}\n{details}", error.message),
                None => error.message.clone(),
            };
            AppError { message: self.words.format(key, &[&path]), ..error }.with_details(details)
        };
        let path = file.path.as_str();
        let is_binder = is_binder(file);
        let (gone, unreadable) = match is_binder {
            true => ("EDITOR_Data_Failed_Locate_Container", "EDITOR_Data_Failed_Read_Container"),
            false => ("EDITOR_Data_Failed_Locate_External_File", "EDITOR_Data_Failed_Read_External_File"),
        };
        let data = fs.try_read(&file.path).map_err(|error| failed(unreadable, path, error))?;
        let data = data.ok_or_else(|| failed(gone, path, fs.missing(&file.path)))?;
        if !is_binder {
            let read = sb_containers::read_file_with(&data, &self.options);
            return read.map_err(|error| failed(unreadable, path, error.into()));
        }
        let (binder, _) = sb_containers::read_file_with::<Bnd4>(&data, &self.options)
            .map_err(|error| failed(unreadable, path, error.into()))?;
        // C# shows an empty file then, without a word
        let Some(entry) = find_entry(&binder, &file.name) else {
            return Err(AppError::invalid(self.words.format("EDITOR_Data_Failed_Locate_Internal_File", &[&file.name]))
                .with_details(path));
        };
        let name = binder.files[entry].name.as_deref().unwrap_or_default();
        sb_containers::read_file_with(&binder.files[entry].bytes, &self.options)
            .map_err(|error| failed("EDITOR_Data_Failed_Read_Internal_File", name, error.into()))
    }

    /// The file, and what the game has in its place.
    fn load(&self, file: &FileEntry) -> Result<(Gparam, Loaded)> {
        let files = &self.model.files;
        let (gparam, compression) = self.read_from(files.fs(), file)?;
        let vanilla = if files.project().exists(&file.path) {
            let vanilla = files.vanilla();
            let read = vanilla.exists(&file.path).then(|| self.read_from(vanilla, file));
            read.and_then(|read| read.inspect_err(|error| tracing::error!("{error}")).ok()).map(|(gparam, _)| gparam)
        } else {
            Some(gparam.clone())
        };
        Ok((gparam, Loaded { compression, vanilla: vanilla.map(Arc::new) }))
    }

    pub(super) fn options(&self) -> &ReadOptions {
        &self.options
    }
}

pub(super) fn is_binder(file: &FileEntry) -> bool {
    &*file.extension == "gparambnd"
}

/// The first file in the binder with this name, whatever its extension.
pub(super) fn find_entry(binder: &Bnd4, name: &str) -> Option<usize> {
    binder.files.iter().position(|entry| {
        let entry = entry.name.as_deref().unwrap_or_default();
        let entry = entry.rsplit(['/', '\\']).next().unwrap_or_default();
        entry.rsplit_once('.').map_or(entry, |(stem, _)| stem) == name
    })
}

/// Of the games that have GPARAM files.
fn containers_game(game: ProjectType) -> Option<Game> {
    Some(match game {
        ProjectType::DS2 => Game::Ds2,
        ProjectType::DS2S => Game::Ds2s,
        ProjectType::DS3 => Game::Ds3,
        ProjectType::BB => Game::Bb,
        ProjectType::SDT => Game::Sdt,
        ProjectType::ER => Game::Er,
        ProjectType::AC6 => Game::Ac6,
        ProjectType::NR => Game::Nr,
        ProjectType::DB_NT => Game::DbNt,
        ProjectType::DB => Game::Db,
        _ => return None,
    })
}

fn find_open(project: &Project, path: &VfsPath) -> Option<DocId> {
    project.documents().find(&DocKey::new(EDITOR, path.as_str()))
}

/// Opens one of the files in the [`list`], unless it is open already. It stays open until the editor is unloaded.
pub fn open(cx: &TaskContext, path: &VfsPath) -> Result<DocId> {
    let read = cx.read(|project| {
        project.parts.get::<GparamFiles>()?;
        if let Some(doc) = find_open(project, path) {
            return Ok(Err(doc));
        }
        let file = list(project)?.iter().find(|file| file.path == *path);
        let file =
            file.ok_or_else(|| project.parts.get::<ProjectModel>().map_or_else(|e| e, |m| m.files.fs().missing(path)))?;
        Ok(Ok((Reader::new(project)?, file.clone())))
    })?;
    let (reader, file) = match read {
        Ok(read) => read,
        Err(doc) => return Ok(doc),
    };
    let (gparam, origin) = reader.load(&file)?;
    cx.edit(|project| {
        project.parts.get::<GparamFiles>()?;
        // Meanwhile
        if let Some(doc) = find_open(project, path) {
            return Ok(doc);
        }
        let id = project.open_doc(DocKey::new(EDITOR, path.as_str()), UnsavedRule::AnyEdit)?;
        let doc = GparamDoc::new(project, id, file, gparam, origin)?;
        project.parts.get_mut::<GparamFiles>()?.insert(doc);
        Ok(id)
    })
}

/// Reads an open file again, such as after the project's copy was deleted (`GparamBank.ReloadGraphicsParam`). What is unsaved
/// in it is lost, and undo steps that touched it are dropped. Its groups, fields and rows have new ids.
pub fn reload(cx: &TaskContext, doc: DocId) -> Result<()> {
    wait_for_saves(cx)?;
    let closed = || AppError::not_found("The file isn't open any more");
    let (reader, file) = cx.read(|project| {
        let file = project.parts.get::<GparamFiles>()?.doc(doc).ok_or_else(closed)?.file.clone();
        Ok((Reader::new(project)?, file))
    })?;
    let (gparam, origin) = reader.load(&file)?;
    cx.edit(|project| {
        if project.is_saving() {
            return Err(AppError::conflict("The project is being saved"));
        }
        project.parts.get::<GparamFiles>()?.doc(doc).ok_or_else(closed)?;
        let new = GparamDoc::new(project, doc, file, gparam, origin)?;
        project.replace(&[doc], |project| {
            project.parts.get_mut::<GparamFiles>()?.insert(new);
            Ok(Replaced::AsSaved)
        })
    })
}

/// Closes a file with what is unsaved in it, such as after the only copy of it was deleted. Undo steps that touched it are
/// dropped.
pub fn close(project: &mut Project, doc: DocId) -> Result<()> {
    project.close_doc(doc)?;
    project.parts.get_mut::<GparamFiles>()?.remove(doc);
    Ok(())
}
