//! `esd/...`: the lists of files and machines, opening a container, and comments.

use std::sync::Arc;

use ed_project::metadata_ui::alias_doc;
use sb_contract::list::VanillaStatus;
use sb_contract::{AppError, DocId, Project, Registry, Result};
use sb_edit::Edit;
use sb_project::project_model::{AliasType, ProjectModel};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::aliases::{set_alias, Named};
use super::containers::no_file;
use super::{open, set_comment, Container, Contents, EsdBank, EsdFile, Origin};
use crate::esd_core::layout::{machine_label, sub_machine};
use crate::esd_core::{Machine, ScriptKind};

pub(super) fn register(r: &mut Registry) {
    r.query("esd/containers", containers);
    r.task("esd/open", |cx, args: OfContainer| open(&cx, args.container));
    r.query("esd/files", files);
    r.query("esd/machines", machines);
    r.task("esd/comment/set", |cx, args: SetComment| set_comment(&cx, args.block, &args.text));
    r.task("esd/alias/set", |cx, args: SetAlias| set_alias(&cx, &args.of, &args.name));
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub struct OfContainer {
    pub container: DocId,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub struct OfFile {
    pub file: u32,
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct SetComment {
    /// The id of a state, condition or command.
    pub block: u32,
    /// Empty to remove it.
    pub text: String,
}

/// Saved at once.
#[derive(Debug, Clone, Deserialize, TS)]
pub struct SetAlias {
    pub of: Named,
    /// Empty to remove it.
    pub name: String,
}

/// The file list, in its order. It names no documents, because new ones can come: ask again after every `doc-changed`, and
/// after `files-changed`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct ContainerList {
    pub containers: Vec<ContainerInfo>,
    pub version: u32,
}

/// A binder of ESDs, or a loose one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ContainerInfo {
    pub container: DocId,
    /// `m10_00_00_00.talkesdbnd`, or `c0000` for a loose one.
    pub name: String,
    pub path: String,
    pub kind: ScriptKind,
    pub is_binder: bool,
    pub alias: Option<String>,
    /// How the project's file compares with the game's. `None` until that is known.
    pub status: VanillaStatus,
    pub state: ReadState,
    /// Made here, and not saved yet.
    pub is_new: bool,
    /// The project has its own copy.
    pub in_project: bool,
    /// The next save takes the project's copy away and the game's is used again.
    pub is_reverting: bool,
    pub is_unsaved: bool,
}

/// Whether the files of a container were read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind")]
pub enum ReadState {
    NotRead,
    Failed { error: AppError },
    Read,
}

/// The ESDs of a container, in the order of the binder. Empty before it is opened.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "EsdFileList")]
pub struct FileList {
    pub files: Vec<FileInfo>,
    pub version: u32,
    pub docs: Vec<DocId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "EsdFileInfo")]
pub struct FileInfo {
    pub file: u32,
    /// `t100000`
    pub name: String,
    pub alias: Option<String>,
    /// Why it couldn't be read. It is kept as it is when its binder is saved.
    pub error: Option<AppError>,
    /// `None` when it couldn't be read.
    pub machine_count: Option<usize>,
}

/// The machines of an ESD: those of the game by ID, then the sub-machines `x0`, `x1` and so on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct MachineList {
    pub machines: Vec<MachineInfo>,
    pub version: u32,
    pub docs: Vec<DocId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct MachineInfo {
    /// The ID in the game. As text, because it has 64 bits.
    pub id: String,
    /// `x0`, or the ID.
    pub label: String,
    /// The alias, else the name that the game ships.
    pub name: Option<String>,
    /// The name that the game ships, also when the alias is another one.
    pub original_name: Option<String>,
    pub state_count: usize,
    /// How often the machines of the file call it.
    pub call_count: usize,
}

fn containers(project: &Project, (): ()) -> Result<ContainerList> {
    let bank = project.parts.get::<EsdBank>()?;
    let model = project.parts.get::<ProjectModel>()?;
    let info = |container: &Container| ContainerInfo {
        container: container.doc,
        name: container.name.clone(),
        path: container.path.as_str().to_owned(),
        kind: container.kind,
        is_binder: container.is_binder,
        alias: container.alias(&model.aliases).map(str::to_owned),
        status: match container.is_new() {
            true => VanillaStatus::Added,
            false => model.files.status(&container.path),
        },
        state: match &container.contents {
            Contents::NotRead => ReadState::NotRead,
            Contents::Failed(error) => ReadState::Failed { error: error.clone() },
            Contents::Read(_) => ReadState::Read,
        },
        is_new: container.is_new(),
        in_project: container.origin == Origin::Project,
        is_reverting: container.is_reverting,
        is_unsaved: project.documents().is_unsaved(container.doc),
    };
    Ok(ContainerList { containers: bank.containers().map(info).collect(), version: project.version() })
}

/// A list with names changes with the aliases, too. Without the Aliases page they can't be edited.
fn with_aliases(project: &Project, doc: DocId, of: AliasType) -> Vec<DocId> {
    [Some(doc), alias_doc(project, of).ok()].into_iter().flatten().collect()
}

fn files(project: &Project, args: OfContainer) -> Result<FileList> {
    let bank = project.parts.get::<EsdBank>()?;
    let aliases = &project.parts.get::<ProjectModel>()?.aliases;
    let container = bank.container(args.container)?;
    let info = |file: &EsdFile| FileInfo {
        file: file.id,
        name: file.name.clone(),
        alias: file.alias(aliases).map(str::to_owned),
        error: file.content.as_ref().err().cloned(),
        machine_count: file.model().map(|model| model.machines().len()),
    };
    Ok(FileList {
        files: bank.files_of(container).map(info).collect(),
        version: project.version(),
        docs: with_aliases(project, container.doc, AliasType::EsdFiles),
    })
}

fn machines(project: &Project, args: OfFile) -> Result<MachineList> {
    let bank = project.parts.get::<EsdBank>()?;
    let aliases = &project.parts.get::<ProjectModel>()?.aliases;
    let file = bank.file(args.file).ok_or_else(no_file)?;
    let model = bank.model(args.file)?;
    let calls = model.call_counts();
    let mut machines: Vec<_> = model.machines().iter().collect();
    machines.sort_by_key(|(id, _)| match sub_machine(**id) {
        Some(number) => (true, number),
        None => (false, **id),
    });
    let info = |(id, machine): (&i64, &Arc<Machine>)| MachineInfo {
        id: id.to_string(),
        label: machine_label(*id),
        name: file.machine_name(aliases, *id).map(str::to_owned),
        original_name: file.original_machine_name(aliases, *id).map(str::to_owned),
        state_count: machine.len(),
        call_count: calls.get(id).copied().unwrap_or_default(),
    };
    Ok(MachineList {
        machines: machines.into_iter().map(info).collect(),
        version: project.version(),
        docs: with_aliases(project, file.container, AliasType::EsdMachines),
    })
}
