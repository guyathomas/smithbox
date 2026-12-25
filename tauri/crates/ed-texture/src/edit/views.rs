use sb_contract::event::{ViewChange, ViewChanged};
use sb_contract::{AppError, DocId, Event, Project, Result, TaskContext};
use sb_edit::Edit;
use sb_project::vfs::VfsPath;

use super::history;
use super::names::{same_name, split_name};
use crate::bank::{container_named, open, Container, TextureBank, EDITOR};

/// The open views and which of them links use (`TexViewHandler.cs`, `TexViewSelection.cs`).
#[derive(Debug, Clone)]
pub struct TextureViews {
    /// A closed one leaves a gap, which the next new one takes.
    views: Vec<Option<TextureView>>,
    active: u32,
}

impl sb_contract::Part for TextureViews {}

/// What a view shows. The container may still have to be opened, which [`read`] does.
#[derive(Debug, Clone, Default)]
pub struct TextureView {
    container: Option<VfsPath>,
    tpf: Option<u32>,
    texture: Option<u32>,
    /// What to select once the container is open. Without it that is the first TPF with its first texture.
    wanted: Option<Wanted>,
    /// Nothing was selected since the container was.
    is_new: bool,
    /// The movie that is shown while `shows_movies`. It may still have to be opened.
    movie: Option<VfsPath>,
    /// The view shows a movie, and not a texture. Selecting a texture or a container ends that.
    shows_movies: bool,
}

/// What a link asks for.
#[derive(Debug, Clone)]
struct Wanted {
    /// The name of the container, which that of its TPF often is too.
    file: String,
    texture: String,
}

/// What an edit was about, for the view it was made in.
#[derive(Debug, Clone, Copy)]
pub(super) enum Focus {
    Texture {
        tpf: u32,
        texture: u32,
    },
    /// The texture at this index is gone.
    Beside {
        tpf: u32,
        index: usize,
    },
    /// A TPF of the container, or `None` when one is gone.
    Tpf(DocId, Option<u32>),
}

impl TextureView {
    /// The path of the container, which needn't be open.
    pub fn container(&self) -> Option<&VfsPath> {
        self.container.as_ref()
    }

    pub fn tpf(&self) -> Option<u32> {
        self.tpf
    }

    pub fn texture(&self) -> Option<u32> {
        self.texture
    }

    /// The path of the movie, which needn't be open. It stays while the view shows textures.
    pub fn movie(&self) -> Option<&VfsPath> {
        self.movie.as_ref()
    }

    pub fn shows_movies(&self) -> bool {
        self.shows_movies
    }

    fn select_container(&mut self, path: VfsPath, wanted: Option<Wanted>) {
        let movie = self.movie.take();
        *self = Self { container: Some(path), wanted, is_new: true, movie, ..Self::default() };
    }

    /// Of an open container, without another selection since it was selected.
    fn resolve(&mut self, container: &Container) {
        if !std::mem::take(&mut self.is_new) {
            return;
        }
        let mut tpfs = container.tpfs();
        let first = |tpf: &crate::bank::TpfContent| tpf.ids().first().copied();
        let Some(wanted) = self.wanted.take() else {
            let selected = tpfs.next().map(|(file, tpf)| (file.id, first(tpf)));
            (self.tpf, self.texture) = (selected.map(|(tpf, _)| tpf), selected.and_then(|(_, texture)| texture));
            return;
        };
        // C# only looks for one that is named like the container, or the only one. Others are found by the texture here
        let texture_in = |tpf: &crate::bank::TpfContent| {
            let exact = tpf.textures().find(|(_, texture)| texture.name == wanted.texture);
            let found = exact.or_else(|| tpf.textures().find(|(_, texture)| same_name(&texture.name, &wanted.texture)));
            found.map(|(id, _)| id)
        };
        let is_named = |name: &str| *name == *wanted.file || same_name(split_name(name).1, &wanted.file);
        let all: Vec<_> = tpfs.collect();
        let named = all.iter().find(|(file, _)| is_named(&file.name));
        let with_it = || all.iter().find(|(_, tpf)| texture_in(tpf).is_some());
        let found = named.filter(|(_, tpf)| texture_in(tpf).is_some()).or_else(with_it).or(named);
        if let Some((file, tpf)) = found.or_else(|| all.first().filter(|_| all.len() == 1)) {
            self.tpf = Some(file.id);
            self.texture = texture_in(tpf);
        }
    }

