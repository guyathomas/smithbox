//! Making, copying, renaming and deleting whole ESDs and their containers. Every refusal is a localization key.

use std::mem::swap;
use std::sync::Arc;

use sb_containers::DcxType;
use sb_contract::{Action, AppError, ChangedIds, Changes, Description, DocId, Project, Result, TaskContext};
use sb_edit::{wait_for_saves, DocKey, Edit, UnsavedRule};
use sb_fx::esd::binder;
use sb_project::project_model::ProjectModel;
use sb_project::vfs::VfsPath;
use sb_scripts::Esd;

use super::action::history;
use super::containers::{is_same_name, no_container, no_file, DiskImage, ScriptChange, Template};
use super::loading::Reading;
use super::{comments, open, text, Container, Contents, EsdBank, EsdFile, Origin, EDITOR};
use crate::esd_core::{count_objects, EsdModel, ScriptKind};

const NOT_IN_BINDER: &str = "ESD_File_Not_Binder_Entry";
const NAME_TAKEN: &str = "ESD_File_Name_Taken";

impl EsdBank {
    fn names<'a>(&'a self, container: &'a Container) -> Vec<&'a str> {
        self.files_of(container).map(|file| &*file.name).collect()
    }

    /// Why an ESD can't be copied within its binder under this name.
    pub fn duplicate_refusal(&self, file: u32, name: &str) -> Option<&'static str> {
        match self.in_binder(file) {
            Some((file, container)) if file.content.is_ok() => {
                binder::name_refusal(name, self.names(container), container.kind == ScriptKind::Talk)
            }
            _ => Some(NOT_IN_BINDER),
        }
    }

    /// Why an ESD can't have this name. `ESD_Edit_No_Change` when it has it already.
    pub fn rename_refusal(&self, file: u32, name: &str) -> Option<&'static str> {
        match self.in_binder(file) {
            Some((file, container)) if file.content.is_ok() => {
                let others = self.names(container).into_iter().filter(|other| !is_same_name(other, &file.name));
                match file.name == name {
                    true => Some("ESD_Edit_No_Change"),
                    false => binder::name_refusal(name, others, container.kind == ScriptKind::Talk),
                }
            }
            _ => Some(NOT_IN_BINDER),
        }
    }

    /// Why an ESD can't be deleted: only one in a binder can, and not its last.
    pub fn delete_refusal(&self, file: u32) -> Option<&'static str> {
        match self.in_binder(file) {
            Some((_, container)) if container.files().len() < 2 => Some("ESD_File_Delete_Last_Refused"),
            Some(_) => None,
            None => Some(NOT_IN_BINDER),
        }
    }

    /// Why a binder can't get a new ESD of this name.
    pub fn new_file_refusal(&self, container: DocId, name: &str) -> Option<&'static str> {
        match self.container(container) {
            Ok(container) if container.is_binder && container.is_read() => {
                binder::name_refusal(name, self.names(container), container.kind == ScriptKind::Talk)
            }
            _ => Some(NOT_IN_BINDER),
        }
    }

    /// The other binders that have an ESD of this name, among those that were read. Talk IDs are global.
    pub fn name_used_elsewhere(&self, container: DocId, name: &str) -> Vec<&str> {
        let has_name = |container: &&Container| self.files_of(container).any(|file| is_same_name(&file.name, name));
        let others = self.containers().filter(|other| other.doc != container);
        others.filter(has_name).map(|container| &*container.name).collect()
    }

    /// Why there can't be a new container like this one under another stem. `is_file` says whether the project or the game
    /// has a file.
    pub fn new_container_refusal(
        &self,
        source: DocId,
        stem: &str,
        is_file: impl Fn(&VfsPath) -> bool,
    ) -> Option<&'static str> {
        let Ok(source) = self.container(source) else { return Some(NOT_IN_BINDER) };
        let is_like = |other: &&Container| other.is_binder == source.is_binder && other.kind == source.kind;
        let taken = self.containers().filter(is_like).map(Container::stem);
        let is_talk_binder = source.is_binder && source.kind == ScriptKind::Talk;
        binder::container_name_refusal(stem, is_talk_binder, taken).or_else(|| {
            let is_free = source.renamed(stem).is_ok_and(|(path, _)| self.is_free(&path) && !is_file(&path));
            (!is_free).then_some(NAME_TAKEN)
        })
    }

    /// A free stem for a copy of a container: the next map for a talk binder, else `c0000_copy`.
    pub fn suggest_stem(&self, source: DocId, is_file: impl Fn(&VfsPath) -> bool) -> Result<String> {
        let stem = self.container(source)?.stem();
        let is_map = |name: &str| binder::container_name_refusal(name, true, None).is_none();
        let next_map = || {
            let (start, last) = stem.rsplit_once('_')?;
            let mut names = (last.parse::<u32>().ok()? + 1..100).map(|last| format!("{start}_{last:02}"));
            names.find(|name| self.new_container_refusal(source, name, &is_file).is_none())
        };
        let next = is_map(stem).then(next_map).flatten();
        Ok(next.unwrap_or_else(|| binder::suggest_name(stem, self.containers().map(Container::stem))))
    }

    /// Why a container can't be deleted. The game would still load a file that only it has.
    pub fn delete_container_refusal(&self, container: DocId) -> Option<&'static str> {
        match self.container(container) {
            Err(_) => Some(NOT_IN_BINDER),
            Ok(container) if container.is_reverting => Some("ESD_File_Already_Reverting"),
            Ok(container) if container.origin == Origin::Game => Some("ESD_File_Delete_Vanilla_Refused"),
            Ok(_) => None,
        }
    }

    fn in_binder(&self, file: u32) -> Option<(&EsdFile, &Container)> {
        let file = self.files.get(&file)?;
        let container = self.container(file.container).ok()?;
        (container.is_binder && container.files().contains(&file.id)).then_some((file, container))
    }
}

