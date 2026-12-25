//! Cutscenes and cuts that are made, copied, renamed and deleted (the menus and the name popup of `CutsceneListView.cs`).

use sb_contract::{AppError, DocId, Project, Registry, Result, TaskContext};
use sb_project::project_model::ProjectModel;
use sb_project::vfs::VfsPath;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::lists::{alias_of, event_id};
use super::views::{changes, read_index, CutsceneViews, OfView};
use super::words;
use crate::core::bank::{self, CutsceneBank, Origin};
use crate::core::cuts::{self, CutClip};
use crate::core::events::gone;
use crate::core::starter;
use crate::core::Content;

pub(super) fn register(r: &mut Registry) {
    r.query("cutscene/files/menu", file_menu);
    r.edit("cutscene/files/copy", |project, args: OfCutscene| {
        let name = project.parts.get::<CutsceneBank>()?.cutscene(args.cutscene)?.name.clone();
        project.parts.get_mut::<CutsceneViews>()?.copied_file = Some(args.cutscene);
        tracing::info!("{}", words(project, "CUTSCENE_File_Copied", &[&name]));
        CutsceneViews::tell_all(project)
    });
    r.task("cutscene/files/delete", |cx, args: OfCutscene| bank::delete(&cx, args.view, args.cutscene));
    r.edit("cutscene/cuts/copy", |project, args: OfCut| {
        let bank = project.parts.get::<CutsceneBank>()?;
        let name = &bank.cutscene(args.cutscene)?.name;
        let clip = cuts::copy_cut(bank.content(args.cutscene)?, args.cutscene, name, args.cut)?;
        tracing::info!("{}", words(project, "CUTSCENE_Cut_Copied", &[&clip.cut.name, name]));
        project.parts.get_mut::<CutsceneViews>()?.copied_cut = Some(clip.into());
        CutsceneViews::tell_all(project)
    });
    r.edit("cutscene/cuts/delete", |project, args: OfCut| {
        let content = project.parts.get::<CutsceneBank>()?.content(args.cutscene)?;
        if let Some(refusal) = cuts::delete_refusal(content) {
            return Err(AppError::refused(words(project, refusal, &[])));
        }
        let delete = |content: &mut Content, _: crate::core::NewId| cuts::delete_cut(content, args.cut);
        bank::edit(project, args.view, args.cutscene, "CUTSCENE_Cut_Delete", delete).map(changes)
    });
    r.query("cutscene/name/suggest", suggest);
    r.query("cutscene/name/check", check);
    r.query("cutscene/starters", starters);
    r.task("cutscene/name/apply", |cx: TaskContext, args: MakeNamed| make(&cx, &args));
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub struct OfCutscene {
    pub view: u32,
    pub cutscene: DocId,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "OfCutsceneCut")]
pub struct OfCut {
    pub view: u32,
    pub cutscene: DocId,
    pub cut: u32,
}

/// Why the entries of a cutscene's menu can't be used, and what Delete does.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct CutsceneMenu {
    pub rename_refusal: Option<String>,
    pub delete_refusal: Option<String>,
    pub delete_help: String,
    /// Of its cuts.
    pub cut_delete_refusal: Option<String>,
}

fn file_menu(project: &Project, args: OfCutscene) -> Result<CutsceneMenu> {
    let bank = project.parts.get::<CutsceneBank>()?;
    let cutscene = bank.cutscene(args.cutscene)?;
    let refusal = |key: Option<&str>| key.map(|key| words(project, key, &[]));
    let help = match cutscene.origin {
        Origin::New(_) => "CUTSCENE_File_Delete_New_TT",
        _ if cutscene.in_game => "CUTSCENE_File_Delete_Revert_TT",
        _ => "CUTSCENE_File_Delete_Project_TT",
    };
    Ok(CutsceneMenu {
        rename_refusal: refusal(cutscene.is_reverting.then_some("CUTSCENE_File_Pending_Revert")),
        delete_refusal: refusal(bank.delete_refusal(args.cutscene)),
        delete_help: words(project, help, &[]),
        cut_delete_refusal: refusal(cutscene.content().and_then(|content| cuts::delete_refusal(content))),
    })
}

/// What needs a name. New cuts go after `cut`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, TS)]
#[ts(rename = "CutsceneNaming")]
pub enum Naming {
    NewFile,
    StarterFile,
    /// `cutscene` is the one to copy.
    PasteFile,
    RenameFile,
    NewCut,
    StarterCut,
    PasteCut,
    RenameCut,
}

impl Naming {
    fn is_cut(self) -> bool {
        matches!(self, Self::NewCut | Self::StarterCut | Self::PasteCut | Self::RenameCut)
    }
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "SuggestCutsceneName")]
pub struct SuggestName {
    pub naming: Naming,
    pub cutscene: DocId,
    pub cut: Option<u32>,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "CheckCutsceneName")]
pub struct CheckName {
    pub naming: Naming,
    pub cutscene: DocId,
    pub cut: Option<u32>,
    pub name: String,
}

