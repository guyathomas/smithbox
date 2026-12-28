//! The Project Editor's Release page. Only saved, loose files are eligible for the mod's ZIP.
mod archive;
mod rules;
mod scan;
mod settings;

use archive::CreateRelease;
use sb_contract::{AppError, InFile, ProjectId, Registry, Result, TaskContext};
use sb_core::app_host::{text, Projects};
use sb_edit::wait_for_saves;
use sb_project::{project_model::ProjectModel, vfs::ProjectFiles};
use sb_settings::settings::FileIdentity;
use serde::{Deserialize, Serialize};
use settings::{ConfigureRelease, ReleaseInfo, ReleaseSettings};
use std::hash::{DefaultHasher, Hash, Hasher};
use ts_rs::TS;

/// The row selected in the Project Editor can be closed, or a different
/// project from the active editor session. Only the registry supplies paths.
#[derive(Deserialize, TS)]
#[serde(rename_all = "camelCase")]
struct ReleaseProject {
    guid: String,
    name: String,
    project_path: String,
    open: Option<ProjectId>,
}

#[derive(Serialize, TS)]
#[serde(rename_all = "camelCase")]
struct LoadedRelease {
    info: ReleaseInfo,
    folder_version: String,
}

/// A registry entry can still have the same spelling after a folder was
/// moved or a project alias was pointed at a different project.
#[derive(Deserialize, TS)]
#[serde(rename_all = "camelCase")]
struct ReviewedProject {
    project: ReleaseProject,
    folder_version: String,
}

#[derive(Deserialize, TS)]
struct SaveReleaseSettings {
    review: ReviewedProject,
    change: ConfigureRelease,
}

#[derive(Deserialize, TS)]
struct BuildRelease {
    review: ReviewedProject,
    request: CreateRelease,
}

fn folder_version(files: &ProjectFiles) -> Result<String> {
    let root = files.root();
    let resolved = root.canonicalize().in_file(root)?;
    folder_id(&resolved)
}

fn folder_id(resolved: &std::path::Path) -> Result<String> {
    let metadata = resolved.metadata().in_file(resolved)?;
    if !metadata.is_dir() {
        return Err(AppError::conflict("The project folder changed. Refresh the release."));
    }
    let mut version = DefaultHasher::new();
    (resolved, FileIdentity::at(resolved, &metadata).in_file(resolved)?).hash(&mut version);
    Ok(format!("{:016x}", version.finish()))
}

impl ReviewedProject {
    fn check(&self, cx: &TaskContext, files: &ProjectFiles) -> Result<()> {
        self.project.check(cx)?;
        if folder_version(files)? != self.folder_version {
            return Err(AppError::conflict("The project folder changed. Refresh the release."));
        }
        Ok(())
    }

    fn files(&self, cx: &TaskContext, wait: bool) -> Result<ProjectFiles> {
        let files = self.project.files(cx, wait)?;
        self.check(cx, &files)?;
        Ok(files)
    }
}

impl ReleaseProject {
    fn validate(&self, projects: &Projects) -> Result<()> {
        let descriptor = projects.descriptor(&self.guid)?;
        if descriptor.project_path != self.project_path
            || descriptor.project_name != self.name
            || projects.id_of(&self.guid) != self.open
            || projects.loading.as_deref() == Some(&self.guid)
        {
            return Err(AppError::conflict("The selected project changed. Refresh the release."));
        }
        Ok(())
    }

    fn check(&self, cx: &TaskContext) -> Result<()> {
        cx.check()?;
        self.validate(&cx.shared().get::<Projects>())
    }

    fn files(&self, cx: &TaskContext, wait: bool) -> Result<ProjectFiles> {
        let projects = cx.shared().get::<Projects>();
        self.validate(&projects)?;
        let files = match self.open {
            Some(id) => {
                let session = cx.for_project(id);
                if wait {
                    wait_for_saves(&session)?;
                }
                session.read(|project| {
                    let model = project.parts.get::<ProjectModel>()?;
                    if model.descriptor.project_guid != self.guid || model.descriptor.project_path != self.project_path
                    {
                        return Err(AppError::conflict("The project folder changed. Reopen the project."));
                    }
                    Ok(model.files.clone())
                })?
            }
            None => {
                let descriptor = projects.descriptor(&self.guid)?;
                ProjectFiles::project_folder(&descriptor.project_path, text(cx.shared()))?
            }
        };
        self.check(cx)?;
        Ok(files)
    }
}

pub fn register(r: &mut Registry) {
    r.app_task("project/release/load", |cx, project: ReleaseProject| {
        let files = project.files(&cx, false)?;
        let review = ReviewedProject { folder_version: folder_version(&files)?, project };
        let info = ReleaseInfo::load(&files, &review.project.name)?;
        review.check(&cx, &files)?;
        Ok(LoadedRelease { info, folder_version: review.folder_version })
    });
    r.app_task("project/release/configure", |cx, SaveReleaseSettings { review, change }| {
        let files = review.files(&cx, false)?;
        change.save(&files, &review.project.name, || review.check(&cx, &files))
    });
    r.app_task("project/release/scan", |cx, review: ReviewedProject| {
        let files = review.files(&cx, true)?;
        let settings = ReleaseSettings::load(&files)?;
        let scan = scan::scan(files.root(), &settings.exclude_patterns, || review.project.check(&cx))?;
        review.check(&cx, &files)?;
        Ok(scan)
    });
    r.app_task("project/release/create", |cx, BuildRelease { review, request }| {
        let files = review.files(&cx, true)?;
        let (plan, count) = request.build(
            &files,
            &review.project.name,
            || review.project.check(&cx),
            |done, total| cx.progress(done, total),
        )?;
        let size = archive_size(plan.bytes);
        let message = cx
            .shared()
            .get::<sb_settings::Localization>()
            .format("PROJECT_Release_Created", &[&count, &size, &plan.target]);
        tracing::info!(bytes = plan.bytes, "{message}");
        Ok(plan)
    });
}

fn archive_size(bytes: u64) -> String {
    let mut size = bytes as f64;
    let mut unit = "B";
    for next in ["KB", "MB", "GB"] {
        if size < 1024.0 {
            break;
        }
        size /= 1024.0;
        unit = next;
    }
    let value = format!("{size:.2}");
    format!("{} {unit}", value.trim_end_matches('0').trim_end_matches('.'))
}

#[cfg(test)]
mod tests;