impl Container {
    /// The path and the name it would have under another stem.
    fn renamed(&self, stem: &str) -> Result<(VfsPath, String)> {
        let rest = |name: &str| name.find('.').map_or(String::new(), |dot| name[dot..].to_owned());
        let path = self.path.parent().join(&format!("{stem}{}", rest(self.path.file_name())))?;
        Ok((path, format!("{stem}{}", rest(&self.name))))
    }

    fn template(&self, new_stem: &str) -> Template {
        let new_stem = new_stem.to_owned();
        match &self.origin {
            // This one has no file yet. C# reads it all the same, and the copy can't be saved before it is
            Origin::New(Some(template)) => Template { new_stem, ..template.clone() },
            _ => Template { path: self.path.clone(), stem: self.stem().to_owned(), new_stem },
        }
    }
}

/// A change to the list of the containers or to the files of one.
enum Change {
    /// A file of a container, at this place.
    File { file: u32, index: usize },
    /// The other name of a file, with its entry and the name within the ESD, if that changes too.
    Rename { file: u32, name: String, entry_name: Option<String>, internal: Option<String>, revision: ScriptChange },
    /// A container of the list. One that has a file in the project and is out is deleted by the next save.
    Container { doc: DocId },
    /// The project's file in place of the game's. The next save deletes it when it is out.
    Override { doc: DocId },
}

struct ChangeFiles {
    name: String,
    change: Change,
    /// Whether it puts something in or takes it out. A rename is the same both ways.
    puts_in: bool,
}

impl ChangeFiles {
    /// What another view has put in or taken out already stays so.
    fn put(&mut self, project: &mut Project, is_in: bool) -> Result<Changes> {
        let is_whole = matches!(self.change, Change::Container { .. } | Change::Override { .. });
        if is_whole && project.is_saving() {
            // Whether a container has a file is only known when the save is over
            return Err(AppError::conflict(text(project, "ESD_Core_Being_Saved", &[])));
        }
        let bank = project.parts.get_mut::<EsdBank>()?;
        let (doc, ids) = match &mut self.change {
            Change::File { file, index } => {
                let doc = bank.files.get(file).ok_or_else(no_file)?.container;
                let container = bank.containers.get_mut(&doc).ok_or_else(no_container)?;
                let Contents::Read(files) = &mut container.contents else { return Err(no_file()) };
                match files.iter().position(|other| other == file) {
                    Some(place) if !is_in => {
                        files.remove(place);
                        *index = place;
                    }
                    None if is_in => files.insert((*index).min(files.len()), *file),
                    _ => {}
                }
                (doc, vec![*file])
            }
            Change::Rename { file: id, name, entry_name, internal, revision } => {
                let file = bank.files.get_mut(id).ok_or_else(no_file)?;
                swap(&mut file.name, name);
                swap(&mut file.entry_name, entry_name);
                if let (Some(internal), Ok(model)) = (internal, &mut file.content) {
                    if let Some(inner) = &mut Arc::make_mut(model).header.name {
                        swap(inner, internal);
                    }
                }
                revision.swap(file);
                (file.container, vec![*id])
            }
            Change::Container { doc } => {
                let has_file = !bank.containers.get(doc).ok_or_else(no_container)?.is_new();
                match bank.listed.iter().position(|listed| listed == doc) {
                    Some(place) if !is_in => {
                        bank.listed.remove(place);
                        bank.deleted.extend(has_file.then_some(*doc));
                    }
                    None if is_in => {
                        bank.deleted.retain(|deleted| deleted != doc);
                        bank.list(*doc);
                    }
                    _ => {}
                }
                (*doc, Vec::new())
            }
            Change::Override { doc } => {
                bank.containers.get_mut(doc).ok_or_else(no_container)?.is_reverting = !is_in;
                (*doc, Vec::new())
            }
        };
        Ok(Changes { docs: vec![doc], ids: ChangedIds::These(ids), reveal: None })
    }
}

