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
        // A cancel came too late
        cx.uncancellable().read(projects)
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

/// The projects that are loaded or are being loaded, by guid.
#[derive(Debug, Default)]
struct Loaded(HashMap<String, LoadedAs>);

#[derive(Debug)]
struct LoadedAs {
    /// That of its bank. Chosen before the files are read, so that no other project takes it meanwhile.
    name: String,
    /// How many tasks are reading it.
    tasks: usize,
}

impl Part for Loaded {}

impl Loaded {
    /// The name to load a project with: its own, unless another project has that. `banks` are the names of the loaded ones.
    fn begin(&mut self, other: &Descriptor, banks: &[String]) -> String {
        self.tidy(banks);
        if let Some(loaded) = self.0.get_mut(&other.project_guid) {
            loaded.tasks += 1;
            return loaded.name.clone();
        }
        let is_taken = |name: &String| banks.contains(name) || self.0.values().any(|loaded| loaded.name == *name);
        let name = &other.project_name;
        let numbered = (2..).map(|number| format!("{name} ({number})"));
        let name = std::iter::once(name.clone()).chain(numbered).find(|name| !is_taken(name)).unwrap_or_default();
        self.0.insert(other.project_guid.clone(), LoadedAs { name: name.clone(), tasks: 1 });
        name
    }

    fn end(&mut self, guid: &str, banks: &[String]) {
        if let Some(loaded) = self.0.get_mut(guid) {
            loaded.tasks -= 1;
        }
        self.tidy(banks);
    }

    /// Forgets those that aren't loaded and that no task is reading.
    fn tidy(&mut self, banks: &[String]) {
        self.0.retain(|_, loaded| loaded.tasks > 0 || banks.contains(&loaded.name));
    }
}

fn names(banks: &ParamBanks) -> Vec<String> {
    banks.others.iter().map(|bank| bank.name().to_owned()).collect()
}

pub(super) fn version(bank: &Bank) -> Option<String> {
    Some(bank.version()).filter(|version| *version > 0).map(|version| {
        // Older games have a plain number
        version_text(version).unwrap_or_else(|| version.to_string())
    })
}

/// The name that a project is loaded with, if it is.
pub(super) fn loaded_as<'a>(project: &'a Project, guid: &str) -> Option<&'a Bank> {
    let banks = project.parts.get::<ParamBanks>().ok()?;
    let name = &project.parts.get::<Loaded>().ok()?.0.get(guid)?.name;
    banks.others.iter().find(|bank| bank.name() == name)
}

fn others(project: &Project) -> Result<Vec<Arc<Descriptor>>> {
    let own = app_host::descriptor(project)?;
    let is_other =
        |other: &&Arc<Descriptor>| other.project_guid != own.project_guid && other.project_type == own.project_type;
    Ok(project.shared.get::<Projects>().list.iter().filter(is_other).cloned().collect())
}

fn projects(project: &Project) -> Result<CompareProjects> {
    let banks = project.parts.get::<ParamBanks>()?;
    let guid = |name: &str| {
        let (guid, _) = project.parts.get::<Loaded>().ok()?.0.iter().find(|(_, loaded)| loaded.name == name)?;
        Some(guid.clone())
    };
    let loaded = banks.others.iter().map(|bank| LoadedProject {
        name: bank.name().to_owned(),
        guid: guid(bank.name()),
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
/// saved. It can be cancelled until they are there.
pub(super) fn load(cx: &TaskContext, guid: &str) -> Result<()> {
    let words = cx.shared().get::<Localization>();
    let (other, name) = cx.edit(|project| {
        let others = others(project)?;
        let other = others.iter().find(|other| other.project_guid == guid);
        let other = other.ok_or_else(|| AppError::not_found(words.get("PARAM_Compare_Error_No_Project")))?;
        let banks = names(project.parts.get()?);
        Ok((other.clone(), project.parts.get_or_default::<Loaded>().begin(other, &banks)))
    })?;
    cx.title(words.format("PARAM_Compare_Loading", &[&other.project_name]));
    let read = files_of(&cx.part(0.0, 0.5), &other).and_then(|files| load_other(cx, &name, &files));
    // Everybody has to hear of what is there now, also when it was cancelled at this very moment
    let cx = &cx.part(0.8, 1.0).uncancellable();
    cx.edit(|project| {
        let banks = names(project.parts.get()?);
        project.parts.get_or_default::<Loaded>().end(guid, &banks);
        Ok(())
    })?;
    read.map_err(|error| match error.code {
        ErrorCode::Cancelled => error,
        _ => {
            let message = words.format("PARAM_Data_Setup_AuxBank_FAIL", &[&other.project_name]);
            AppError { message: format!("{message} {}", error.message), ..error }
        }
    })?;
    // Before the lists ask, and not all under one lock
    let docs: Vec<_> = cx.read(|project| {
        let bank = loaded_as(project, guid);
        Ok(bank.into_iter().flat_map(Bank::docs).map(|doc| doc.id).collect())
    })?;
    for (done, doc) in docs.iter().enumerate() {
        cx.read(|project| {
            let banks = project.parts.get::<ParamBanks>()?;
            banks.changed_rows(*doc, Against::Vanilla);
            banks.changed_rows(*doc, Against::Project);
            Ok(())
        })?;
        cx.progress(done + 1, docs.len())?;
    }
    cx.edit(refresh_views)?;
    tracing::info!("{}", words.format("PARAM_Data_Setup_AuxBank_PASS", &[&other.project_name]));
    Ok(())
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
    for name in names(banks).iter().filter(|name| args.name.as_ref().is_none_or(|wanted| wanted == *name)) {
        banks.remove_other(name);
    }
    let left = names(banks);
    project.parts.get_or_default::<Loaded>().tidy(&left);
    refresh_views(project)
}
