//! The open files of one kind, each a document of the Map Editor. A step of the undo has whole files: they are small, or share
//! what is large.

use std::collections::BTreeMap;
use std::mem::swap;
use std::sync::Arc;

use ed_map::session::history;
use sb_containers::DcxType;
use sb_contract::{
    Action, AppError, ChangedIds, Changes, Description, DocId, HistoryId, InFile, Part, Project, Result, TaskContext,
};
use sb_edit::{DocKey, Edit, PendingFile, UnsavedRule};
use sb_project::project_model::ProjectModel;
use sb_project::vfs::VfsPath;

use super::{refused, words};

/// What such a file has in it.
pub trait ListFile: Clone + PartialEq + Send + Sync + 'static {
    /// How the texts about it begin: `_Saved`, `_Failed_Read` and `_Failed_Write`.
    const TEXTS: &'static str;

    /// The name is that of the file, without extensions.
    fn read(name: &str, data: &[u8]) -> sb_io::Result<Self>;
    fn write(&self) -> sb_io::Result<Vec<u8>>;
}

pub struct Opened<T> {
    pub doc: DocId,
    pub now: Arc<T>,
    /// As it was read or written last.
    pub saved: Arc<T>,
    compression: DcxType,
}

/// By path. The message is that of one that can't be read.
pub struct Store<T>(BTreeMap<VfsPath, Result<Opened<T>, String>>);

impl<T> Default for Store<T> {
    fn default() -> Self {
        Self(BTreeMap::new())
    }
}

impl<T: Send + Sync + 'static> Part for Store<T> {}

/// `None` when it wasn't opened yet.
pub fn find<'a, T: ListFile>(project: &'a Project, path: &VfsPath) -> Option<Result<&'a Opened<T>, &'a str>> {
    let Store(files) = project.parts.get::<Store<T>>().ok()?;
    files.get(path).map(|file| file.as_ref().map_err(String::as_str))
}

pub fn opened<'a, T: ListFile>(project: &'a Project, path: &VfsPath) -> Result<&'a Opened<T>> {
    let file = find(project, path).and_then(Result::ok);
    file.ok_or_else(|| AppError::not_loaded(format!("{path} isn't open")))
}

pub fn all<T: ListFile>(project: &Project) -> impl Iterator<Item = (&VfsPath, Result<&Opened<T>, &str>)> {
    let store = project.parts.get::<Store<T>>().ok();
    store.into_iter().flat_map(|Store(files)| files).map(|(path, file)| (path, file.as_ref().map_err(String::as_str)))
}

pub fn is_unsaved<T: ListFile>(project: &Project, path: &VfsPath) -> bool {
    matches!(find::<T>(project, path), Some(Ok(file)) if project.documents().is_unsaved(file.doc))
}

/// What a file has in it, and how it was compressed.
pub fn read<T: ListFile>(model: &ProjectModel, path: &VfsPath) -> Result<(T, DcxType)> {
    let data = model.files.fs().read(path)?;
    let (data, compression) = sb_containers::unwrap_dcx(&data, &Default::default()).in_file(path.as_str())?;
    let name = path.file_name().split('.').next().unwrap_or_default();
    Ok((T::read(name, &data).in_file(path.as_str())?, compression))
}

pub fn open<T: ListFile>(cx: &TaskContext, paths: &[VfsPath]) -> Result<()> {
    let is_new = |project: &Project, path: &VfsPath| find::<T>(project, path).is_none();
    let (model, paths) = cx.read(|project| {
        let paths: Vec<_> = paths.iter().filter(|path| is_new(project, path)).cloned().collect();
        Ok((project.parts.get::<ProjectModel>()?.clone(), paths))
    })?;
    if paths.is_empty() {
        return Ok(());
    }
    let mut files = Vec::new();
    for path in paths {
        cx.check()?;
        files.push((read::<T>(&model, &path), path));
    }
    cx.edit(|project| {
        for (file, path) in files {
            if !is_new(project, &path) {
                continue;
            }
            let file = match file {
                Ok((contents, compression)) => {
                    let now = Arc::new(contents);
                    let doc = project.open_doc(key(&path), UnsavedRule::Differs)?;
                    Ok(Opened { doc, saved: now.clone(), now, compression })
                }
                Err(error) => {
                    tracing::error!(
                        "{} {error}",
                        words(project, &format!("{}_Failed_Read", T::TEXTS), &[&path.as_str()])
                    );
                    Err(error.message)
                }
            };
            project.parts.get_or_default::<Store<T>>().0.insert(path, file);
        }
        ed_map::page::tell_all(project);
        Ok(())
    })
}

fn key(path: &VfsPath) -> DocKey {
    DocKey::new(ed_map::session::EDITOR, path.as_str())
}

/// Opens a file that isn't written yet, compressed like another one.
pub fn add<T: ListFile>(project: &mut Project, path: VfsPath, contents: T, like: Option<&VfsPath>) -> Result<()> {
    let of_like = like.and_then(|path| find::<T>(project, path)).and_then(Result::ok).map(|file| file.compression);
    let of_any = all::<T>(project).find_map(|(_, file)| Some(file.ok()?.compression));
    let compression = of_like.or(of_any).unwrap_or(DcxType::DcxKrak);
    let now = Arc::new(contents);
    let doc = project.open_doc(key(&path), UnsavedRule::Differs)?;
    let file = Opened { doc, saved: now.clone(), now, compression };
    project.parts.get_or_default::<Store<T>>().0.insert(path, Ok(file));
    project.mark_unsaved(doc);
    Ok(())
}