impl Action for ChangeFiles {
    fn apply(&mut self, project: &mut Project, _redo: bool) -> Result<Changes> {
        self.put(project, self.puts_in)
    }

    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        self.put(project, !self.puts_in)
    }

    fn describe(&self) -> Description {
        Description::new(self.name.clone())
    }
}

fn run(project: &mut Project, view: u32, name: &str, change: Change, puts_in: bool) -> Result<Changes> {
    let name = text(project, name, &[]);
    project.execute(history(view), Box::new(ChangeFiles { name, change, puts_in }))
}

/// The error for a refusal, with the name in it.
fn refuse(project: &Project, refusal: Option<&'static str>, name: &str) -> Result<()> {
    refusal.map_or(Ok(()), |key| Err(AppError::refused(text(project, key, &[&name]))))
}

fn new_model(project: &Project, esd: &Esd, compression: DcxType) -> EsdModel {
    let mut ids = project.ids(count_objects(esd));
    EsdModel::from_esd(esd, compression, &mut || ids.next().unwrap_or_else(|| project.new_id()))
}

/// A new ESD for a binder, at this place.
struct NewFile<'a> {
    container: DocId,
    index: usize,
    name: &'a str,
    esd: Esd,
    compression: DcxType,
}

impl NewFile<'_> {
    /// The answer is its id.
    fn insert(self, project: &mut Project, view: u32, history: &str) -> Result<(u32, Changes)> {
        let model = new_model(project, &self.esd, self.compression);
        let id = project.new_id();
        let bank = project.parts.get_mut::<EsdBank>()?;
        bank.files.insert(id, EsdFile::new(id, self.container, self.name, true, model, bank.is_des));
        Ok((id, run(project, view, history, Change::File { file: id, index: self.index }, true)?))
    }
}

/// Copies an ESD within its binder, right after it. The answer is the id of the copy, also for the other functions here.
pub fn duplicate_file(project: &mut Project, view: u32, file: u32, name: &str) -> Result<(u32, Changes)> {
    project.take_back()?;
    let bank = project.parts.get::<EsdBank>()?;
    refuse(project, bank.duplicate_refusal(file, name), name)?;
    let (source, container) = bank.in_binder(file).ok_or_else(no_file)?;
    let index = container.files().iter().position(|other| *other == file).map_or(0, |place| place + 1);
    let model = bank.model(file)?;
    let (esd, compression) = (binder::copy(&model.to_esd(), &source.name, name)?, model.compression);
    let copy = NewFile { container: container.doc, index, name, esd, compression };
    copy.insert(project, view, "ESD_File_Duplicate")
}

/// Puts an empty ESD at the end of a binder, in the format of the others.
pub fn add_blank_file(project: &mut Project, view: u32, container: DocId, name: &str) -> Result<(u32, Changes)> {
    project.take_back()?;
    let bank = project.parts.get::<EsdBank>()?;
    refuse(project, bank.new_file_refusal(container, name), name)?;
    let container = bank.container(container)?;
    let (esd, compression) = blank(bank.files_of(container).find_map(EsdFile::model), name);
    let new = NewFile { container: container.doc, index: container.files().len(), name, esd, compression };
    new.insert(project, view, "ESD_File_New_Esd")
}

fn blank(sibling: Option<&EsdModel>, name: &str) -> (Esd, DcxType) {
    let esd = binder::blank(sibling.map(EsdModel::to_esd).as_ref(), name);
    (esd, sibling.map_or(DcxType::None, |sibling| sibling.compression))
}