/// What the dialog begins with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct SuggestedName {
    /// What the name is for.
    pub about: String,
    pub name: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "CheckedCutsceneName")]
pub struct CheckedName {
    /// Why it can't be this one.
    pub refusal: Option<String>,
    /// It has this name already.
    pub is_same: bool,
    /// What scripts will call the cutscene.
    pub hint: Option<String>,
}

/// Whether the project or the game has a file.
fn is_file(project: &Project) -> Result<impl Fn(&VfsPath) -> bool + '_> {
    let files = &project.parts.get::<ProjectModel>()?.files;
    Ok(|path: &VfsPath| files.fs().exists(path))
}

/// The place of a cut in its cutscene.
fn place_of(content: &Content, cut: Option<u32>) -> Result<usize> {
    let place = cut.and_then(|cut| content.cuts.iter().position(|other| other.id == cut));
    place.ok_or_else(gone)
}

fn suggest(project: &Project, args: SuggestName) -> Result<SuggestedName> {
    let bank = project.parts.get::<CutsceneBank>()?;
    let cutscene = bank.cutscene(args.cutscene)?;
    if !args.naming.is_cut() {
        let name = match args.naming {
            Naming::RenameFile => cutscene.name.clone(),
            _ => bank.suggest_name(args.cutscene, is_file(project)?)?,
        };
        let key = match args.naming {
            Naming::RenameFile => "CUTSCENE_Name_Rename_File",
            Naming::PasteFile => "CUTSCENE_Name_Paste_File",
            Naming::StarterFile => "CUTSCENE_Name_Starter_File",
            _ => "CUTSCENE_Name_New_File",
        };
        return Ok(SuggestedName { about: words(project, key, &[&cutscene.name]), name });
    }
    let content = bank.content(args.cutscene)?;
    let place = place_of(content, args.cut)?;
    let cut = &content.cuts[place].name;
    let name = match args.naming {
        Naming::RenameCut => cut.clone(),
        _ => cuts::suggest_name(content, Some(place)),
    };
    let about = match args.naming {
        Naming::RenameCut => words(project, "CUTSCENE_Name_Rename_Cut", &[cut]),
        Naming::StarterCut => words(project, "CUTSCENE_Name_Starter_Cut", &[cut]),
        Naming::PasteCut => {
            let clip = copied_cut(project)?;
            words(project, "CUTSCENE_Name_Paste_Cut", &[&clip.cut.name, &clip.source_name, cut])
        }
        _ => words(project, "CUTSCENE_Name_New_Cut", &[cut]),
    };
    Ok(SuggestedName { about, name })
}

fn copied_cut(project: &Project) -> Result<std::sync::Arc<CutClip>> {
    let clip = project.parts.get::<CutsceneViews>()?.copied_cut.clone();
    clip.ok_or_else(|| AppError::refused(words(project, "CUTSCENE_Cut_Paste_None_TT", &[])))
}

fn refusal(
    project: &Project,
    naming: Naming,
    cutscene: DocId,
    cut: Option<u32>,
    name: &str,
) -> Result<Option<&'static str>> {
    let bank = project.parts.get::<CutsceneBank>()?;
    Ok(match naming {
        Naming::RenameFile => bank.rename_refusal(cutscene, name, is_file(project)?),
        Naming::NewFile | Naming::PasteFile | Naming::StarterFile => {
            bank.name_refusal(cutscene, name, is_file(project)?)
        }
        Naming::RenameCut => cuts::name_refusal(bank.content(cutscene)?, name, cut),
        Naming::NewCut | Naming::PasteCut | Naming::StarterCut => {
            cuts::name_refusal(bank.content(cutscene)?, name, None)
        }
    })
}

fn check(project: &Project, args: CheckName) -> Result<CheckedName> {
    let name = args.name.trim();
    Ok(match refusal(project, args.naming, args.cutscene, args.cut, name)? {
        Some(cuts::NO_CHANGE) => CheckedName { is_same: true, ..CheckedName::default() },
        Some(key) => CheckedName { refusal: Some(words(project, key, &[&name])), ..CheckedName::default() },
        None => {
            let id = event_id(name).filter(|_| !args.naming.is_cut());
            let hint = id.map(|id| words(project, "CUTSCENE_Name_Id", &[&id]));
            CheckedName { hint, ..CheckedName::default() }
        }
    })
}

/// The cuts that a new one can start from.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct CutsceneStarters {
    /// Before that `cutscene/templates/read` has to read the cutscenes.
    pub is_read: bool,
    /// The simplest first. Their number is their place here.
    pub starters: Vec<String>,
}

