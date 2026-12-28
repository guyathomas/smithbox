//! Adding a file is deliberately separate from applying edits. It copies the stored bytes, including
//! compression and unknown entries, to a new path in the project and refreshes the file list.
use std::sync::Arc;

use sb_contract::{AppError, Result, TaskContext};
use sb_edit::Edit;
use sb_project::project_model::{FileData, ProjectModel};
use sb_project::vfs::VfsPath;
use sb_settings::Localization;
use serde::Deserialize;
use ts_rs::TS;

use super::{current, is_outdated, Applied, Driver, Sessions};
use crate::merge::source::parts;

#[derive(Debug, Clone)]
pub struct Extra {
    pub path: VfsPath,
    pub bytes: Arc<[u8]>,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "AddMergeFiles")]
pub(super) struct Add {
    view: u32,
    run: u32,
    paths: Vec<String>,
}

fn add<D: Driver>(cx: &TaskContext, args: &Add, path: &str) -> Result<()> {
    let (files, extra) = cx.read(|project| {
        current::<D>(project, args.view, args.run).ok_or_else(|| is_outdated(project))?;
        let extra = Sessions::<D>::find(project, args.view)
            .and_then(|session| session.extras.iter().find(|file| file.path.as_str() == path))
            .ok_or_else(|| is_outdated(project))?;
        let model = project.parts.get::<ProjectModel>()?;
        if model.locator.find(&extra.path).is_some() || !D::can_add(project, &extra.path)? {
            return Err(AppError::conflict(format!("{path} already exists")));
        }
        Ok((model.files.clone(), extra.clone()))
    })?;
    let (name, extension) = parts(path);
    let archive = files.root().file_name().unwrap_or_default().to_string_lossy();
    let entry = FileData {
        path: extra.path.clone(),
        name: name.to_owned(),
        extension: extension.to_ascii_lowercase().into(),
        archive: archive.as_ref().into(),
        is_added: true,
    };
    let target = &extra.path;
    let staged = files.stage_new(target, &extra.bytes)?;
    cx.edit(|project| {
        current::<D>(project, args.view, args.run).ok_or_else(|| is_outdated(project))?;
        let model = project.parts.get::<ProjectModel>()?;
        if model.locator.find(target).is_some() || !D::can_add(project, target)? {
            return Err(AppError::conflict(format!("{path} already exists")));
        }
        staged.commit()?;
        project.parts.get_mut::<ProjectModel>()?.locator.add(vec![entry.into()]);
        if let Some(session) = Sessions::<D>::find_mut(project, args.view) {
            if session.plan.as_ref().is_some_and(|plan| plan.run == args.run) {
                session.extras.retain(|file| file.path != *target);
            }
        }
        project.update_unsaved();
        D::file_added(project, target)
    })
}

pub(super) fn add_files<D: Driver>(cx: TaskContext, args: Add) -> Result<Applied> {
    let mut messages = Vec::new();
    let mut count = 0;
    for (i, path) in args.paths.iter().enumerate() {
        cx.progress(i, args.paths.len())?;
        match add::<D>(&cx, &args, path) {
            Ok(()) => {
                count += 1;
                match VfsPath::new(path).and_then(|file| D::index_added(&cx, &file)) {
                    Ok(notes) => messages.extend(notes),
                    Err(error) => messages.push(format!("{path}: {}", error.message)),
                }
            }
            Err(error) => messages.push(format!("{path}: {}", error.message)),
        }
    }
    let words = cx.shared().get::<Localization>();
    messages.insert(0, words.format("MERGE_Files_Added", &[&count]));
    Ok(Applied { messages })
}