/// Renames an ESD of a binder. The name within it follows when it was the same. `None` when it has that name.
pub fn rename_file(project: &mut Project, view: u32, file: u32, name: &str) -> Result<Option<Changes>> {
    project.take_back()?;
    let bank = project.parts.get::<EsdBank>()?;
    let refusal = bank.rename_refusal(file, name);
    if refusal == Some("ESD_Edit_No_Change") {
        return Ok(None);
    }
    refuse(project, refusal, name)?;
    let source = bank.file(file).ok_or_else(no_file)?;
    let follows = bank.model(file)?.header.name.as_deref().is_some_and(|inner| is_same_name(inner, &source.name));
    let change = Change::Rename {
        file,
        name: name.to_owned(),
        entry_name: Some(format!("{name}.esd")),
        internal: follows.then(|| name.to_owned()),
        revision: ScriptChange::default(),
    };
    run(project, view, "ESD_File_Rename", change, true).map(Some)
}

/// Takes an ESD out of its binder.
pub fn delete_file(project: &mut Project, view: u32, file: u32) -> Result<Changes> {
    let bank = project.parts.get::<EsdBank>()?;
    let name = bank.file(file).map_or("", |file| &file.name);
    refuse(project, bank.delete_refusal(file), name)?;
    run(project, view, "ESD_File_Delete", Change::File { file, index: 0 }, false)
}

/// Copies a container with all its ESDs under another stem, in the same folder. It is a file with the next save.
pub fn duplicate_container(cx: &TaskContext, view: u32, source: DocId, stem: &str) -> Result<DocId> {
    make_container(cx, view, source, stem, None)
}

/// A binder like another, with its header and other files, that holds one empty ESD.
pub fn new_binder(cx: &TaskContext, view: u32, template: DocId, stem: &str, first: &str) -> Result<DocId> {
    make_container(cx, view, template, stem, Some(first))
}

/// `first`: the name of the only ESD of a new binder. Without one the ESDs are those of `source`.
fn make_container(cx: &TaskContext, view: u32, source: DocId, stem: &str, first: Option<&str>) -> Result<DocId> {
    let refusal = |project: &Project| -> Result<()> {
        let bank = project.parts.get::<EsdBank>()?;
        let files = &project.parts.get::<ProjectModel>()?.files;
        let like = bank.container(source)?;
        let of_binder = first.filter(|_| !like.is_binder).map(|_| NOT_IN_BINDER);
        let of_name = || bank.new_container_refusal(source, stem, |path| files.fs().exists(path));
        let of_first = || binder::name_refusal(first?, None, like.kind == ScriptKind::Talk);
        refuse(project, of_binder.or_else(of_name).or_else(of_first), stem)
    };
    wait_for_saves(cx)?;
    cx.read(refusal)?;
    open(cx, source)?;

    let (is_binder, models, new_name, reading) = cx.read(|project| {
        let bank = project.parts.get::<EsdBank>()?;
        let container = bank.container(source)?;
        if let ([file], false) = (container.files(), container.is_binder) {
            bank.model(*file)?;
        }
        let model = |file: &EsdFile| Some((file.name.clone(), file.content.as_ref().ok()?.clone()));
        let models: Vec<_> = bank.files_of(container).filter_map(model).collect();
        Ok((container.is_binder, models, container.renamed(stem)?.1, Reading::new(project)?))
    })?;
    // Without a lock, as a whole binder takes a while
    let esds = match first {
        Some(name) => vec![(name.to_owned(), blank(models.first().map(|(_, model)| &**model), name))],
        None => {
            let copies = models.iter().map(|(old, model)| {
                let name = if is_binder { old } else { stem };
                Ok((name.to_owned(), (binder::copy(&model.to_esd(), old, name)?, model.compression)))
            });
            copies.collect::<Result<_>>()?
        }
    };
    // An earlier container of this name can have left some
    let comments = comments::read(&reading, &new_name);
    cx.edit(|project| {
        project.take_back()?;
        // Again, because the list can have changed since. That no file has the path can't be looked up here
        let bank = project.parts.get::<EsdBank>()?;
        refuse(project, bank.new_container_refusal(source, stem, |_| false), stem)?;
        let like = bank.container(source)?;
        let (path, name) = like.renamed(stem)?;
        let template = like.is_binder.then(|| like.template(stem));
        let (kind, is_des) = (like.kind, bank.is_des);

        let key = DocKey::new(EDITOR, path.as_str());
        // An undone one that a redo could still bring back
        if let Some(old) = project.documents().find(&key) {
            project.close_doc(old)?;
            project.parts.get_mut::<EsdBank>()?.drop_container(old);
        }
        let doc = project.open_doc(key, UnsavedRule::Differs)?;
        let mut files = Vec::new();
        for (name, (esd, compression)) in &esds {
            let model = new_model(project, esd, *compression);
            files.push(EsdFile::new(project.new_id(), doc, name, is_binder, model, is_des));
        }
        let container = Container {
            doc,
            path,
            name,
            kind,
            is_binder,
            origin: Origin::New(template),
            disk: None,
            in_game: false,
            is_reverting: false,
            contents: Contents::Read(files.iter().map(|file| file.id).collect()),
            edd: None,
            comments: Default::default(),
        };
        let bank = project.parts.get_mut::<EsdBank>()?;
        bank.containers.insert(doc, container);
        bank.files.extend(files.into_iter().map(|file| (file.id, file)));
        bank.attach_comments(doc, &comments)?;
        let history = match (first, is_binder) {
            (Some(_), _) => "ESD_File_New_Binder",
            (None, true) => "ESD_File_Duplicate_Binder",
            (None, false) => "ESD_File_Duplicate_Loose",
        };
        run(project, view, history, Change::Container { doc }, true)?;
        Ok(doc)
    })
}

