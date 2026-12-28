//! MATBIN names and source selection from MatReloadSource. Validation uses the same
//! findings as the editor, then writes each copy outside the project lock.
use std::sync::Arc;

use sb_contract::{AppError, Project, ProjectType, Registry, Result, TaskContext};
use sb_core::game_files::{CheckGameFiles, GameFileCheck, GameFileChecks, GameFileSource};
use sb_project::project_model::ProjectModel;

use super::check_file;
use crate::bank::{Binder, MaterialBank, MaterialFile, VanillaMaterials};
use crate::edit::MaterialViews;
use crate::material::{Material, MaterialSource, Severity};

pub(super) fn register(r: &mut Registry) {
    r.task("material/reload/check", |cx, args: CheckGameFiles| check(&cx, args));
}

/// MatReloader.GameNameOf takes the part before the *first* dot of the filename.
fn name(key: &str) -> &str {
    let file = key.rsplit(['/', '\\']).next().unwrap_or_default();
    file.split('.').next().unwrap_or_default()
}

struct File {
    name: String,
    path: String,
    modified: bool,
    material: Result<Arc<Material>>,
}

fn prepare(project: &Project, binder: &Binder, file: &MaterialFile, original: bool) -> Result<Arc<Material>> {
    if original {
        return project
            .parts
            .get::<VanillaMaterials>()?
            .find(binder, file)
            .cloned()
            .ok_or_else(|| AppError::not_found("No matching game material is loaded"));
    }
    let errors: Vec<_> = check_file(project, binder, file)?
        .into_iter()
        .filter(|problem| problem.severity == Severity::Error)
        .map(|problem| problem.text)
        .collect();
    if !errors.is_empty() {
        return Err(AppError::invalid(errors.join("\n")));
    }
    file.material().cloned().ok_or_else(|| AppError::invalid("The material could not be read"))
}

fn check(cx: &TaskContext, args: CheckGameFiles) -> Result<GameFileChecks> {
    let (mut report, files) = cx.read(|project| {
        let game = project.parts.get::<ProjectModel>()?.descriptor.project_type;
        let supported = matches!(game, ProjectType::ER | ProjectType::NR | ProjectType::AC6);
        let selection = project.parts.get::<MaterialViews>()?.get(args.view)?.selection();
        let bank = project.parts.get::<MaterialBank>()?;
        let mut files = Vec::new();
        let original = args.source == GameFileSource::Vanilla;
        let mut add = |binder: &Binder, file: &MaterialFile| {
            files.push(File {
                name: name(&file.key).to_owned(),
                path: binder.path.as_str().to_owned(),
                modified: !original && file.is_modified(),
                material: prepare(project, binder, file, original),
            });
        };
        match args.source {
            GameFileSource::Selected | GameFileSource::Vanilla => {
                let file = selection.file.ok_or_else(|| AppError::invalid("Select a MATBIN first"))?;
                let (binder, file, _) = bank.material(file)?;
                if binder.source != MaterialSource::Matbin {
                    return Err(AppError::invalid("Select a MATBIN first"));
                }
                add(binder, file);
            }
            GameFileSource::Modified => {
                for binder in bank.binders().iter().filter(|binder| binder.source == MaterialSource::Matbin) {
                    for file in binder.files().iter().filter(|file| file.is_modified()) {
                        cx.check()?;
                        add(binder, file);
                    }
                }
            }
            GameFileSource::Container => return Err(AppError::invalid("Choose a MATBIN or all unsaved materials")),
        }
        Ok((GameFileChecks::new(game, supported), files))
    })?;
    for file in files {
        cx.check()?;
        let size = file.material.and_then(|material| Ok(material.write()?.len()));
        report.files.push(GameFileCheck::new(file.name, file.path, file.modified, size));
    }
    Ok(report)
}

#[test]
fn names_stop_at_the_first_dot_in_the_filename() {
    assert_eq!(name(r"N:\folder.x\m/Wall.v2.matbin"), "Wall");
    assert_eq!(name(r"m\Floor.matbin"), "Floor");
    assert_eq!(name("Skin"), "Skin");
}
