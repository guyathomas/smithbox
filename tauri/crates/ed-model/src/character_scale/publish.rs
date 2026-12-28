//! Publish the entire group under one reservation. A failed write rolls the
//! Param Editor back. The original model remains selected for a copy.
use super::{
    convert::{CharacterScaleResult, Stage},
    plan::{Kind, Plan},
};
use crate::model_core::{install_character, ModelBank, ModelList};
use sb_contract::{AppError, Project, Result, TaskContext};
use sb_edit::Edit;
use sb_project::{
    project_model::{FileData, FileEntry, ProjectModel},
    vfs::{NewProjectFile, VfsPath, WriteOptions},
};
use sb_settings::Settings;
use std::{collections::BTreeSet, path::Path};

fn entries(plan: &Plan, stage: &Stage) -> Vec<FileEntry> {
    let root = plan.active.source.model.files.root();
    let archive = root.file_name().unwrap_or_default().to_string_lossy();
    stage
        .data
        .keys()
        .map(|path| {
            let mut parts = path.file_name().split('.');
            let name = parts.next().unwrap_or_default().to_owned();
            let extension = parts.next().unwrap_or_default().to_ascii_lowercase().into();
            FileData { path: path.clone(), name, extension, archive: archive.as_ref().into(), is_added: true }.into()
        })
        .collect()
}

fn check_docs(p: &Project, plan: &Plan, paths: &BTreeSet<VfsPath>) -> Result<()> {
    let request = &plan.request;
    plan.active.check(p, request.view, request.doc)?;
    plan.revision.check(p)?;
    // AnimationBank keeps one document for a whole character set. Its
    // name is the source character (also for borrowers), not a VFS path.
    // Export can replace the base binder or any split from that snapshot.
    let writes_animations = plan.files.iter().any(|f| f.kind == Kind::Animations && paths.contains(&f.target));
    let docs = p.documents();
    for id in docs.ids().filter(|&id| id != request.doc) {
        let Some(key) = docs.key(id) else { continue };
        if key.editor == "animation" && writes_animations {
            let name = key.name();
            if name.eq_ignore_ascii_case(&plan.preview.character) {
                return Err(AppError::conflict(format!(
                    "Close {name} in the Animation Editor before scaling this character."
                )));
            }
            if docs.is_unsaved(id) && name.eq_ignore_ascii_case(&plan.preview.animations) {
                return Err(AppError::conflict(format!(
                    "Save or discard changes to {name} in the Animation Editor before copying this character."
                )));
            }
        }
        let path = key.name().split('|').next().unwrap_or_default();
        if !path.starts_with('/') {
            continue;
        }
        let Ok(path) = VfsPath::new(path) else { continue };
        if paths.contains(&path) {
            return Err(AppError::conflict(format!(
                "Close {path} in the {} editor before scaling this character.",
                key.editor
            )));
        }
        if docs.is_unsaved(id) && plan.files.iter().any(|f| f.path == path) {
            return Err(AppError::conflict(format!(
                "Save or discard your changes to {path} before copying the character."
            )));
        }
    }
    Ok(())
}

pub fn publish(cx: &TaskContext, plan: Plan, mut stage: Stage) -> Result<CharacterScaleResult> {
    let files = &plan.active.source.model.files.clone();
    let root = files.root();
    let game_dir = Path::new(&plan.active.source.model.descriptor.data_path);
    if root.canonicalize().ok().is_some_and(|r| Some(r) == game_dir.canonicalize().ok()) {
        return Err(AppError::refused("Use a project folder outside the game installation to scale a character."));
    }
    let paths = stage.data.keys().cloned().collect::<BTreeSet<_>>();
    let reserve = plan.files.iter().map(|f| f.path.clone()).collect::<Vec<_>>();
    let write = stage.data.iter().map(|(path, data)| (path, data.as_slice())).collect::<Vec<_>>();
    let new_entries = entries(&plan, &stage);
    let copy = plan.request.target.is_some();
    // A copy never replaces an existing file, including one created outside
    // the editor during the conversion. NewProjectFile also checks plain twins.
    let mut staged = vec![];
    if copy {
        for &(path, bytes) in &write {
            cx.check()?;
            staged.push(files.stage_new(path, bytes)?);
        }
    }
    let character = plan.preview.character.clone();
    cx.message(format!("Saving {character}"));
    cx.edit(|p| {
        p.take_back()?;
        check_docs(p, &plan, &paths)?;
        if p.is_saving() || files.writes_redirected() || p.parts.get::<ProjectModel>()?.files.root() != root {
            return Err(AppError::conflict("The project changed or is being saved. Review the character again."));
        }
        let settings = p.shared.get::<Settings>();
        let options = WriteOptions {
            prev: settings.project.Project_Enable_Backup_Saves,
            backup: settings.project.Project_Enable_Comprehensive_Backups,
        };
        let reservation = files
            .try_reserve(&reserve)
            .ok_or_else(|| AppError::conflict("Another editor is saving a character file."))?;
        reservation.run(|| {
            // An in-place scale can also change parameter rows and replace the
            // live model. A held save must repeat that operation in full.
            let review = (!copy && !write.is_empty())
                .then(|| files.review_write(&stage.data.keys().cloned().collect::<Vec<_>>()))
                .transpose()?;
            for f in &plan.files {
                cx.check()?;
                f.validate(files)?;
            }
            cx.check()?;
            plan.params.apply(p, &character, |_| {
                if copy {
                    // A split absent from the source has no staged destination.
                    // Check those names too, including arrivals during commit.
                    plan.active.check_binders(&character, &BTreeSet::new())?;
                    NewProjectFile::commit_group(staged, || plan.active.check_binders(&character, &paths))?;
                } else if let Some(review) = review {
                    files.write_reviewed(review, &write, &options)?;
                }
                Ok(())
            })
        })?;
        drop(reservation);
        // Writes are final. Any refresh error goes to the result, never to
        // the retry path for a failed conversion.
        if copy {
            if let Some(mut bank) = p.parts.remove::<ModelBank>() {
                if let Some(ch) = plan.files.iter().find(|f| f.kind == Kind::Models) {
                    if let Some(entry) = new_entries.iter().find(|e| e.path == ch.target) {
                        let id = bank.add_file(p, ModelList::Characters, entry, plan.active.source.game());
                        bank.note_save(id);
                        stage.result.copy_container = Some(id);
                    }
                }
                p.parts.insert(bank);
            }
            if let Ok(model) = p.parts.get_mut::<ProjectModel>() {
                model.locator.add(new_entries);
            }
        } else if let Some(replacement) = stage.replacement {
            if paths.contains(&plan.active.model.path) {
                if let Ok(bank) = p.parts.get::<ModelBank>() {
                    bank.note_save(plan.active.model.id);
                }
            }
            if let Err(e) = install_character(p, plan.request.view, plan.request.doc, replacement) {
                stage.result.warnings.push(format!("Reload {character} from disk. {e}"));
            }
        }
        p.update_unsaved();
        Ok(stage.result)
    })
}
