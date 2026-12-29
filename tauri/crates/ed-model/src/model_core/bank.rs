//! The files with models, and the models that are open (`ModelBank.cs`).

use std::collections::HashMap;
use std::ops::Range;

use indexmap::IndexMap;
use parking_lot::Mutex;
use sb_contract::{AppError, DocId, Part, Project, ProjectType, Result};
use sb_edit::{DocKey, Edit, IdBlocks, UnsavedRule};
use sb_project::project_model::{FileEntry, Locator};
use sb_project::vfs::VfsPath;

use super::binder::FileForm;
use super::doc::{object_count, ModelDoc};
use super::flver0::ModelFile;
use super::reading::{is_same, ModelFiles};
use super::{ModelList, EDITOR};
use crate::check_diff::forget_vanilla;

/// The models of a project. A model is open as long as a view shows or keeps it, an undo step needs it, or it has edits that
/// aren't saved. One that a tool opened can be open without any of these.
#[derive(Debug, Default)]
pub struct ModelBank {
    containers: IndexMap<u32, ModelContainer>,
    by_path: HashMap<String, u32>,
    lists: [Vec<u32>; ModelList::ALL.len()],
    docs: IndexMap<DocId, ModelDoc>,
    objects: IdBlocks<DocId>,
    /// How often a save of each file has begun.
    saves: Mutex<HashMap<u32, u32>>,
}

impl Part for ModelBank {}

/// A file with models (`ModelContainerWrapper`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelContainer {
    pub id: u32,
    /// The first list that found the file, including alternate game layouts.
    pub(crate) list: ModelList,
    /// Of the header, when it is a split binder.
    pub path: VfsPath,
    /// Without folder and extensions.
    pub name: String,
    /// The map that a map piece or collision is of.
    pub map: Option<String>,
    pub form: FileForm,
}

impl ModelContainer {
    /// Ignores case.
    pub fn has_end(&self, end: &str) -> bool {
        self.path.as_str().to_lowercase().ends_with(end)
    }
}

impl ModelBank {
    /// All files of the project and the game that can have models.
    pub(super) fn new(project: &Project, locator: &Locator, game: ProjectType) -> Self {
        let mut bank = Self::default();
        for list in ModelList::ALL {
            for entry in locator.list(list.files()) {
                bank.add_file(project, list, entry, game);
            }
        }
        bank
    }

    /// Adds a file that was made since the project was opened (`AddAsset`, `AddCharacter`, `AddMapPiece`), and gives its id.
    /// One that is there already is only added to the list.
    pub fn add_file(&mut self, project: &Project, list: ModelList, entry: &FileEntry, game: ProjectType) -> u32 {
        let files = &mut self.lists[list as usize];
        if let Some(id) = self.by_path.get(entry.path.key()) {
            // The game's lists have a file twice when two archives do
            if !files.contains(id) {
                files.push(*id);
            }
            return *id;
        }
        let id = project.new_id();
        let map = list.has_maps().then(|| map_of(entry.path.as_str(), game)).flatten();
        let (path, form) = (entry.path.clone(), FileForm::of(&entry.path));
        self.by_path.insert(path.key().to_owned(), id);
        self.containers.insert(id, ModelContainer { id, list, path, name: entry.name.clone(), map, form });
        files.push(id);
        id
    }

    pub fn container(&self, id: u32) -> Result<&ModelContainer> {
        self.containers.get(&id).ok_or_else(|| AppError::not_found("There is no such file"))
    }

    pub fn containers(&self) -> impl Iterator<Item = &ModelContainer> {
        self.containers.values()
    }

    pub fn container_at(&self, path: &VfsPath) -> Option<&ModelContainer> {
        self.containers.get(self.by_path.get(path.key())?)
    }

    /// The files of a list, in the order they were found.
    pub fn list(&self, list: ModelList) -> impl Iterator<Item = &ModelContainer> {
        self.lists[list as usize].iter().filter_map(|id| self.containers.get(id))
    }

    pub fn doc(&self, doc: DocId) -> Option<&ModelDoc> {
        self.docs.get(&doc)
    }

    /// `NotFound` when the model isn't open.
    pub fn open(&self, doc: DocId) -> Result<&ModelDoc> {
        self.docs.get(&doc).ok_or_else(closed)
    }