/// Changes a file as a step of the view. `name` is what the history calls it.
pub fn edit<T: ListFile>(
    project: &mut Project,
    view: u32,
    path: &VfsPath,
    name: String,
    change: impl FnOnce(&mut T) -> Result<()>,
) -> Result<()> {
    project.take_back()?;
    let mut new = (*opened::<T>(project, path)?.now).clone();
    change(&mut new)?;
    replace(project, history(view), name, vec![(path.clone(), new)])
}

/// Gives files other contents as one step. Those that stay the same aren't touched.
pub fn replace<T: ListFile>(
    project: &mut Project,
    history: HistoryId,
    name: String,
    files: Vec<(VfsPath, T)>,
) -> Result<()> {
    project.take_back()?;
    let mut changed = Vec::new();
    for (path, new) in files {
        if new != *opened::<T>(project, &path)?.now {
            changed.push((path, Arc::new(new)));
        }
    }
    if !changed.is_empty() {
        project.execute(history, Box::new(Swap { name, files: changed }))?;
    }
    Ok(())
}

struct Swap<T> {
    name: String,
    /// With what each of them has when the step is on the other side.
    files: Vec<(VfsPath, Arc<T>)>,
}

impl<T: ListFile> Swap<T> {
    fn swap(&mut self, project: &mut Project) -> Result<Changes> {
        for (path, _) in &self.files {
            opened::<T>(project, path)?;
        }
        let Store(open) = project.parts.get_mut::<Store<T>>()?;
        let mut docs = Vec::new();
        for (path, other) in &mut self.files {
            if let Some(Ok(file)) = open.get_mut(path) {
                swap(&mut file.now, other);
                docs.push(file.doc);
            }
        }
        Ok(Changes { docs, ids: ChangedIds::All, reveal: None })
    }
}

impl<T: ListFile> Action for Swap<T> {
    fn apply(&mut self, project: &mut Project, _: bool) -> Result<Changes> {
        self.swap(project)
    }

    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        self.swap(project)
    }

    fn describe(&self) -> Description {
        let paths: Vec<_> = self.files.iter().map(|(path, _)| path.as_str()).collect();
        Description { name: self.name.clone(), details: Some(paths.join("\n")) }
    }
}

pub fn pending<T: ListFile>(project: &Project) -> Vec<PendingFile> {
    let unsaved = all::<T>(project).filter_map(|(path, file)| Some((path, file.ok()?)));
    let unsaved = unsaved.filter(|(_, file)| project.documents().is_unsaved(file.doc));
    unsaved.map(|(path, file)| pending_file(project, path, file)).collect()
}

fn pending_file<T: ListFile>(project: &Project, path: &VfsPath, file: &Opened<T>) -> PendingFile {
    let (doc, now, compression) = (file.doc, file.now.clone(), file.compression);
    let failed = words(project, &format!("{}_Failed_Write", T::TEXTS), &[&path.as_str()]);
    let written = now.clone();
    let write = {
        let path = path.clone();
        move |files: &sb_edit::SaveFiles| {
            let data = now.write().and_then(|data| match compression {
                DcxType::None => Ok(data),
                compression => sb_containers::compress(&data, compression),
            });
            let done = data.in_file(path.as_str()).and_then(|data| files.write(&path, &data));
            done.inspect_err(|_| tracing::error!("{failed}"))
        }
    };
    let to = path.clone();
    PendingFile::new(path.file_name(), vec![doc], vec![path.clone()], write).on_saved(move |project| {
        tracing::info!("{}", words(project, &format!("{}_Saved", T::TEXTS), &[&to.as_str()]));
        let Ok(Store::<T>(files)) = project.parts.get_mut() else { return };
        // It can have been reverted since
        if let Some(Ok(file)) = files.get_mut(&to).filter(|file| file.as_ref().is_ok_and(|file| file.doc == doc)) {
            file.saved = written;
        }
        ed_map::page::tell_all(project);
    })
}

/// Drops what is unsaved, or this one, and what couldn't be read, to be read again.
pub fn revert<T: ListFile>(project: &mut Project, path: Option<&VfsPath>) -> Result<()> {
    if project.is_saving() {
        return Err(refused(project, "MAPLST_Is_Saving", &[]));
    }
    let is_wanted = |of: &VfsPath| path.is_none_or(|path| path == of);
    let wanted = all::<T>(project).filter(|(path, file)| {
        is_wanted(path) && file.as_ref().map_or(true, |file| project.documents().is_unsaved(file.doc))
    });
    let wanted: Vec<_> = wanted.map(|(path, file)| (path.clone(), file.ok().map(|file| file.doc))).collect();
    for (path, doc) in wanted {
        project.parts.get_mut::<Store<T>>()?.0.remove(&path);
        let Some(doc) = doc else { continue };
        project.close_doc(doc)?;
        let model = project.parts.get_mut::<ProjectModel>()?;
        if !model.files.fs().exists(&path) {
            model.locator.remove(&path);
        }
    }
    project.update_unsaved();
    Ok(())
}

pub fn close<T: ListFile>(project: &mut Project) {
    let docs: Vec<_> = all::<T>(project).filter_map(|(_, file)| Some(file.ok()?.doc)).collect();
    for doc in docs {
        if let Err(error) = project.close_doc(doc) {
            tracing::error!("A file wasn't closed: {error}");
        }
    }
    project.parts.remove::<Store<T>>();
}
