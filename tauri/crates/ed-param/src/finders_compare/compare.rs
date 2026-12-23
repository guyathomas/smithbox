//! The projects that the open one is compared with (`ParamComparisonTool.cs`, "Param Compare").

use std::collections::HashMap;
use std::sync::Arc;

use sb_contract::{AppError, Descriptor, ErrorCode, Part, Project, Registry, Result, TaskContext};
use sb_core::app_host::{self, Projects};
use sb_project::project_model::ProjectModel;
use sb_project::vfs::{OpenOptions, ProjectFiles};
use sb_settings::{Assets, Localization, Settings};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::refresh_views;
use crate::bank::{load_other, version_text, Against, Bank, ParamBanks};

pub fn register(r: &mut Registry) {
    r.query("param/compare/projects", |project, (): ()| projects(project));
    r.task("param/compare/load", |cx, args: OtherProject| {
        load(&cx, &args.guid)?;
        cx.read(projects)
    });
    r.edit("param/compare/unload", unload);
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct OtherProject {
    pub guid: String,
}

#[derive(Debug, Clone, Default, Deserialize, TS)]
pub struct UnloadProject {
    /// The name in the list of loaded ones. Null for all of them.
    #[serde(default)]
    pub name: Option<String>,
}

/// It changes with `view-changed` for `Filter` and with `projects-changed`.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct CompareProjects {
    /// The versions of the regulation, such as `1.16.0.1000`. Null when there is none.
    pub version: Option<String>,
    pub vanilla: Option<String>,
    pub loaded: Vec<LoadedProject>,
    /// All others of the same game, also those that are loaded.
    pub available: Vec<AvailableProject>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct LoadedProject {
    /// What searches such as `auxprop` call it, too. Not always the project's name, because two can have the same.
    pub name: String,
    pub guid: Option<String>,
    pub version: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct AvailableProject {
    pub guid: String,
    pub name: String,
    pub path: String,
    pub loaded: bool,
}

/// The project of each loaded bank, by the name of the bank.
#[derive(Debug, Default)]
struct Loaded(HashMap<String, String>);

impl Part for Loaded {}

pub(super) fn version(bank: &Bank) -> Option<String> {
    Some(bank.version()).filter(|version| *version > 0).map(|version| {
        // Older games have a plain number
        version_text(version).unwrap_or_else(|| version.to_string())
    })
}

/// The name that a project is loaded with, if it is.
pub(super) fn loaded_as<'a>(project: &'a Project, guid: &str) -> Option<&'a Bank> {
    let banks = project.parts.get::<ParamBanks>().ok()?;
    let names = &project.parts.get::<Loaded>().ok()?.0;
    banks.others.iter().find(|bank| names.get(bank.name()).is_some_and(|of| of == guid))
}

fn others(project: &Project) -> Result<Vec<Arc<Descriptor>>> {
    let own = app_host::descriptor(project)?;
    let is_other =
        |other: &&Arc<Descriptor>| other.project_guid != own.project_guid && other.project_type == own.project_type;
    Ok(project.shared.get::<Projects>().list.iter().filter(is_other).cloned().collect())
}

fn projects(project: &Project) -> Result<CompareProjects> {
    let banks = project.parts.get::<ParamBanks>()?;
    let loaded = banks.others.iter().map(|bank| LoadedProject {
        name: bank.name().to_owned(),
        guid: project.parts.get::<Loaded>().ok().and_then(|loaded| loaded.0.get(bank.name()).cloned()),
        version: version(bank),
    });
    let available = others(project)?.into_iter().map(|other| AvailableProject {
        guid: other.project_guid.clone(),
        name: other.project_name.clone(),
        path: other.project_path.clone(),
        loaded: loaded_as(project, &other.project_guid).is_some(),
    });
    Ok(CompareProjects {
        version: version(&banks.primary),
        vanilla: version(&banks.vanilla),
        loaded: loaded.collect(),
        available: available.collect(),
    })
}

