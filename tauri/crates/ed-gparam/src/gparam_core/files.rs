//! Which files are open, and how they are opened (`GparamBank.cs`).

use std::collections::HashMap;
use std::ops::Range;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::Arc;

use indexmap::IndexMap;
use sb_containers::{BinderFile, Bnd4, DcxType, ReadOptions};
use sb_contract::{AppError, DocId, Part, Project, Result, TaskContext};
use sb_edit::{wait_for_saves, DocKey, Edit, IdBlocks, Replaced, UnsavedRule};
use sb_project::project_model::{containers_game, read_options, FileEntry, FileKind, ProjectModel};
use sb_project::vfs::{FileSystem, ProjectFiles, VfsPath};
use sb_scripts::gparam::Gparam;
use sb_settings::{Localization, Settings};

use super::doc::GparamDoc;
use super::edits::gone;
use super::EDITOR;

/// The open GPARAM files of a project. A part, there as long as the editor is loaded.
#[derive(Debug, Default)]
pub struct GparamFiles {
    docs: IndexMap<DocId, GparamDoc>,
    /// The file of each group, field and row.
    blocks: IdBlocks<DocId>,
    /// How often each file was about to be saved, by its path. It stays when a file is closed: a task that began to read it
    /// before the save has the old content.
    saves: HashMap<String, Arc<AtomicU64>>,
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

    /// Also in place of what was read before.
    fn insert(&mut self, mut doc: GparamDoc) {
        self.blocks.retain(|owner| *owner != doc.id);
        self.add_blocks(doc.id, doc.blocks());
        doc.saves.clone_from(self.saves.entry(doc.file.path.as_str().to_owned()).or_default());
        self.docs.insert(doc.id, doc);
    }

    fn saves_of(&self, path: &VfsPath) -> u64 {
        self.saves.get(path.as_str()).map_or(0, |saves| saves.load(Relaxed))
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
    pub member: Option<Member>,
    /// Exact bytes of the loose GPARAM or selected binder member when opened or last saved.
    pub stored: Arc<[u8]>,
    /// As the game has it.
    pub vanilla: Option<Arc<Gparam>>,
}

/// The member that was actually decoded. A same-stem sidecar may become
/// the first match when a binder is updated while the document is open.
#[derive(Debug, Clone)]
pub(super) struct Member {
    name: String,
    id: i32,
    occurrences: usize,
}

impl Member {
    fn of(binder: &Bnd4, index: usize) -> Self {
        let entry = &binder.files[index];
        let name = entry.name.as_deref().unwrap_or_default().replace('\\', "/");
        let occurrences = binder.files.iter().filter(|other| Self::named(other, &name)).count();
        Self { name, id: entry.id, occurrences }
    }

    fn named(entry: &BinderFile, name: &str) -> bool {
        entry.name.as_deref().is_some_and(|key| name.eq_ignore_ascii_case(&key.replace('\\', "/")))
    }

    /// When the original bytes no longer identify the member, recovery needs
    /// both the original full name and ID to identify one slot.
    pub fn same_slot(&self, binder: &Bnd4, index: usize) -> bool {
        binder.files[index].id == self.id
            && binder.files.iter().filter(|file| file.id == self.id && Self::named(file, &self.name)).count() == 1
    }

    pub fn matches(&self, binder: &Bnd4, index: usize) -> bool {
        let now = Self::of(binder, index);
        if !self.name.eq_ignore_ascii_case(&now.name) || self.occurrences != now.occurrences {
            return false;
        }
        // Repacking can renumber a unique member. For repeated names the
        // ID still has to identify the same occurrence unambiguously.
        if self.occurrences == 1 {
            return true;
        }
        self.id == now.id
            && !binder.files.iter().any(|other| {
                other.id == now.id && Self::named(other, &now.name) && other.bytes != binder.files[index].bytes
            })
    }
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
    pub(super) fn files(&self) -> &ProjectFiles {
        &self.model.files
    }

    pub fn new(project: &Project) -> Result<Self> {
        let model = project.parts.get::<ProjectModel>()?.clone();
        let settings = project.shared.get::<Settings>();
        let options = read_options(containers_game(model.descriptor.project_type)?, &settings);
        Ok(Self { model, options, words: project.shared.get() })
    }

    /// As the project has it, or else the game (`GparamBank.TryReadGraphicsParam`).
    pub fn read(&self, file: &FileEntry) -> Result<Gparam> {
        Ok(self.read_from(self.model.files.fs(), file)?.0)
    }