/// Deletes a container that the project has. If the game has it too, that one is used again. The project's file goes to
/// the backup folder with the next save, and an undo before that brings the container back.
pub fn delete_container(cx: &TaskContext, view: u32, container: DocId) -> Result<Changes> {
    wait_for_saves(cx)?;
    // Deleting an unopened or unreadable binder does not require parsing it.
    // Keep the bytes the user chose to remove distinct from any later replacement.
    let unread = cx.read(|project| {
        let bank = project.parts.get::<EsdBank>()?;
        refuse(project, bank.delete_container_refusal(container), "")?;
        let target = bank.container(container)?;
        if target.origin == Origin::Project && target.disk.is_none() {
            Ok(Some((project.parts.get::<ProjectModel>()?.files.clone(), target.path.clone())))
        } else {
            Ok(None)
        }
    })?;
    let disk = unread
        .map(|(files, path)| files.project().read(&path).map(|bytes| DiskImage::new(&bytes, None)))
        .transpose()?;
    cx.edit(|project| {
        let bank = project.parts.get::<EsdBank>()?;
        refuse(project, bank.delete_container_refusal(container), "")?;
        let bank = project.parts.get_mut::<EsdBank>()?;
        let container = bank.containers.get_mut(&container).ok_or_else(no_container)?;
        if container.disk.is_none() && container.origin == Origin::Project {
            container.disk = disk;
        }
        let history = if container.is_binder { "ESD_File_Delete_Binder" } else { "ESD_File_Delete_Loose" };
        let doc = container.doc;
        let change = match container.origin == Origin::Project && container.in_game {
            true => Change::Override { doc },
            false => Change::Container { doc },
        };
        run(project, view, history, change, false)
    })
}

/// Insert a whole imported script into an open binder, preserving its internal name,
/// compression and DLSE origin while assigning fresh project IDs.
pub(crate) fn insert_merged(project: &mut Project, view: u32, doc: DocId, name: &str, source: &EsdModel) -> Result<()> {
    let bank = project.parts.get::<EsdBank>()?;
    let container = bank.container(doc)?;
    if !container.is_binder
        || !container.is_read()
        || bank.files_of(container).any(|file| is_same_name(&file.name, name))
    {
        return Err(AppError::conflict("The ESD binder changed"));
    }
    let index = container.files().len();
    let (esd, origin) = source.to_dlse_parts();
    let model = match origin {
        Some(origin) => {
            let compression = source.dlse.as_ref().map_or(DcxType::None, |d| d.compression);
            EsdModel::from_dlse(&esd, origin, compression, &mut || project.new_id())
        }
        None => new_model(project, &esd, source.compression),
    };
    let id = project.new_id();
    let bank = project.parts.get_mut::<EsdBank>()?;
    let is_dlse = bank.is_des || model.dlse.is_some();
    bank.files.insert(id, EsdFile::new(id, doc, name, true, model, is_dlse));
    run(project, view, "ESD_Merge_Header", Change::File { file: id, index }, true)?;
    Ok(())
}
