//! What each view shows and has selected (`FileViewHandler.cs`, `FileSelection.cs`), and links (`FileCommandQueue.cs`).

use std::collections::HashSet;

use sb_contract::event::{ViewChange, ViewChanged};
use sb_contract::{AppError, Event, Part, Project, Registry, Result, TaskContext};
use sb_settings::Localization;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::contents::{self, Contents, Details};
use crate::tree::FileTree;
use crate::{lists, EDITOR};

/// The open views and which of them links use.
#[derive(Debug, Clone)]
pub struct FileViews {
    /// A closed one leaves a gap, which the next new one takes.
    views: Vec<Option<FileView>>,
    active: u32,
}

impl Part for FileViews {}

#[derive(Debug, Clone, Default)]
pub struct FileView {
    /// The selected folder, for what is done with a whole folder.
    pub folder: Option<u32>,
    /// The folders that are open in the list.
    pub open: HashSet<u32>,
    /// The selected files, in the order they were selected in.
    pub picked: Vec<u32>,
    /// The one of them that is shown.
    pub file: Option<u32>,
    pub shown: Shown,
    /// The key of the entry to select once the file is read.
    wanted: Option<String>,
    /// The open entries, those that are selected, and the one of them that is shown.
    pub open_entries: HashSet<u32>,
    pub picked_entries: Vec<u32>,
    pub entry: Option<u32>,
    /// A texture of the shown entry, or of the file when that is a TPF.
    pub texture: Option<u32>,
    reveal: Option<Reveal>,
}

/// What is known about the shown file.
#[derive(Debug, Clone, Default)]
pub enum Shown {
    /// It still has to be read.
    #[default]
    Unread,
    Read(Box<Details>, Contents),
}

/// A row that the list scrolls to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "FileReveal")]
pub struct Reveal {
    pub id: u32,
    /// Another number each time, also for the same row.
    pub round: u32,
}

impl FileView {
    pub fn contents(&self) -> Option<&Contents> {
        match &self.shown {
            Shown::Unread => None,
            Shown::Read(_, contents) => Some(contents),
        }
    }

    pub fn details(&self) -> Option<&Details> {
        match &self.shown {
            Shown::Unread => None,
            Shown::Read(details, _) => Some(details),
        }
    }

    /// Shows a file, which is read by [`contents::read`].
    pub fn show(&mut self, file: Option<u32>, wanted: Option<String>) {
        if self.file == file && wanted.is_none() {
            return;
        }
        self.file = file;
        self.shown = Shown::Unread;
        self.wanted = wanted;
        self.forget_entries();
    }

    fn forget_entries(&mut self) {
        self.open_entries.clear();
        self.picked_entries.clear();
        (self.entry, self.texture) = (None, None);
    }

    pub(crate) fn read(&mut self, details: Details, contents: Contents) {
        self.forget_entries();
        if let Some(key) = self.wanted.take() {
            if let Some(at) = contents.entries.iter().position(|entry| entry.key == key) {
                self.entry = Some(contents.entries[at].id);
                self.picked_entries = vec![contents.entries[at].id];
                self.open_entries.extend(contents.above(at));
            }
        }
        self.shown = Shown::Read(Box::new(details), contents);
    }
}

impl Default for FileViews {
    /// One view, which shows nothing.
    fn default() -> Self {
        Self { views: vec![Some(FileView::default())], active: 0 }
    }
}

fn closed() -> AppError {
    AppError::not_found("The view is closed")
}

fn emit(project: &Project, view: u32, change: ViewChange) {
    let editor = EDITOR.to_owned();
    project.emit(Event::ViewChanged(ViewChanged { project: project.id, editor, view, change }));
}

impl FileViews {
    /// `NotFound` when it is closed.
    pub fn get(&self, view: u32) -> Result<&FileView> {
        self.views.get(view as usize).and_then(Option::as_ref).ok_or_else(closed)
    }

    /// The numbers of the open views.
    fn numbers(&self) -> Vec<u32> {
        (0..).zip(&self.views).filter(|(_, view)| view.is_some()).map(|(number, _)| number).collect()
    }

    /// The one that links use.
    pub fn active(&self) -> u32 {
        self.active
    }

    /// Changes a view and tells the page.
    pub fn update<R>(project: &mut Project, view: u32, change: impl FnOnce(&mut FileView) -> R) -> Result<R> {
        let views = project.parts.get_mut::<Self>()?;
        let shown = views.views.get_mut(view as usize).and_then(Option::as_mut).ok_or_else(closed)?;
        let result = change(shown);
        emit(project, view, ViewChange::Selection);
        Ok(result)
    }