    /// As the game has it. `None` for a file that only the project has.
    pub fn read_vanilla(&self, file: &FileEntry) -> Result<Option<Gparam>> {
        let vanilla = self.model.files.vanilla();
        let read = vanilla.exists(&file.path).then(|| self.read_from(vanilla, file)).transpose()?;
        Ok(read.map(|(gparam, _)| gparam))
    }

    fn read_from(&self, fs: &dyn FileSystem, file: &FileEntry) -> Result<(Gparam, Loaded)> {
        let failed = |key: &str, path: &str, error: AppError| self.failed(key, path, error);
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
            return read
                .map(|(gparam, compression)| {
                    (gparam, Loaded { compression, member: None, stored: data, vanilla: None })
                })
                .map_err(|error| failed(unreadable, path, error.into()));
        }
        let (mut binder, _) = self.read_binder(file, &data)?;
        // C# shows an empty file then, without a word
        let Some(entry) = find_entry(&binder, &file.name) else {
            return Err(AppError::invalid(self.words.format("EDITOR_Data_Failed_Locate_Internal_File", &[&file.name]))
                .with_details(path));
        };
        let (data, compression) = self.read_member(&binder.files[entry])?;
        let member = Some(Member::of(&binder, entry));
        let stored = std::mem::take(&mut binder.files[entry].bytes).into();
        Ok((data, Loaded { compression, member, stored, vanilla: None }))
    }

    pub(super) fn read_member(&self, entry: &BinderFile) -> Result<(Gparam, DcxType)> {
        let name = entry.name.as_deref().unwrap_or_default();
        sb_containers::read_file_with(&entry.bytes, &self.options)
            .map_err(|error| self.failed("EDITOR_Data_Failed_Read_Internal_File", name, error.into()))
    }

    pub(super) fn read_binder(&self, file: &FileEntry, data: &[u8]) -> Result<(Bnd4, DcxType)> {
        let read = sb_containers::read_file_with(data, &self.options);
        read.map_err(|error| self.failed("EDITOR_Data_Failed_Read_Container", file.path.as_str(), error.into()))
    }

    /// What went wrong is for the details.
    fn failed(&self, key: &str, path: &str, error: AppError) -> AppError {
        let AppError { code, message, details } = error;
        let failed = AppError { code, message: self.words.format(key, &[&path]), details };
        failed.with_details(message)
    }

    /// The file, and what the game has in its place.
    fn load(&self, file: &FileEntry) -> Result<(Gparam, Loaded)> {
        let files = &self.model.files;
        let (gparam, loaded) = self.read_from(files.fs(), file)?;
        // Loose files in the game's folder can come before its archives, but not for the comparison
        let vanilla = match files.fs().source(&file.path) == files.vanilla().source(&file.path) {
            true => Some(gparam.clone()),
            false => self.read_vanilla(file).inspect_err(|error| tracing::error!("{error}")).ok().flatten(),
        };
        Ok((gparam, Loaded { vanilla: vanilla.map(Arc::new), ..loaded }))
    }
}

pub(super) fn is_binder(file: &FileEntry) -> bool {
    &*file.extension == "gparambnd"
}

/// Whether a file in a binder has this name, whatever its extension. The names in the list of files are in lower case, those
/// in binders don't have to be. C# would show an empty file then.
pub(super) fn is_named(entry: &BinderFile, name: &str) -> bool {
    let entry = entry.name.as_deref().unwrap_or_default();
    let entry = entry.rsplit(['/', '\\']).next().unwrap_or_default();
    entry.rsplit_once('.').map_or(entry, |(stem, _)| stem).eq_ignore_ascii_case(name)
}

pub(super) fn is_gparam(entry: &BinderFile) -> bool {
    let extension = entry.name.as_deref().unwrap_or_default().rsplit_once('.').map(|(_, extension)| extension);
    extension.is_some_and(|extension| extension.eq_ignore_ascii_case("gparam"))
}

/// The first GPARAM file with this name, or else whatever has it.
pub(super) fn find_entry(binder: &Bnd4, name: &str) -> Option<usize> {
    let mut named = (0..).zip(&binder.files).filter(|(_, entry)| is_named(entry, name));
    named.clone().find(|(_, entry)| is_gparam(entry)).or_else(|| named.next()).map(|(index, _)| index)
}

pub(crate) fn find_open(project: &Project, path: &VfsPath) -> Option<DocId> {
    project.documents().find(&DocKey::new(EDITOR, path.as_str()))
}

/// Opens one of the files in the [`list`], unless it is open already. It stays open until the editor is unloaded.
pub fn open(cx: &TaskContext, path: &VfsPath) -> Result<DocId> {
    // Again when another task opened, saved and closed it while it was read
    loop {
        if let Some(doc) = try_open(cx, path)? {
            return Ok(doc);
        }
        cx.check()?;
    }
}

