//! The file selection, labels and payloads of FmgReloadSource. Without a running game the
//! modified list is scoped to project language and candidate binders, with no claim of residency.
use sb_contract::{AppError, Project, ProjectType, Registry, Result, TaskContext};
use sb_core::game_files::{CheckGameFiles, GameFileCheck, GameFileChecks, GameFileSource};
use sb_edit::Edit;
use sb_io::SoulsFile;
use sb_project::project_model::ProjectModel;

use crate::text_core::{primary_language_of, Container, FmgDoc, TextBanks};
use crate::ui::TextViews;

pub(super) fn register(r: &mut Registry) {
    r.task("text/reload/check", |cx, args: CheckGameFiles| check(&cx, args));
}

fn candidates(game: ProjectType) -> &'static [&'static str] {
    match game {
        ProjectType::DS3 => &["item_dlc2", "menu_dlc2", "item_dlc1", "menu_dlc1"],
        ProjectType::ER => &["item_dlc02", "menu_dlc02"],
        ProjectType::NR => &["item_dlc01", "menu_dlc01"],
        ProjectType::AC6 => &["item", "menu"],
        _ => &[],
    }
}

struct File {
    name: String,
    path: String,
    modified: bool,
    doc: FmgDoc,
}

impl File {
    fn new(container: &Container, doc: &FmgDoc, modified: bool) -> Self {
        Self {
            name: format!("{} / {} [{}]", container.file.name, doc.name, doc.fmg_id),
            path: container.file.path.as_str().to_owned(),
            modified,
            doc: doc.clone(),
        }
    }

    fn check(self) -> GameFileCheck {
        let size = self.doc.fmg().to_bytes().map(|data| data.len()).map_err(AppError::from);
        let mut file = GameFileCheck::new(self.name, self.path, self.modified, size);
        file.range = self
            .doc
            .entries()
            .iter()
            .map(|entry| (entry.id, entry.id))
            .reduce(|(a, b), (id, _)| (a.min(id), b.max(id)));
        file
    }
}

fn snapshot(project: &Project, args: CheckGameFiles) -> Result<(GameFileChecks, Vec<File>)> {
    let game = project.parts.get::<ProjectModel>()?.descriptor.project_type;
    let binders = candidates(game);
    let report = GameFileChecks::new(game, !binders.is_empty());
    let view = project.parts.get::<TextViews>()?.get(args.view)?;
    let banks = project.parts.get::<TextBanks>()?;
    let docs = project.documents();
    let mut files = Vec::new();
    if args.source == GameFileSource::Modified {
        let language = primary_language_of(project)?;
        for container in banks.primary.containers() {
            if container.language != language
                || !binders.iter().any(|name| name.eq_ignore_ascii_case(&container.file.name))
            {
                continue;
            }
            for doc in container.fmgs().iter().filter(|doc| docs.is_unsaved(doc.id)) {
                files.push(File::new(container, doc, true));
            }
        }
    } else {
        let container = view.container(project)?.ok_or_else(|| AppError::invalid("Select a text container first"))?;
        if !container.is_read() {
            return Err(container
                .problem()
                .cloned()
                .unwrap_or_else(|| AppError::invalid("Open the text container first")));
        }
        if args.source == GameFileSource::Container {
            for doc in container.fmgs() {
                files.push(File::new(container, doc, docs.is_unsaved(doc.id)));
            }
        } else {
            let doc = view.fmg(project)?.ok_or_else(|| AppError::invalid("Select an FMG first"))?;
            if args.source == GameFileSource::Vanilla {
                let vanilla =
                    banks.vanilla_doc(doc).ok_or_else(|| AppError::not_found("No matching game FMG is loaded"))?;
                files.push(File::new(container, vanilla, false));
            } else {
                files.push(File::new(container, doc, docs.is_unsaved(doc.id)));
            }
        }
    }
    Ok((report, files))
}

fn check(cx: &TaskContext, args: CheckGameFiles) -> Result<GameFileChecks> {
    let (mut report, files) = cx.read(|project| snapshot(project, args))?;
    for file in files {
        cx.check()?;
        report.files.push(file.check());
    }
    Ok(report)
}