    /// Tells all views that what they show can look different.
    pub fn announce(project: &Project) {
        let Ok(views) = project.parts.get::<Self>() else { return };
        for number in views.numbers() {
            emit(project, number, ViewChange::Active);
        }
    }

    /// Lets go of files and folders that are gone from the tree.
    pub(crate) fn revalidate(project: &mut Project) {
        let Ok(tree) = project.parts.get::<FileTree>().cloned() else { return };
        let Ok(views) = project.parts.get_mut::<Self>() else { return };
        for view in views.views.iter_mut().flatten() {
            view.folder = view.folder.filter(|id| tree.folder(*id).is_some());
            view.open.retain(|id| tree.folder(*id).is_some());
            view.picked.retain(|id| tree.file(*id).is_some());
            if view.file.is_some_and(|id| tree.file(id).is_none()) {
                view.show(None, None);
            }
        }
        Self::announce(project);
    }

    /// The views that show this file read it again.
    pub(crate) fn read_again(project: &mut Project, path: &sb_project::vfs::VfsPath) {
        let Ok(tree) = project.parts.get::<FileTree>() else { return };
        let Some(id) = tree.find_file(path.as_str()).map(|file| file.id) else { return };
        let Ok(views) = project.parts.get_mut::<Self>() else { return };
        for view in views.views.iter_mut().flatten().filter(|view| view.file == Some(id)) {
            view.shown = Shown::Unread;
            view.forget_entries();
        }
        Self::announce(project);
    }

    fn open(project: &mut Project) -> Result<u32> {
        let views = project.parts.get_mut::<Self>()?;
        let free = views.views.iter().position(Option::is_none).unwrap_or(views.views.len());
        if free == views.views.len() {
            views.views.push(None);
        }
        views.views[free] = Some(FileView::default());
        views.active = free as u32;
        emit(project, free as u32, ViewChange::Opened);
        Ok(free as u32)
    }

    /// The last one can't be closed.
    fn close(project: &mut Project, view: u32) -> Result<()> {
        let views = project.parts.get_mut::<Self>()?;
        views.get(view)?;
        if views.numbers().len() < 2 {
            return Err(AppError::refused("The last view stays open"));
        }
        views.views[view as usize] = None;
        if views.active == view {
            views.active = views.numbers().last().copied().unwrap_or_default();
        }
        emit(project, view, ViewChange::Closed);
        Ok(())
    }

    fn activate(project: &mut Project, view: u32) -> Result<()> {
        let views = project.parts.get_mut::<Self>()?;
        views.get(view)?;
        views.active = view;
        Ok(())
    }

    /// Opens the folders above a file or folder and scrolls the list there.
    fn reveal(project: &mut Project, view: u32, id: u32) -> Result<()> {
        let above = project.parts.get::<FileTree>()?.above(id);
        let round = project.new_id();
        Self::update(project, view, |view| {
            view.open.extend(above);
            view.reveal = Some(Reveal { id, round });
        })
    }

    /// Selects a file and scrolls to it, or a folder. `key` is the entry to select in the file. False when there is neither at
    /// the path.
    pub fn go(project: &mut Project, view: u32, path: &str, key: Option<String>) -> Result<bool> {
        let tree = project.parts.get::<FileTree>()?.clone();
        // The path of a folder may end with a slash
        let file = if path.ends_with('/') { None } else { tree.find_file(path).map(|file| file.id) };
        if let Some(id) = file {
            Self::update(project, view, |view| {
                view.picked = vec![id];
                view.show(Some(id), key);
            })?;
            Self::reveal(project, view, id)?;
            return Ok(true);
        }
        let Some(id) = tree.find_folder(path).map(|folder| folder.id) else { return Ok(false) };
        Self::update(project, view, |view| view.folder = Some(id))?;
        Self::reveal(project, view, id)?;
        Ok(true)
    }
}

/// Follows a link, which is what comes after `file/`: `select/<path>`, whose own slashes split it.
pub fn navigate(project: &mut Project, command: &[&str]) -> Result<()> {
    let ["select", parts @ ..] = command else {
        return Err(AppError::unsupported(format!("There is no \"file/{}\"", command.join("/"))));
    };
    let parts: Vec<_> = parts.iter().copied().filter(|part| !part.is_empty()).collect();
    let path = format!("/{}", parts.join("/"));
    let active = project.parts.get::<FileViews>()?.active();
    if !FileViews::go(project, active, &path, None)? {
        let words = project.shared.get::<Localization>();
        tracing::info!("{}", words.format("FILE_Command_Select_Not_Found", &[&path]));
    }
    Ok(())
}

