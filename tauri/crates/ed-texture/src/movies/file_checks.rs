//! ScaleformReloaderTool only takes paths. Check the project's saved GFX, never an
//! unsaved conversion or a similarly named copy from the game.
use sb_contract::{AppError, ProjectType, Registry, Result, TaskContext};
use sb_core::game_files::{GameFileCheck, GameFileChecks};
use sb_edit::Edit;
use sb_project::project_model::ProjectModel;
use serde::Deserialize;
use ts_rs::TS;

use super::bank::{parse, MovieBank};
use crate::bank::Reader;
use crate::edit::TextureViews;

pub(super) fn register(r: &mut Registry) {
    r.task("texture/reload/check", |cx, args: CheckMovies| check(&cx, args));
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
enum MovieSource {
    Selected,
    Saved,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
struct CheckMovies {
    view: u32,
    source: MovieSource,
}

fn check(cx: &TaskContext, args: CheckMovies) -> Result<GameFileChecks> {
    let (mut report, reader, paths) = cx.read(|project| {
        let game = project.parts.get::<ProjectModel>()?.descriptor.project_type;
        let supported = matches!(game, ProjectType::ER | ProjectType::AC6);
        let bank = project.parts.get::<MovieBank>()?;
        let view = project.parts.get::<TextureViews>()?.get(args.view)?;
        let docs = project.documents();
        let paths = match args.source {
            MovieSource::Selected => {
                let open = view
                    .movie()
                    .filter(|_| view.shows_movies())
                    .and_then(|path| bank.find(path))
                    .ok_or_else(|| AppError::invalid("Open a Scaleform movie first"))?;
                let path = &open.entry.path;
                if docs.is_unsaved(open.doc) {
                    return Err(AppError::invalid("Save the changes to this movie first"));
                }
                if !bank.is_project_file(path) {
                    return Err(AppError::invalid("The movie must be saved in the project"));
                }
                vec![(path.clone(), false)]
            }
            MovieSource::Saved => bank
                .movies()
                .iter()
                .filter(|movie| bank.saved.contains(movie.entry.path.key()))
                .map(|movie| (movie.entry.path.clone(), docs.is_unsaved(movie.doc)))
                .collect(),
        };
        Ok((GameFileChecks::new(game, supported), Reader::new(project)?, paths))
    })?;
    for (path, modified) in paths {
        cx.check()?;
        let size = reader.files.project().read(&path).and_then(|bytes| {
            parse(&reader, &path, &bytes)?;
            Ok(bytes.len())
        });
        report.files.push(GameFileCheck::new(path.file_name().to_owned(), path.as_str().to_owned(), modified, size));
    }
    Ok(report)
}