    /// `None` selects no texture.
    fn select(&mut self, tpf: u32, texture: Option<u32>) {
        (self.tpf, self.texture, self.is_new, self.shows_movies) = (Some(tpf), texture, false, false);
    }
}

impl Default for TextureViews {
    /// One view, which shows nothing.
    fn default() -> Self {
        Self { views: vec![Some(TextureView::default())], active: 0 }
    }
}

impl TextureViews {
    /// `NotFound` when it is closed.
    pub fn get(&self, view: u32) -> Result<&TextureView> {
        self.views.get(view as usize).and_then(Option::as_ref).ok_or_else(closed)
    }

    /// The numbers of the open views.
    pub fn open_views(&self) -> impl Iterator<Item = (u32, &TextureView)> {
        (0..).zip(&self.views).filter_map(|(number, view)| Some((number, view.as_ref()?)))
    }

    /// The one that links use.
    pub fn active(&self) -> u32 {
        self.active
    }

    /// Changes a view and tells the page what is different.
    fn update(project: &mut Project, view: u32, change: impl FnOnce(&mut TextureView)) -> Result<()> {
        let views = project.parts.get_mut::<Self>()?;
        let shown = views.views.get_mut(view as usize).and_then(Option::as_mut).ok_or_else(closed)?;
        let old = shown.clone();
        change(shown);
        let is_other =
            old.container != shown.container || (&old.movie, old.shows_movies) != (&shown.movie, shown.shows_movies);
        let has_moved = (old.tpf, old.texture) != (shown.tpf, shown.texture);
        if is_other {
            emit(project, view, ViewChange::Active);
        }
        if has_moved {
            emit(project, view, ViewChange::Selection);
        }
        Ok(())
    }

    /// Shows a container. When it isn't open, run [`read`] for the view.
    pub fn select_container(project: &mut Project, view: u32, path: VfsPath) -> Result<()> {
        Self::show(project, view, path, None)
    }

    /// Shows a movie. When it isn't open, run `texture/movie/read` for the view.
    pub fn select_movie(project: &mut Project, view: u32, path: VfsPath) -> Result<()> {
        if !crate::movies::bank::movies(project)?.iter().any(|entry| entry.path == path) {
            return Err(AppError::not_found("It isn't one of the movies"));
        }
        Self::update(project, view, |view| (view.movie, view.shows_movies) = (Some(path), true))
    }

    /// Shows the movies, or the textures again.
    pub fn show_movies(project: &mut Project, view: u32, movies: bool) -> Result<()> {
        if movies && crate::movies::bank::movies(project)?.is_empty() {
            return Err(AppError::refused("The game has no Scaleform movies"));
        }
        Self::update(project, view, |view| view.shows_movies = movies)
    }

    /// Tells all views that what they show can look different.
    pub(crate) fn refresh(project: &Project) {
        let Ok(views) = project.parts.get::<Self>() else { return };
        for (number, _) in views.open_views() {
            emit(project, number, ViewChange::Active);
        }
    }

    /// Tells the views of a movie that it is open now.
    pub(crate) fn movie_opened(project: &Project, path: &VfsPath) {
        let Ok(views) = project.parts.get::<Self>() else { return };
        for (number, _) in views.open_views().filter(|(_, view)| view.movie() == Some(path)) {
            emit(project, number, ViewChange::Active);
        }
    }