/// What the page shows beside the lists.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct FileViewState {
    /// The path of the selected folder.
    pub folder: Option<String>,
    /// How many files are selected.
    pub picked: usize,
    pub file: Option<ShownFile>,
    pub reveal: Option<Reveal>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ShownFile {
    pub id: u32,
    pub path: String,
    /// `c2010.chrbnd`
    pub name: String,
    /// `c2010`
    pub stem: String,
    pub origin: crate::tree::Origin,
    pub bookmarked: bool,
    /// The editor that can show it, if the project has that.
    pub opens: Option<crate::actions::Opens>,
    /// Null while `file/view/read` has to be run for the view.
    pub read: Option<ReadFile>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ReadFile {
    #[serde(flatten)]
    pub details: Details,
    /// Whether there are entries, so that the page has a list of them.
    pub has_entries: bool,
    pub has_textures: bool,
    pub picked_entries: usize,
    /// The key of the shown entry.
    pub entry: Option<String>,
    /// The name of the shown texture.
    pub texture: Option<String>,
    /// Another one when something else is to be previewed.
    pub preview: String,
}

fn state(project: &Project, view: u32) -> Result<FileViewState> {
    let tree = project.parts.get::<FileTree>()?;
    let view = project.parts.get::<FileViews>()?.get(view)?;
    let file = view.file.and_then(|id| tree.file(id)).map(|file| -> Result<_> {
        let read = view.details().zip(view.contents()).map(|(details, contents)| {
            let entry = view.entry.and_then(|id| contents.entry(id));
            let texture = view.texture.and_then(|id| contents.texture(id));
            ReadFile {
                details: details.clone(),
                has_entries: !contents.entries.is_empty(),
                has_textures: !contents.textures.is_empty(),
                picked_entries: view.picked_entries.len(),
                entry: entry.map(|entry| entry.key.clone()),
                texture: texture.map(|texture| texture.name.clone()),
                preview: format!("{}/{:?}/{:?}", contents.round, view.entry, view.texture),
            }
        });
        Ok(ShownFile {
            id: file.id,
            path: file.entry.path.as_str().to_owned(),
            name: file.name.clone(),
            stem: file.entry.name.clone(),
            origin: tree.origin(file),
            bookmarked: crate::actions::is_bookmarked(project, file.entry.path.as_str()),
            opens: crate::actions::opens(project, &file.entry)?,
            read,
        })
    });
    Ok(FileViewState {
        folder: view.folder.and_then(|id| tree.folder(id)).map(|folder| folder.path.clone()),
        picked: view.picked.len(),
        file: file.transpose()?,
        reveal: view.reveal,
    })
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "OfFileView")]
pub struct OfView {
    pub view: u32,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "ToggleFileRow")]
pub struct Toggle {
    pub view: u32,
    /// A folder, or an entry of the shown file.
    pub id: u32,
    pub open: bool,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "GoToFile")]
pub struct GoTo {
    pub view: u32,
    /// Of a file or a folder.
    pub path: String,
    /// The entry of the file to select.
    pub key: Option<String>,
}

fn toggle(project: &mut Project, Toggle { view, id, open }: Toggle) -> Result<()> {
    let is_folder = project.parts.get::<FileTree>()?.folder(id).is_some();
    FileViews::update(project, view, |view| {
        let rows = if is_folder { &mut view.open } else { &mut view.open_entries };
        if open {
            rows.insert(id);
        } else {
            rows.remove(&id);
        }
    })
}

pub fn register(r: &mut Registry) {
    r.editor(std::sync::Arc::new(crate::editor::FileEditor));
    lists::register(r);
    r.query("file/views", |project, (): ()| Ok(project.parts.get::<FileViews>()?.numbers()));
    r.edit("file/view/open", |project, (): ()| FileViews::open(project));
    r.edit("file/view/close", |project, args: OfView| FileViews::close(project, args.view));
    r.edit("file/view/activate", |project, args: OfView| FileViews::activate(project, args.view));
    r.query("file/view/state", |project, args: OfView| state(project, args.view));
    r.edit("file/view/toggle", toggle);
    r.edit("file/view/go", |project, args: GoTo| FileViews::go(project, args.view, &args.path, args.key));
    r.edit("file/view/reveal", |project, args: OfView| match project.parts.get::<FileViews>()?.get(args.view)?.file {
        Some(file) => FileViews::reveal(project, args.view, file),
        None => Ok(()),
    });
    r.task("file/view/read", |cx: TaskContext, args: OfView| contents::read(&cx, args.view));
    r.task("file/update", |cx: TaskContext, scan: bool| crate::tree::update(&cx, scan));
}
