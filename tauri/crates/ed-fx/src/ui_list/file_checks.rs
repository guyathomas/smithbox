//! FxReloaderTool's editor sources. Keep versions and their binders distinct even if
//! two edited effects have the same game ID.
use sb_contract::{AppError, ProjectType, Registry, Result, TaskContext};
use sb_core::game_files::{CheckGameFiles, GameFileCheck, GameFileChecks, GameFileSource};
use sb_project::project_model::ProjectModel;

use super::{is_unsaved, FxBank, FxEntry, FxViews};

pub(super) fn register(r: &mut Registry) {
    r.task("fx/reload/check", |cx, args: CheckGameFiles| check(&cx, args));
}

fn check(cx: &TaskContext, args: CheckGameFiles) -> Result<GameFileChecks> {
    let (mut report, files) = cx.read(|project| {
        let game = project.parts.get::<ProjectModel>()?.descriptor.project_type;
        let supported =
            matches!(game, ProjectType::DS3 | ProjectType::SDT | ProjectType::ER | ProjectType::AC6 | ProjectType::NR);
        let bank = project.parts.get::<FxBank>()?;
        let selected = FxViews::shown(project, args.view)?;
        let mut files = Vec::new();
        let original = args.source == GameFileSource::Vanilla;
        let mut add = |entry: &FxEntry| {
            let id = entry.effect_id();
            let name = match entry.alias() {
                "" => id.to_string(),
                alias => format!("{id}  {alias}"),
            };
            let path = entry.binders().iter().map(|binder| binder.path().as_str()).collect::<Vec<_>>().join(", ");
            let source = if original {
                bank.vanilla_source(entry.id())
                    .and_then(|file| file.ok_or_else(|| AppError::not_found("No matching game effect")))
            } else {
                bank.source(entry.id())
            };
            files.push((name, path, !original && is_unsaved(project, entry), source));
        };
        match args.source {
            GameFileSource::Selected | GameFileSource::Vanilla => {
                add(selected.ok_or_else(|| AppError::invalid("Select an effect first"))?);
            }
            GameFileSource::Modified => {
                for entry in bank.all().filter(|entry| entry.effect().is_some() && is_unsaved(project, entry)) {
                    cx.check()?;
                    add(entry);
                }
            }
            GameFileSource::Container => return Err(AppError::invalid("Choose an effect or all unsaved effects")),
        }
        Ok((GameFileChecks::new(game, supported), files))
    })?;
    for (name, path, modified, source) in files {
        cx.check()?;
        let size = source.and_then(|source| Ok(source.read()?.to_bytes()?.len()));
        report.files.push(GameFileCheck::new(name, path, modified, size));
    }
    Ok(report)
}