    fn show(project: &mut Project, view: u32, path: VfsPath, wanted: Option<Wanted>) -> Result<()> {
        if !crate::bank::containers(project)?.any(|entry| entry.path == path) {
            return Err(AppError::not_found("It isn't one of the texture containers"));
        }
        let container = project.parts.get::<TextureBank>()?.find(&path).cloned();
        Self::update(project, view, |view| {
            view.select_container(path, wanted);
            if let Some(container) = &container {
                view.resolve(container);
            }
        })
    }

    /// Shows a TPF with its first texture, of whatever container it is in.
    pub fn select_tpf(project: &mut Project, view: u32, tpf: u32) -> Result<()> {
        let (container, _, content) = project.parts.get::<TextureBank>()?.tpf(tpf)?;
        let (path, texture) = (container.entry.path.clone(), content.ids().first().copied());
        Self::update(project, view, |view| {
            view.container = Some(path);
            view.select(tpf, texture);
        })
    }

    /// Shows a texture, of whatever container it is in.
    pub fn select_texture(project: &mut Project, view: u32, texture: u32) -> Result<()> {
        let found = project.parts.get::<TextureBank>()?.texture(texture)?;
        let (path, tpf) = (found.container.entry.path.clone(), found.file.id);
        Self::update(project, view, |view| {
            view.container = Some(path);
            view.select(tpf, Some(texture));
        })
    }

    /// The new view is the active one.
    pub fn open(project: &mut Project) -> Result<u32> {
        let views = project.parts.get_mut::<Self>()?;
        let free = views.views.iter().position(Option::is_none).unwrap_or(views.views.len());
        if free == views.views.len() {
            views.views.push(None);
        }
        views.views[free] = Some(TextureView::default());
        views.active = free as u32;
        emit(project, free as u32, ViewChange::Opened);
        Ok(free as u32)
    }

    /// The last one can't be closed. What was done in the view can't be undone any more.
    pub fn close(project: &mut Project, view: u32) -> Result<()> {
        let views = project.parts.get_mut::<Self>()?;
        views.get(view)?;
        if views.open_views().count() < 2 {
            return Err(AppError::refused("The last view stays open"));
        }
        views.views[view as usize] = None;
        if views.active == view {
            views.active = views.open_views().last().map_or(0, |(number, _)| number);
        }
        project.forget(history(view))?;
        emit(project, view, ViewChange::Closed);
        Ok(())
    }

    pub fn activate(project: &mut Project, view: u32) -> Result<()> {
        let views = project.parts.get_mut::<Self>()?;
        views.get(view)?;
        views.active = view;
        Ok(())
    }

    /// Selects what an edit was about, if the view still shows its TPF or container, as C# does.
    pub(super) fn follow(project: &mut Project, view: u32, focus: Focus) {
        let (Ok(bank), Ok(views)) = (project.parts.get::<TextureBank>(), project.parts.get::<Self>()) else { return };
        let Ok(shown) = views.get(view) else { return };
        let selection = match focus {
            Focus::Texture { tpf, texture } if shown.tpf == Some(tpf) => {
                Some((shown.tpf, bank.texture(texture).is_ok().then_some(texture)))
            }
            Focus::Beside { tpf, index } if shown.tpf == Some(tpf) => {
                let ids = bank.tpf(tpf).map(|(_, _, content)| content.ids()).unwrap_or_default();
                Some((shown.tpf, ids.get(index).or(ids.last()).copied()))
            }
            Focus::Tpf(doc, tpf) if bank.container(doc).is_ok_and(|of| Some(&of.entry.path) == shown.container()) => {
                let content = tpf.and_then(|tpf| bank.tpf(tpf).ok());
                Some((tpf.filter(|_| content.is_some()), content.and_then(|(_, _, tpf)| tpf.ids().first().copied())))
            }
            _ => None,
        };
        let Some((tpf, texture)) = selection else { return };
        // It was open above
        let _ = Self::update(project, view, |view| (view.tpf, view.texture, view.is_new) = (tpf, texture, false));
    }