    pub fn open_mut(&mut self, doc: DocId) -> Result<&mut ModelDoc> {
        self.docs.get_mut(&doc).ok_or_else(closed)
    }

    /// The open models, in the order they were opened.
    pub fn docs(&self) -> impl Iterator<Item = &ModelDoc> {
        self.docs.values()
    }

    /// An open model by its file and name.
    pub fn find(&self, container: u32, name: &str) -> Option<&ModelDoc> {
        self.docs.values().find(|doc| doc.container == container && is_same(&doc.name, name))
    }

    /// The model that an object belongs to, also when it was removed from it.
    pub fn owner(&self, object: u32) -> Option<&ModelDoc> {
        self.docs.get(self.objects.get(object)?)
    }

    /// Ids for objects that are added to a model.
    pub fn new_objects(project: &mut Project, doc: DocId, count: usize) -> Result<Range<u32>> {
        let ids = project.ids(u32::try_from(count).map_err(|error| AppError::internal(error.to_string()))?);
        project.parts.get_mut::<Self>()?.objects.insert(ids.clone(), doc);
        Ok(ids)
    }

    /// A save of a file begins, and has reserved it before the lock of the project is given back.
    pub fn note_save(&self, container: u32) {
        *self.saves.lock().entry(container).or_default() += 1;
    }

    /// Goes up with every save of a file. With another value than before a read, the read may have got the old file. Ask it
    /// with the project locked for a change: under a shared lock a save can be between its note and its reservation.
    pub(super) fn saves(&mut self, container: u32) -> u32 {
        self.saves.get_mut().get(&container).copied().unwrap_or_default()
    }

    /// Opens a model that was read. One that is open already stays as it is.
    pub(super) fn open_doc(project: &mut Project, container: u32, files: ModelFiles) -> Result<DocId> {
        let bank = project.parts.get::<Self>()?;
        let name = &files.name;
        if let Some(doc) = bank.find(container, name) {
            return Ok(doc.id);
        }
        // A file can have several models
        let key = format!("{}|{}", bank.container(container)?.path.key(), name.to_lowercase());
        let id = project.open_doc(DocKey::new(EDITOR, key), UnsavedRule::AnyEdit)?;
        let ids = Self::new_objects(project, id, object_count(&files.model.flver))?;
        let doc = ModelDoc::new(id, container, files, ids);
        project.parts.get_mut::<Self>()?.docs.insert(id, doc);
        Ok(id)
    }

    /// Replaces an open model and the files beside it by what was read. For `Edit::replace`.
    pub(super) fn replace_doc(project: &mut Project, doc: DocId, files: ModelFiles) -> Result<()> {
        let container = project.parts.get::<Self>()?.open(doc)?.container;
        let ids = Self::new_objects(project, doc, object_count(&files.model.flver))?;
        let new = ModelDoc::new(doc, container, files, ids);
        project.parts.get_mut::<Self>()?.docs.insert(doc, new);
        Ok(())
    }

    /// The same for the model alone.
    pub(super) fn replace_model(project: &mut Project, doc: DocId, model: ModelFile) -> Result<()> {
        let ids = Self::new_objects(project, doc, object_count(&model.flver))?;
        project.parts.get_mut::<Self>()?.open_mut(doc)?.replace_model(model, ids);
        Ok(())
    }

    /// Closes a model with the undo steps that touched it, and gives their number.
    pub(super) fn close_doc(project: &mut Project, doc: DocId) -> Result<usize> {
        let dropped = project.close_doc(doc)?;
        let bank = project.parts.get_mut::<Self>()?;
        bank.docs.shift_remove(&doc);
        bank.objects.retain(|owner| *owner != doc);
        forget_vanilla(project, doc);
        Ok(dropped)
    }
}

pub(super) fn closed() -> AppError {
    AppError::not_found("The model isn't open anymore")
}

/// The map of a map piece or collision, by its folder (`DeriveMapID`).
fn map_of(path: &str, game: ProjectType) -> Option<String> {
    let parts: Vec<_> = path.split('/').collect();
    let map = match game {
        ProjectType::ER | ProjectType::AC6 | ProjectType::NR | ProjectType::DB_NT | ProjectType::DB => parts.get(3)?,
        ProjectType::DS2 | ProjectType::DS2S => sb_project::project_model::names::pure_file_name(parts.get(3)?),
        _ => parts.get(2)?,
    };
    Some(map.to_owned())
}