fn starters(project: &Project, _: OfView) -> Result<CutsceneStarters> {
    let Some(index) = project.parts.get::<CutsceneViews>()?.index() else { return Ok(CutsceneStarters::default()) };
    let aliases = &project.parts.get::<ProjectModel>()?.aliases;
    let label = |source: &starter::StarterSource| {
        let seconds = format!("{:.1}", source.duration as f32 / source.framerate);
        let (cutscene, cut) = (&source.cutscene, &source.cut);
        let text = words(
            project,
            "CUTSCENE_Starter_Source",
            &[cutscene, cut, &source.duration, &seconds, &source.other_actors],
        );
        match alias_of(aliases, cutscene) {
            Some(alias) => format!("{text}  {alias}"),
            None => text,
        }
    };
    Ok(CutsceneStarters { is_read: true, starters: index.starters.iter().map(label).collect() })
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "MakeNamedCutscene")]
pub struct MakeNamed {
    pub view: u32,
    pub naming: Naming,
    pub cutscene: DocId,
    pub cut: Option<u32>,
    pub name: String,
    /// The place of a starter in `cutscene/starters`.
    pub starter: Option<usize>,
}

/// Reads the cut of a starter and leaves its player and camera.
fn starter_of(cx: &TaskContext, starter: Option<usize>) -> Result<CutClip> {
    read_index(cx)?;
    let missing = |project: &Project| AppError::refused(words(project, "CUTSCENE_Starter_None", &[]));
    let (doc, cut) = cx.read(|project| {
        let index = project.parts.get::<CutsceneViews>()?.index().cloned();
        let source = index.as_ref().zip(starter).and_then(|(index, starter)| index.starters.get(starter));
        let source = source.ok_or_else(|| missing(project))?;
        let cutscene = project.parts.get::<CutsceneBank>()?.find(&source.cutscene).ok_or_else(|| missing(project))?;
        Ok((cutscene.doc, source.cut.clone()))
    })?;
    bank::open(cx, doc)?;
    cx.read(|project| {
        let bank = project.parts.get::<CutsceneBank>()?;
        let (name, content) = (&bank.cutscene(doc)?.name, bank.content(doc)?);
        let cut = content.cuts.iter().find(|other| other.name == cut).ok_or_else(|| missing(project))?;
        starter::strip(&cuts::copy_cut(content, doc, name, cut.id)?).ok_or_else(|| missing(project))
    })
}

fn make(cx: &TaskContext, args: &MakeNamed) -> Result<()> {
    let (view, cutscene, name) = (args.view, args.cutscene, args.name.trim());
    cx.read(|project| project.parts.get::<CutsceneViews>()?.get(view).map(drop))?;
    if args.naming.is_cut() {
        return make_cut(cx, args, name);
    }
    let made = match args.naming {
        Naming::NewFile => bank::add_blank(cx, view, cutscene, name)?,
        Naming::PasteFile => bank::paste(cx, view, cutscene, name)?,
        Naming::StarterFile => bank::add_starter(cx, view, cutscene, name, &starter_of(cx, args.starter)?)?,
        _ => match bank::rename(cx, view, cutscene, name)? {
            Some(made) => made,
            None => return Ok(()),
        },
    };
    cx.edit(|project| CutsceneViews::select_cutscene(project, view, made, Some(0)))
}

fn make_cut(cx: &TaskContext, args: &MakeNamed, name: &str) -> Result<()> {
    let (view, cutscene) = (args.view, args.cutscene);
    let starter = match args.naming {
        Naming::StarterCut => Some(starter_of(cx, args.starter)?),
        _ => None,
    };
    cx.edit(|project| {
        match refusal(project, args.naming, cutscene, args.cut, name)? {
            Some(cuts::NO_CHANGE) => return Ok(()),
            Some(key) => return Err(AppError::refused(words(project, key, &[&name]))),
            None => {}
        }
        if args.naming == Naming::RenameCut {
            let cut = args.cut.ok_or_else(gone)?;
            let rename = |content: &mut Content, _: crate::core::NewId| cuts::rename_cut(content, cut, name);
            return bank::edit(project, view, cutscene, "CUTSCENE_Cut_Rename", rename).map(drop);
        }
        let place = place_of(project.parts.get::<CutsceneBank>()?.content(cutscene)?, args.cut)? + 1;
        let clip = match (args.naming, starter) {
            (Naming::PasteCut, _) => Some(copied_cut(project)?),
            (_, starter) => starter.map(Into::into),
        };
        let key = match args.naming {
            Naming::PasteCut => "CUTSCENE_Cut_Paste",
            Naming::StarterCut => "CUTSCENE_Cut_Add_Starter",
            _ => "CUTSCENE_Cut_Add",
        };
        let target = project.parts.get::<CutsceneBank>()?.cutscene(cutscene)?.name.clone();
        let made = bank::edit(project, view, cutscene, key, |content, new_id| {
            Ok(match &clip {
                Some(clip) => cuts::paste_cut(content, (cutscene, &target), place, name, clip, new_id),
                None => cuts::add_cut(content, place, name, new_id),
            })
        })?;
        // Another cutscene can be shown meanwhile
        let is_shown = project.parts.get::<CutsceneViews>()?.get(view)?;
        let is_shown = is_shown.cutscene(project.parts.get()?).is_some_and(|shown| shown.doc == cutscene);
        match made.filter(|_| is_shown) {
            Some((cut, _)) => CutsceneViews::select_cut(project, view, cut),
            None => Ok(()),
        }
    })
}
