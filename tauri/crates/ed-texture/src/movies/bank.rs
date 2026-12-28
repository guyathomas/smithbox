//! The movies of a project (`MovieBank.cs`). A movie is a document from when it is opened, and stays open until the editor is
//! unloaded.

use std::collections::HashSet;
use std::sync::Arc;

use sb_containers::DcxType;
use sb_contract::{AppError, DocId, Part, Project, Result, TaskContext, UnsavedFile};
use sb_edit::{DocKey, Edit, PendingFile, SaveFiles, UnsavedRule};
use sb_gfx::Gfx;
use sb_io::SoulsFile;
use sb_project::project_model::{compress_for_save, FileEntry, FileKind, ProjectModel};
use sb_project::vfs::{Source, VfsPath};

use super::config::MovieConfiguration;
use super::images::MovieImages;
use super::injector::IconMovies;
use super::movie::Movie;
use crate::bank::{text_of, Reader, SavedWithTextures, EDITOR};
use crate::edit::TextureViews;

/// The movies that were opened, there as long as the editor is loaded.
#[derive(Debug)]
pub struct MovieBank {
    /// Another one each time the editor is loaded.
    generation: u32,
    open: Vec<OpenMovie>,
    /// The keys of the movies that the project's folder has.
    own: HashSet<String>,
    /// Movies successfully saved during this editor session. A check never consumes them.
    pub(super) saved: HashSet<String>,
}

impl Part for MovieBank {}

#[derive(Debug, Clone)]
pub struct OpenMovie {
    pub doc: DocId,
    pub entry: FileEntry,
    pub movie: Arc<Movie>,
    compression: DcxType,
}

impl MovieBank {
    pub fn movies(&self) -> &[OpenMovie] {
        &self.open
    }

    pub fn movie(&self, doc: DocId) -> Result<&OpenMovie> {
        self.open.iter().find(|movie| movie.doc == doc).ok_or_else(closed)
    }

    /// `None` when it isn't open.
    pub fn find(&self, path: &VfsPath) -> Option<&OpenMovie> {
        self.open.iter().find(|movie| movie.entry.path == *path)
    }

    /// Whether the project's folder has the movie.
    pub fn is_project_file(&self, path: &VfsPath) -> bool {
        self.own.contains(path.key())
    }

    /// Only actions call this.
    pub(super) fn movie_mut(&mut self, doc: DocId) -> Result<&mut Movie> {
        let movie = self.open.iter_mut().find(|movie| movie.doc == doc).ok_or_else(closed)?;
        Ok(Arc::make_mut(&mut movie.movie))
    }
}

/// All movies of the project and the game, open or not.
pub fn movies(project: &Project) -> Result<&[FileEntry]> {
    Ok(project.parts.get::<ProjectModel>()?.locator.list(FileKind::Movies))
}

fn closed() -> AppError {
    AppError::not_found("The movie isn't open any more")
}

/// Opens a movie, unless it is open already.
pub fn open(cx: &TaskContext, path: &VfsPath) -> Result<DocId> {
    loop {
        let (reader, entry, generation) = match cx.read(|project| {
            let bank = project.parts.get::<MovieBank>()?;
            if let Some(movie) = bank.find(path) {
                return Ok(Err(movie.doc));
            }
            let reader = Reader::new(project)?;
            let entry = movies(project)?.iter().find(|entry| entry.path == *path).cloned();
            let missing = || AppError::not_found(reader.words.format("TEXVIEW_Movie_Log_Not_Found", &[&path.as_str()]));
            Ok(Ok((entry.ok_or_else(missing)?, bank.generation)).map(|(entry, generation)| (reader, entry, generation)))
        })? {
            Ok(read) => read,
            Err(doc) => return Ok(doc),
        };
        let (movie, compression) = read_file(&reader, path)?;
        if let Some(doc) = add(cx, entry, movie, compression, generation)? {
            return Ok(doc);
        }
        cx.check()?;
    }
}

/// Opens the movie that a view shows.
pub fn read(cx: &TaskContext, view: u32) -> Result<()> {
    let path = cx.read(|project| Ok(project.parts.get::<TextureViews>()?.get(view)?.movie().cloned()))?;
    let Some(path) = path else { return Ok(()) };
    open(cx, &path)?;
    cx.edit(|project| {
        TextureViews::movie_opened(project, &path);
        Ok(())
    })
}

/// Reads a movie. An error is for the user.
fn read_file(reader: &Reader, path: &VfsPath) -> Result<(Gfx, DcxType)> {
    let shown = path.as_str();
    let data = reader.files.fs().try_read(path)?;
    let missing = || AppError::not_found(reader.words.format("TEXVIEW_Movie_Log_Not_Found", &[&shown]));
    parse(reader, path, &data.ok_or_else(missing)?)
}

pub(super) fn parse(reader: &Reader, path: &VfsPath, data: &[u8]) -> Result<(Gfx, DcxType)> {
    let shown = path.as_str();
    let (movie, compression) = sb_containers::read_file_with::<Gfx>(data, &reader.options).map_err(|error| {
        let message = reader.words.format("TEXVIEW_Movie_Log_Read_Failed", &[&shown]);
        AppError { message, ..AppError::from(error).clone().with_details(shown) }
    })?;
    if !movie.typed_fallbacks.is_empty() {
        let count = movie.typed_fallbacks.len();
        tracing::info!("{}", reader.words.format("TEXVIEW_Movie_Log_Raw_Tags", &[&shown, &count]));
    }
    Ok((movie, compression))
}