/// Reads the params of another project of the same game, again if they were read before, from its files as they were last
/// saved. Gives the name they are found with.
pub(super) fn load(cx: &TaskContext, guid: &str) -> Result<String> {
    let words = cx.shared().get::<Localization>();
    let (other, name) = cx.read(|project| {
        let others = others(project)?;
        let other = others.iter().find(|other| other.project_guid == guid);
        let other = other.ok_or_else(|| AppError::not_found(words.get("PARAM_Compare_Error_No_Project")))?;
        Ok((other.clone(), free_name(project, other)))
    })?;
    cx.title(words.format("PARAM_Compare_Loading", &[&other.project_name]));
    let failed = |error: AppError| match error.code {
        ErrorCode::Cancelled => error,
        _ => {
            let message = words.format("PARAM_Data_Setup_AuxBank_FAIL", &[&other.project_name]);
            AppError { message: format!("{message} {}", error.message), ..error }
        }
    };
    let files = files_of(&cx.part(0.0, 0.5), &other).map_err(failed)?;
    load_other(cx, &name, &files).map_err(failed)?;
    let docs = cx.edit(|project| {
        project.parts.get_or_default::<Loaded>().0.insert(name.clone(), guid.to_owned());
        let banks = project.parts.get::<ParamBanks>()?;
        let bank = banks.others.iter().find(|bank| bank.name() == name);
        Ok(bank.into_iter().flat_map(Bank::docs).map(|doc| doc.id).collect::<Vec<_>>())
    })?;
    // Before the lists ask, and not all under one lock
    let cx = &cx.part(0.8, 1.0);
    for (done, doc) in docs.iter().enumerate() {
        cx.read(|project| {
            let banks = project.parts.get::<ParamBanks>()?;
            banks.changed_rows(*doc, Against::Vanilla);
            banks.changed_rows(*doc, Against::Project);
            Ok(())
        })?;
        cx.progress(done + 1, docs.len())?;
    }
    cx.edit(|project| refresh_views(project))?;
    tracing::info!("{}", words.format("PARAM_Data_Setup_AuxBank_PASS", &[&other.project_name]));
    Ok(name)
}

/// The project's name, unless another project is loaded with it.
fn free_name(project: &Project, other: &Descriptor) -> String {
    if let Some(bank) = loaded_as(project, &other.project_guid) {
        return bank.name().to_owned();
    }
    let banks = project.parts.get::<ParamBanks>();
    let is_taken = |name: &str| banks.as_ref().is_ok_and(|banks| banks.others.iter().any(|bank| bank.name() == name));
    let name = &other.project_name;
    let numbered = (2..).map(|number| format!("{name} ({number})"));
    std::iter::once(name.clone()).chain(numbered).find(|name| !is_taken(name)).unwrap_or_default()
}

fn files_of(cx: &TaskContext, other: &Descriptor) -> Result<ProjectFiles> {
    // Opening the archives of a game takes seconds, and one that is open has them
    for id in cx.host().projects() {
        let files = cx.host().read_project(id, |project| {
            let model = project.parts.get::<ProjectModel>()?;
            Ok((model.descriptor.project_guid == other.project_guid).then(|| model.files.clone()))
        });
        // Not open any more, or not yet
        if let Ok(Some(files)) = files {
            return Ok(files);
        }
    }
    let text = app_host::text(cx.shared());
    ProjectModel::check(other, &text)?;
    let options = OpenOptions {
        prefer_loose: cx.shared().get::<Settings>().project.Project_VFS_Prefer_Loose_Files,
        dictionaries: Assets::path("UXM Dictionaries"),
        text,
    };
    let (files, warnings) = ProjectFiles::open(other, &options, |done, all| cx.progress(done, all))?;
    warnings.iter().for_each(app_host::log_warning);
    Ok(files)
}

fn unload(project: &mut Project, args: UnloadProject) -> Result<()> {
    let banks = project.parts.get_mut::<ParamBanks>()?;
    let names: Vec<_> = banks.others.iter().map(|bank| bank.name().to_owned()).collect();
    for name in names.into_iter().filter(|name| args.name.as_ref().is_none_or(|wanted| wanted == name)) {
        banks.remove_other(&name);
    }
    let left: Vec<_> = banks.others.iter().map(|bank| bank.name().to_owned()).collect();
    project.parts.get_or_default::<Loaded>().0.retain(|name, _| left.contains(name));
    refresh_views(project)
}
