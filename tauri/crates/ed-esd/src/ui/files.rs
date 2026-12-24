//! New, copied, renamed and deleted files (the menus and the box for a name of `EsdFileList.cs`).

use sb_contract::{DocId, Project, Registry, Result, TaskContext};
use sb_fx::esd::binder::suggest_name;
use sb_project::project_model::ProjectModel;
use sb_project::vfs::VfsPath;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::views::EsdViews;
use super::words;
use crate::esd_core::bank::{self, EsdBank, EsdFile};
use crate::esd_core::ScriptKind;

pub(super) fn register(r: &mut Registry) {
    r.query("esd/name/suggest", suggest);
    r.query("esd/name/check", check);
    r.task("esd/name/use", |cx: TaskContext, args: UseName| use_name(&cx, args));
    r.edit("esd/file/delete", delete_file);
    r.task("esd/container/delete", |cx: TaskContext, args: DeleteContainer| {
        bank::delete_container(&cx, args.view, args.container).map(drop)
    });
}

/// What a name is asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, TS)]
#[serde(tag = "kind")]
#[ts(rename = "EsdNameFor")]
pub enum NameFor {
    /// A copy in the same binder.
    DuplicateFile {
        file: u32,
    },
    RenameFile {
        file: u32,
    },
    /// A blank ESD in a binder.
    NewFile {
        container: DocId,
    },
    DuplicateContainer {
        container: DocId,
    },
    /// A binder like another one, with a blank ESD.
    NewBinder {
        container: DocId,
    },
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "SuggestEsdName")]
pub struct Suggest {
    pub of: NameFor,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "SuggestedEsdName")]
pub struct Suggested {
    pub name: String,
    /// Of the first ESD in a new binder.
    pub first: Option<String>,
    /// The ESD or container that it is about, and the binder of an ESD.
    pub source: String,
    pub binder: String,
    pub is_talk: bool,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "CheckEsdName")]
pub struct CheckName {
    pub of: NameFor,
    pub name: String,
    pub first: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "CheckedEsdName")]
pub struct CheckedName {
    /// Why it can't be used.
    pub refusal: Option<String>,
    pub first_refusal: Option<String>,
    /// Other binders have an ESD of this name.
    pub warning: Option<String>,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "UseEsdName")]
pub struct UseName {
    pub view: u32,
    pub of: NameFor,
    pub name: String,
    pub first: Option<String>,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "DeleteEsdFile")]
pub struct DeleteFile {
    pub view: u32,
    pub file: u32,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "DeleteEsdContainer")]
pub struct DeleteContainer {
    pub view: u32,
    pub container: DocId,
}

fn names(bank: &EsdBank, container: DocId) -> Result<Vec<&str>> {
    Ok(bank.files_of(bank.container(container)?).map(|file| &*file.name).collect())
}

fn file(bank: &EsdBank, id: u32) -> Result<&EsdFile> {
    // The error is the one of the bank
    bank.model(id)?;
    bank.file(id).ok_or_else(|| sb_contract::AppError::not_found("The ESD isn't there any more"))
}

fn suggest(project: &Project, args: Suggest) -> Result<Suggested> {
    let bank = project.parts.get::<EsdBank>()?;
    let files = &project.parts.get::<ProjectModel>()?.files;
    let is_file = |path: &VfsPath| files.fs().exists(path);
    let (container, source) = match args.of {
        NameFor::DuplicateFile { file: id } | NameFor::RenameFile { file: id } => {
            let file = file(bank, id)?;
            (file.container, Some(&*file.name))
        }
        NameFor::NewFile { container }
        | NameFor::DuplicateContainer { container }
        | NameFor::NewBinder { container } => (container, None),
    };
    let of = bank.container(container)?;
    let is_talk = of.kind == ScriptKind::Talk;
    let taken = names(bank, container)?;
    let first_name = taken.first().copied().unwrap_or(if is_talk { "t000000000" } else { "new" });
    let (name, first) = match args.of {
        NameFor::RenameFile { .. } => (source.unwrap_or_default().to_owned(), None),
        NameFor::DuplicateFile { .. } => (suggest_name(source.unwrap_or_default(), taken), None),
        NameFor::NewFile { .. } => (suggest_name(first_name, taken), None),
        NameFor::DuplicateContainer { .. } => (bank.suggest_stem(container, is_file)?, None),
        NameFor::NewBinder { .. } => {
            let stem = bank.suggest_stem(container, is_file)?;
            let first = is_talk.then(|| first_talk(&stem)).flatten();
            (stem, Some(first.unwrap_or_else(|| first_name.to_owned())))
        }
    };
    let source = source.unwrap_or(&of.name).to_owned();
    Ok(Suggested { name, first, source, binder: of.name.clone(), is_talk })
}

