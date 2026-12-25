use std::sync::Arc;

use sb_contract::list::{ListContent, ListSelection};
use sb_contract::{Changes, DocId, ListRow, ListSource, Project, Registry, Result, TaskContext};
use sb_core::filter::{Candidate, Filter};
use sb_edit::Edit;
use sb_project::project_model::{FileEntry, ProjectModel};
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use ts_rs::TS;

use super::bank::{movies, read, MovieBank};
use super::config::{MovieConfiguration, Substitute};
use super::details::{instance, scene, InstanceOf, SceneOf};
use super::edit::{edit, EditMovie};
use super::images::{Finder, ImageInfo, MovieImages};
use super::injector::{add_icon, scan, state, AddItemIcon};
use crate::bank::VanillaTextures;
use crate::edit::{history, OfView, TextureViews};
use crate::icons::files::SheetFiles;
use crate::lists::{args, flag, one, view, FileIds};

pub fn register(r: &mut Registry) {
    r.list("texture/movies", Arc::new(Movies));
    r.query("texture/movies/any", |project, (): ()| Ok(!movies(project)?.is_empty()));
    r.query("texture/movie/state", shown);
    r.edit("texture/movie/mode", |project, args: MovieMode| TextureViews::show_movies(project, args.view, args.movies));
    r.task("texture/movie/read", |cx, args: OfView| read(&cx, args.view));
    r.query("texture/movie/scene", |project, args: SceneOf| scene(project, &args));
    r.query("texture/movie/instance", |project, args: InstanceOf| instance(project, &args));
    r.edit("texture/movie/edit", run);

    // It can be another one after each change of a document and each `view-changed`
    r.query("texture/movie/images/version", |project, (): ()| MovieImages::version(project));
    r.edit("texture/movie/images/reload", |project, (): ()| {
        project.parts.get_mut::<SheetFiles>()?.forget();
        TextureViews::refresh(project);
        Ok(())
    });
    r.task("texture/movie/images", infos);
    r.task("texture/movie/images/names", |cx, (): ()| Finder::new(&cx)?.names(&cx));
    r.task("texture/movie/image/pixels", |cx, args: MovieImageName| Finder::new(&cx)?.pixels(&cx, &args.name));

    r.query("texture/movie/substitutes", |project, (): ()| {
        let config = project.parts.get::<MovieConfiguration>()?;
        let folder = &project.parts.get::<ProjectModel>()?.descriptor.project_path;
        Ok(Substitutes {
            path: std::path::Path::new(folder).join(super::config::FILE).display().to_string(),
            entries: config.entries().to_vec(),
        })
    });
    r.edit("texture/movie/substitutes/set", |project, args: Substitute| {
        MovieConfiguration::set(project, &args.placeholder, &args.substitute)
    });
    r.edit("texture/movie/substitutes/remove", |project, args: Placeholder| {
        MovieConfiguration::remove(project, &args.placeholder)
    });

    r.task("texture/item-icon/scan", |cx, (): ()| scan(&cx));
    r.query("texture/item-icon/state", |project, args: ItemIcon| state(project, args.id));
    r.task("texture/item-icon/add", |cx, args: AddItemIcon| add_icon(&cx, &args));
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub struct MovieMode {
    pub view: u32,
    /// The view shows a movie, and not a texture.
    pub movies: bool,
}

/// What a view shows of the movies. It changes with every `view-changed` of the view.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct MovieState {
    /// The view shows a movie, and not a texture.
    pub movies: bool,
    /// The path of the movie, which it also has while it shows textures.
    pub path: Option<String>,
    /// Null when the movie isn't open: `texture/movie/read` opens it.
    pub doc: Option<DocId>,
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct MovieImageNames {
    pub names: Vec<String>,
    /// Without the user's substitutes.
    pub exact: bool,
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct MovieImageName {
    pub name: String,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "MoviePlaceholder")]
pub struct Placeholder {
    pub placeholder: String,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub struct ItemIcon {
    pub id: i32,
}

/// The images that the user wants to see in place of others.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "MovieSubstitutes")]
pub struct Substitutes {
    /// The file they are kept in.
    pub path: String,
    pub entries: Vec<Substitute>,
}

fn shown(project: &Project, args: OfView) -> Result<MovieState> {
    let view = view(project, args.view)?;
    let bank = project.parts.get::<MovieBank>()?;
    let doc = view.movie().and_then(|path| bank.find(path)).map(|movie| movie.doc);
    let path = view.movie().map(|path| path.as_str().to_owned());
    Ok(MovieState { movies: view.shows_movies(), path, doc })
}

fn run(project: &mut Project, args: EditMovie) -> Result<Option<Changes>> {
    project.parts.get::<TextureViews>()?.get(args.view)?;
    project.take_back()?;
    let action = edit(project, &args)?;
    action.map(|action| project.execute(history(args.view), Box::new(action))).transpose()
}

/// Null for each one that isn't found.
fn infos(cx: TaskContext, args: MovieImageNames) -> Result<Vec<Option<ImageInfo>>> {
    Finder::new(&cx)?.infos(&cx, &args.names, args.exact)
}

/// `texture/movies`: all movies. Cells: the path, and `1` or nothing for one that isn't saved and one that is in the project.
struct Movies;

#[derive(Deserialize)]
struct Search {
    view: u32,
    #[serde(default)]
    text: String,
    #[serde(default)]
    exact: bool,
}

impl ListSource for Movies {
    fn build(&self, project: &Project, of: &Json) -> Result<ListContent> {
        let Search { text, exact, .. } = args(of)?;
        let files = &project.parts.get::<ProjectModel>()?.files;
        let filter = Filter::parse(&text, exact);
        let is_shown = |entry: &&FileEntry| {
            let status = || VanillaTextures::container_status(files, &entry.path);
            filter.is_empty() || filter.matches(&Candidate::new(entry.path.as_str()).split_text().status(&status))
        };
        let mut shown: Vec<_> = movies(project)?.iter().filter(is_shown).collect();
        shown.sort_by(|a, b| a.path.key().cmp(b.path.key()));
        let ids = project.parts.get::<FileIds>()?;
        Ok(ListContent { rows: shown.into_iter().map(|entry| ids.id(project, entry)).collect(), docs: Vec::new() })
    }

    fn rows(&self, project: &Project, of: &Json, ids: &[u32]) -> Result<Vec<ListRow>> {
        let shown = view(project, args::<Search>(of)?.view)?.movie();
        let files = &project.parts.get::<ProjectModel>()?.files;
        let bank = project.parts.get::<MovieBank>()?;
        let known = project.parts.get::<FileIds>()?;
        let row = |id: &u32| {
            let Some(entry) = known.entry(*id) else { return ListRow::gone(*id) };
            let is_unsaved = bank.find(&entry.path).is_some_and(|movie| project.documents().is_unsaved(movie.doc));
            let selected = shown == Some(&entry.path);
            let own = flag(bank.is_project_file(&entry.path));
            let cells = vec![entry.path.as_str().to_owned(), flag(is_unsaved), own];
            let vanilla = VanillaTextures::container_status(files, &entry.path);
            ListRow { vanilla, selected, active: selected, ..ListRow::new(*id, cells) }
        };
        Ok(ids.iter().map(row).collect())
    }

    /// Typing finds the name, not the folder.
    fn text(&self, project: &Project, _: &Json, id: u32) -> Result<String> {
        Ok(project.parts.get::<FileIds>()?.entry(id).map(|entry| entry.name.clone()).unwrap_or_default())
    }

    fn select(&self, project: &mut Project, of: &Json, selection: ListSelection) -> Result<()> {
        let number = args::<Search>(of)?.view;
        let known = project.parts.get::<FileIds>()?;
        let Some(entry) = one(&selection).and_then(|id| known.entry(id)) else { return Ok(()) };
        TextureViews::select_movie(project, number, entry.path.clone())
    }
}