/// The document of a movie that was read, or of the one that was opened meanwhile. `None` when the editor was loaded again: what
/// was read can be older than what was saved since.
pub(super) fn add(
    cx: &TaskContext,
    entry: FileEntry,
    movie: Gfx,
    compression: DcxType,
    generation: u32,
) -> Result<Option<DocId>> {
    let movie = Arc::new(Movie::new(movie));
    cx.edit(|project| {
        let bank = project.parts.get::<MovieBank>()?;
        if let Some(movie) = bank.find(&entry.path) {
            return Ok(Some(movie.doc));
        }
        if bank.generation != generation {
            return Ok(None);
        }
        let doc = project.open_doc(DocKey::new(EDITOR, entry.path.as_str()), UnsavedRule::Differs)?;
        project.parts.get_mut::<MovieBank>()?.open.push(OpenMovie { doc, entry, movie, compression });
        Ok(Some(doc))
    })
}

pub(super) fn generation(project: &Project) -> Result<u32> {
    Ok(project.parts.get::<MovieBank>()?.generation)
}

/// Loads, saves and unloads the movies with the textures.
pub(super) struct Movies;

impl SavedWithTextures for Movies {
    /// Finds out which movies the project has. None is read.
    fn load(&self, cx: &TaskContext) -> Result<()> {
        let (reader, paths) = cx.read(|project| {
            let paths: Vec<_> = movies(project)?.iter().map(|entry| entry.path.clone()).collect();
            Ok((Reader::new(project)?, paths))
        })?;
        let is_own = |path: &&VfsPath| matches!(reader.files.fs().source(path), Some(Source::Project(_)));
        let own = paths.iter().filter(is_own).map(|path| path.key().to_owned()).collect();
        let config = MovieConfiguration::read(&reader);
        cx.edit(|project| {
            // Unloaded meanwhile
            if !project.parts.contains::<TextureViews>() {
                return Ok(());
            }
            self.unload(project);
            let generation = project.new_id();
            project.parts.insert(MovieBank { generation, open: Vec::new(), own, saved: HashSet::new() });
            project.parts.insert(config);
            project.parts.insert(MovieImages::default());
            project.parts.insert(IconMovies::default());
            // Now they can show movies
            TextureViews::refresh(project);
            Ok(())
        })
    }

    fn unload(&self, project: &mut Project) {
        let bank = project.parts.get::<MovieBank>();
        let docs: Vec<_> = bank.into_iter().flat_map(MovieBank::movies).map(|movie| movie.doc).collect();
        for doc in docs {
            if let Err(error) = project.close_doc(doc) {
                tracing::error!("The movie wasn't closed: {error}");
            }
        }
        project.parts.remove::<MovieBank>();
        project.parts.remove::<MovieConfiguration>();
        project.parts.remove::<MovieImages>();
        project.parts.remove::<IconMovies>();
    }

    fn unsaved(&self, project: &Project) -> Vec<UnsavedFile> {
        let file = |movie: &OpenMovie| UnsavedFile {
            editor: EDITOR.to_owned(),
            name: movie.entry.path.as_str().to_owned(),
            doc: Some(movie.doc),
        };
        unsaved(project).map(file).collect()
    }

    fn pending_files(&self, project: &Project) -> Result<Vec<PendingFile>> {
        unsaved(project).map(|movie| pending_file(project, movie)).collect()
    }

    fn mark_unsaved(&self, project: &mut Project) {
        let bank = project.parts.get::<MovieBank>();
        let docs: Vec<_> = bank.into_iter().flat_map(MovieBank::movies).map(|movie| movie.doc).collect();
        docs.into_iter().for_each(|doc| project.mark_unsaved(doc));
    }
}

fn unsaved(project: &Project) -> impl Iterator<Item = &OpenMovie> {
    let movies = project.parts.get::<MovieBank>().into_iter().flat_map(MovieBank::movies);
    movies.filter(|movie| project.documents().is_unsaved(movie.doc))
}

fn pending_file(project: &Project, open: &OpenMovie) -> Result<PendingFile> {
    let words = Reader::new(project)?.words;
    let OpenMovie { doc, entry, movie, compression } = open.clone();
    let path = entry.path.clone();
    let saved = path.clone();
    let write = move |files: &SaveFiles| {
        let build = || compress_for_save(movie.to_gfx().to_bytes()?, compression, &text_of(words.clone()));
        let result = build().and_then(|built| files.write(&path, &built));
        result.map_err(|error| {
            let message = words.format("TEXVIEW_Movie_Log_Save_Failed", &[&path.as_str()]);
            AppError { message, ..error.clone().with_details(error.message) }
        })
    };
    Ok(PendingFile::new(saved.as_str(), vec![doc], vec![saved.clone()], write).on_saved(move |project| {
        if let Ok(bank) = project.parts.get_mut::<MovieBank>() {
            bank.own.insert(saved.key().to_owned());
            if bank.find(&saved).is_some_and(|open| open.doc == doc) {
                bank.saved.insert(saved.key().to_owned());
            }
        }
    }))
}
