//! Read-only checks of the graphics parameters identified by GparamReloader.GameNameOf.
//! The payload is the GPARAM itself, including for a file saved inside a binder.
use sb_contract::{AppError, ProjectType, Registry, Result, TaskContext};
use sb_core::game_files::{CheckGameFiles, GameFileCheck, GameFileChecks, GameFileSource};
use sb_edit::Edit;
use sb_io::SoulsFile;
use sb_project::project_model::ProjectModel;

use super::GparamViews;
use crate::gparam_core::{GparamDoc, GparamFiles};

pub(super) fn register(r: &mut Registry) {
    r.task("gparam/reload/check", |cx, args: CheckGameFiles| check(&cx, args));
}

fn check(cx: &TaskContext, args: CheckGameFiles) -> Result<GameFileChecks> {
    let (mut report, files) = cx.read(|project| {
        let game = project.parts.get::<ProjectModel>()?.descriptor.project_type;
        let supported = matches!(
            game,
            ProjectType::DS2
                | ProjectType::DS2S
                | ProjectType::DS3
                | ProjectType::SDT
                | ProjectType::ER
                | ProjectType::AC6
                | ProjectType::NR
        );
        let view = project.parts.get::<GparamViews>()?.get(args.view)?;
        let documents = project.documents();
        let original = args.source == GameFileSource::Vanilla;
        let mut files = Vec::new();
        let mut add = |doc: &GparamDoc| {
            let name = doc.file.name.split('.').next().unwrap_or_default().to_owned();
            let path = doc.file.path.as_str().to_owned();
            let modified = !original && documents.is_unsaved(doc.id);
            let data = if original { doc.vanilla().map(|data| data.as_ref().clone()) } else { Some(doc.to_gparam()) };
            files.push((name, path, modified, data));
        };
        match args.source {
            GameFileSource::Selected | GameFileSource::Vanilla => {
                add(view.shown(project)?.doc.ok_or_else(|| AppError::invalid("Select a GPARAM first"))?);
            }
            GameFileSource::Modified => {
                for doc in project.parts.get::<GparamFiles>()?.docs().filter(|doc| documents.is_unsaved(doc.id)) {
                    cx.check()?;
                    add(doc);
                }
            }
            GameFileSource::Container => return Err(AppError::invalid("Choose a GPARAM or all unsaved files")),
        }
        Ok((GameFileChecks::new(game, supported), files))
    })?;
    for (name, path, modified, data) in files {
        cx.check()?;
        let size = data
            .ok_or_else(|| AppError::not_found("No matching game GPARAM is loaded"))
            .and_then(|file| Ok(file.to_bytes()?.len()));
        report.files.push(GameFileCheck::new(name, path, modified, size));
    }
    Ok(report)
}