fn try_open(cx: &TaskContext, path: &VfsPath) -> Result<Option<DocId>> {
    let read = cx.read(|project| {
        // The read waits for a save that has begun before this
        let saves = project.parts.get::<GparamFiles>()?.saves_of(path);
        if let Some(doc) = find_open(project, path) {
            return Ok(Err(doc));
        }
        let reader = Reader::new(project)?;
        match list(project)?.iter().find(|file| file.path == *path) {
            Some(file) => Ok(Ok((reader, file.clone(), saves))),
            // The list is from when the project was opened
            None if reader.model.files.fs().exists(path) => {
                Err(AppError::invalid(reader.words.format("GPARAM_File_Not_In_List", &[&path.as_str()])))
            }
            None => Err(reader.model.files.fs().missing(path)),
        }
    })?;
    let (reader, file, saves) = match read {
        Ok(read) => read,
        Err(doc) => return Ok(Some(doc)),
    };
    let (gparam, origin) = reader.load(&file)?;
    cx.edit(|project| {
        let is_saved = project.parts.get::<GparamFiles>()?.saves_of(path) != saves;
        // Meanwhile
        if let Some(doc) = find_open(project, path) {
            return Ok(Some(doc));
        }
        if is_saved {
            return Ok(None);
        }
        let id = project.open_doc(DocKey::new(EDITOR, path.as_str()), UnsavedRule::AnyEdit)?;
        let doc = GparamDoc::new(project, id, file, gparam, origin)?;
        project.parts.get_mut::<GparamFiles>()?.insert(doc);
        Ok(Some(id))
    })
}

/// Reads an open file again, such as after the project's copy was deleted (`GparamBank.ReloadGraphicsParam`). What is unsaved
/// in it is lost, and undo steps that touched it are dropped. Its groups, fields and rows have new ids.
pub fn reload(cx: &TaskContext, doc: DocId) -> Result<()> {
    // Again when the file was saved while it was read. Otherwise the old content would take the place of the new
    while !try_reload(cx, doc)? {
        cx.check()?;
    }
    Ok(())
}

fn try_reload(cx: &TaskContext, doc: DocId) -> Result<bool> {
    wait_for_saves(cx)?;
    // As long as no save runs
    let saves = |project: &Project| -> Result<Option<u64>> {
        let open = project.parts.get::<GparamFiles>()?.doc(doc).ok_or_else(|| gone(project))?;
        Ok((!project.is_saving()).then(|| open.saves.load(Relaxed)))
    };
    let (reader, file, before) = cx.read(|project| {
        let before = saves(project)?;
        let file = project.parts.get::<GparamFiles>()?.doc(doc).ok_or_else(|| gone(project))?.file.clone();
        Ok((Reader::new(project)?, file, before))
    })?;
    if before.is_none() {
        return Ok(false);
    }
    let (gparam, origin) = reader.load(&file)?;
    cx.edit(|project| {
        if saves(project)? != before {
            return Ok(false);
        }
        let new = GparamDoc::new(project, doc, file, gparam, origin)?;
        project.replace(&[doc], |project| {
            project.parts.get_mut::<GparamFiles>()?.insert(new);
            Ok(Replaced::AsSaved)
        })?;
        Ok(true)
    })
}

/// Closes a file with what is unsaved in it, such as after the only copy of it was deleted. Undo steps that touched it are
/// dropped.
pub fn close(project: &mut Project, doc: DocId) -> Result<()> {
    project.close_doc(doc)?;
    project.parts.get_mut::<GparamFiles>()?.remove(doc);
    Ok(())
}

/// A temporary in-memory document for the whole-mod tool. It has the same edit machinery as a
/// normal file, but has no host, view, save targets or events belonging to the user's project.
pub(crate) fn detached(cx: &TaskContext, gparam: Gparam) -> Result<(Project, DocId)> {
    let mut project = Project::new(sb_contract::ProjectId(0), cx.shared().clone());
    let file = sb_project::project_model::FileData {
        path: VfsPath::new("merge.gparam")?,
        name: "merge".into(),
        extension: "gparam".into(),
        archive: "".into(),
        is_added: false,
    };
    let id = project.open_doc(DocKey::new(EDITOR, file.path.as_str()), UnsavedRule::AnyEdit)?;
    let origin = Loaded { compression: DcxType::None, member: None, stored: Arc::default(), vanilla: None };
    let doc = GparamDoc::new(&project, id, file.into(), gparam, origin)?;
    let mut files = GparamFiles::default();
    files.insert(doc);
    project.parts.insert(files);
    Ok((project, id))
}