/// The ID that the first talk script of a map has: `t100000000` for `m10_00_00_00`.
fn first_talk(map: &str) -> Option<String> {
    let parts: Vec<_> = map.strip_prefix('m')?.split('_').collect();
    match parts[..] {
        [area, block, _, index] => Some(format!("t{area}{block}{index}000")),
        _ => None,
    }
}

fn check(project: &Project, args: CheckName) -> Result<CheckedName> {
    let bank = project.parts.get::<EsdBank>()?;
    let files = &project.parts.get::<ProjectModel>()?.files;
    let is_file = |path: &VfsPath| files.fs().exists(path);
    let (name, words) = (args.name.trim(), words(project));
    let elsewhere = |container: DocId, name: &str| {
        let others = bank.name_used_elsewhere(container, name);
        (!others.is_empty()).then(|| words.format("ESD_File_Name_Elsewhere", &[&name, &others.join(", ")]))
    };
    let of_file = |id: u32| bank.file(id).and_then(|file| elsewhere(file.container, name));
    let first = args.first.as_deref().unwrap_or_default().trim();
    let (refusal, warning) = match args.of {
        NameFor::DuplicateFile { file } => (bank.duplicate_refusal(file, name), of_file(file)),
        NameFor::RenameFile { file } => (bank.rename_refusal(file, name), of_file(file)),
        NameFor::NewFile { container } => (bank.new_file_refusal(container, name), elsewhere(container, name)),
        NameFor::DuplicateContainer { container } => (bank.new_container_refusal(container, name, is_file), None),
        NameFor::NewBinder { container } => {
            (bank.new_container_refusal(container, name, is_file), elsewhere(container, first))
        }
    };
    let first_refusal = match args.of {
        NameFor::NewBinder { container } => {
            let is_talk = bank.container(container)?.kind == ScriptKind::Talk;
            sb_fx::esd::binder::name_refusal(first, None, is_talk)
        }
        _ => None,
    };
    Ok(CheckedName {
        refusal: refusal.map(|key| words.format(key, &[&name])),
        first_refusal: first_refusal.map(|key| words.format(key, &[&first])),
        warning,
    })
}

/// Does it, and shows what is new.
fn use_name(cx: &TaskContext, args: UseName) -> Result<()> {
    let UseName { view, of, name, first } = args;
    let name = name.trim();
    let made = |project: &mut Project, file: u32| EsdViews::select_file(project, view, file);
    let container = match of {
        NameFor::DuplicateFile { file } => {
            return cx.edit(|project| {
                let (new, _) = bank::duplicate_file(project, view, file, name)?;
                made(project, new)
            });
        }
        NameFor::NewFile { container } => {
            bank::open(cx, container)?;
            return cx.edit(|project| {
                let (new, _) = bank::add_blank_file(project, view, container, name)?;
                made(project, new)
            });
        }
        NameFor::RenameFile { file } => {
            return cx.edit(|project| bank::rename_file(project, view, file, name).map(drop));
        }
        NameFor::DuplicateContainer { container } => bank::duplicate_container(cx, view, container, name)?,
        NameFor::NewBinder { container } => {
            bank::new_binder(cx, view, container, name, first.as_deref().unwrap_or_default().trim())?
        }
    };
    cx.edit(|project| EsdViews::select_container(project, view, container))
}

/// The one before it is shown then, or else the one after it.
fn delete_file(project: &mut Project, args: DeleteFile) -> Result<()> {
    let DeleteFile { view, file } = args;
    let is_shown = EsdViews::of(project, view)?.file(project)?.is_some_and(|shown| shown.id == file);
    let bank = project.parts.get::<EsdBank>()?;
    let container = bank.file(file).and_then(|file| bank.container(file.container).ok());
    let files = container.map(|container| container.files()).unwrap_or_default();
    let next = files.iter().position(|other| *other == file).and_then(|index| {
        let other = if index > 0 { index - 1 } else { 1 };
        files.get(other).copied()
    });
    bank::delete_file(project, view, file)?;
    next.filter(|_| is_shown).map_or(Ok(()), |next| EsdViews::select_file(project, view, next))
}