    /// What was removed can't stay selected, whatever view has it.
    pub(super) fn revalidate(project: &mut Project) {
        let (Ok(bank), Ok(views)) = (project.parts.get::<TextureBank>(), project.parts.get::<Self>()) else { return };
        let check = |(number, view): (u32, &TextureView)| {
            let tpf = view.tpf.filter(|tpf| bank.tpf(*tpf).is_ok());
            let texture = view.texture.filter(|texture| bank.texture(*texture).is_ok());
            ((tpf, texture) != (view.tpf, view.texture)).then_some((number, tpf, texture))
        };
        let changed: Vec<_> = views.open_views().filter_map(check).collect();
        for (number, tpf, texture) in changed {
            let _ = Self::update(project, number, |view| (view.tpf, view.texture) = (tpf, texture));
        }
    }

    /// Something about a container is known now that the views of it show.
    pub(crate) fn changed(project: &Project, path: &VfsPath, change: ViewChange) {
        let Ok(views) = project.parts.get::<Self>() else { return };
        for (number, _) in views.open_views().filter(|(_, view)| view.container() == Some(path)) {
            emit(project, number, change);
        }
    }

    pub(crate) fn announce(project: &Project) {
        let Ok(views) = project.parts.get::<Self>() else { return };
        for (number, _) in views.open_views() {
            emit(project, number, ViewChange::Active);
        }
    }
}

/// Opens the container that a view shows, and selects what a link asked for, or else the first texture.
pub fn read(cx: &TaskContext, view: u32) -> Result<()> {
    let path = cx.read(|project| Ok(project.parts.get::<TextureViews>()?.get(view)?.container.clone()))?;
    let Some(path) = path else { return Ok(()) };
    let doc = open(cx, &path)?;
    cx.edit(|project| {
        let container = project.parts.get::<TextureBank>()?.container(doc)?.clone();
        // Unless another one was selected meanwhile
        TextureViews::update(project, view, |view| {
            if view.container.as_ref() == Some(&path) {
                view.resolve(&container);
            }
        })?;
        // Also for other views of it, and one without textures selects nothing
        TextureViews::changed(project, &path, ViewChange::Active);
        Ok(())
    })
}

/// Follows a link, which is what comes after `texture/` (`TexCommandQueue.cs`): `view/<container>/<texture>` shows a texture in
/// the active view. The container is found by the name of its file. When it isn't open, the page runs [`read`] as it does for
/// any other. Nothing happens when there is no such container.
pub fn navigate(project: &mut Project, command: &[&str]) -> Result<()> {
    let ["view", file, texture, ..] = command else {
        return Err(AppError::unsupported(format!("There is no \"texture/{}\"", command.join("/"))));
    };
    let view = project.parts.get::<TextureViews>()?.active();
    let Some(path) = container_named(project, file)?.map(|entry| entry.path.clone()) else { return Ok(()) };
    let wanted = Wanted { file: (*file).to_owned(), texture: (*texture).to_owned() };
    TextureViews::show(project, view, path, Some(wanted))
}

/// Selects a texture or a TPF in a view.
pub fn reveal(project: &mut Project, view: u32, objects: &[u32]) {
    for object in objects {
        let is_shown = TextureViews::select_texture(project, view, *object).is_ok()
            || TextureViews::select_tpf(project, view, *object).is_ok();
        if is_shown {
            return;
        }
    }
}

fn closed() -> AppError {
    AppError::not_found("The view is closed")
}

pub(crate) fn emit(project: &Project, view: u32, change: ViewChange) {
    let (editor, project_id) = (EDITOR.to_owned(), project.id);
    project.emit(Event::ViewChanged(ViewChanged { project: project_id, editor, view, change }));
}
