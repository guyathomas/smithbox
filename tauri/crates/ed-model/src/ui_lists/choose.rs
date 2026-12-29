//! Choosing a file and one of its models (`SelectModel` and `LoadModel` of `ModelSourceList.cs`, `ProcessPendingLoad` of
//! `ModelFileList.cs`, `ModelCommandQueue.cs`).

use std::panic::{catch_unwind, resume_unwind, AssertUnwindSafe};

use sb_contract::event::ViewChange;
use sb_contract::list::SelectMode;
use sb_contract::{AppError, DocId, Project, ProjectType, Registry, Result, TaskContext};
use sb_project::project_model::ProjectModel;
use sb_settings::{Localization, Settings};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::contents::reveal;
use crate::model_core::{models_in, show_checked, text, ModelBank, ModelList, ModelViews, ObjectKind};
use crate::model_edits::OfView;

pub(super) fn register(r: &mut Registry) {
    r.query("model/view/file", file);
    r.task("model/view/choose", |cx, args: ChooseModel| choose(&cx, &args));
}

/// Lists the models of a file in a view, and loads one of them. The answer is null when it loads none.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct ChooseModel {
    pub view: u32,
    pub file: u32,
    pub load: Wanted,
    // Present on a choice handed to the UI by the project. History and double-clicks also choose files directly.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub request: Option<u32>,
}

/// Which model of a file to load.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
#[ts(rename = "WantedModel")]
pub enum Wanted {
    None,
    /// The first one, if the settings say so or there is only one. Nothing when the view shows one of the file.
    First,
    Named {
        name: String,
        /// The first one when there is none with the name.
        or_first: bool,
    },
}

/// What to select in a model, for a link or a search.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Target {
    /// The root, which stands for the header.
    Root,
    /// An object by its place. The id comes first, when it is still that of an object of the kind.
    Object { kind: ObjectKind, index: usize, id: Option<u32> },
}

/// The file that a view lists the models of. It changes with every `view-changed` of the view, and when files are saved.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ViewedFile {
    pub file: Option<ModelFileInfo>,
    /// Null until they are read, and when they can't be.
    pub models: Option<Vec<String>>,
    /// Why they can't be read.
    pub error: Option<String>,
    /// What a click or a link wants the view to choose: the page starts the task for it.
    pub asked: Option<ChooseModel>,
    /// Whether the game has assets. Older ones have objects in their place.
    pub has_assets: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct ModelFileInfo {
    pub id: u32,
    pub name: String,
    pub path: String,
    /// The first list that has it.
    pub list: Option<ModelList>,
}

fn file(project: &Project, args: OfView) -> Result<ViewedFile> {
    let (page, bank) = (&project.parts.get::<ModelViews>()?.get(args.view)?.page, project.parts.get::<ModelBank>()?);
    let game = project.parts.get::<ProjectModel>()?.descriptor.project_type;
    let info = |id: u32| {
        let file = bank.container(id).ok()?;
        let list = ModelList::ALL.into_iter().find(|list| bank.list(*list).any(|file| file.id == id));
        Some(ModelFileInfo { id, name: file.name.clone(), path: file.path.as_str().to_owned(), list })
    };
    Ok(ViewedFile {
        file: page.file.and_then(info),
        models: page.models.as_ref().and_then(|models| models.as_ref().ok().cloned()),
        error: page.models.as_ref().and_then(|models| models.as_ref().err().cloned()),
        asked: page.asked.clone(),
        has_assets: matches!(
            game,
            ProjectType::ER | ProjectType::AC6 | ProjectType::NR | ProjectType::DB | ProjectType::DB_NT
        ),
    })
}

fn choose(cx: &TaskContext, args: &ChooseModel) -> Result<Option<DocId>> {
    let (view, file) = (args.view, args.file);
    let Some(request) = cx.edit(|project| {
        let views = project.parts.get::<ModelViews>()?;
        if args.request.is_some() && views.get(view).ok().and_then(|view| view.page.asked.as_ref()) != Some(args) {
            // An older answer to model/view/file, even for the same file or a reopened view.
            return Ok(None);
        }
        project.parts.get::<ModelBank>()?.container(file)?;
        let request = args.request.unwrap_or_else(|| project.new_id());
        let page = ModelViews::page_mut(project, view)?;
        if args.request.is_none() {
            page.target = None;
        }
        page.asked = None;
        page.choosing = Some(request);
        list_file(project, view, file)?;
        Ok(Some(request))
    })?
    else {
        return Ok(None);
    };
    let current = |project: &Project| {
        project
            .parts
            .get::<ModelViews>()
            .and_then(|views| views.get(view))
            .is_ok_and(|view| view.page.choosing == Some(request))
    };
    // A cancelled or failed read must release the request too. As in read_then, propagate any panic
    // only after cleanup, outside the project lock.
    let read = catch_unwind(AssertUnwindSafe(|| read_choice(cx, args, &current)));
    let (result, panic) = match read {
        Ok(result) => (result.and_then(|model| cx.check().map(|()| model)), None),
        Err(panic) => (Ok(None), Some(panic)),
    };
    let done = cx.uncancellable().edit(|project| {
        if !current(project) {
            return Ok(None);
        }
        let page = ModelViews::page_mut(project, view)?;
        page.choosing = None;
        let target = page.target.take();
        let Some(model) = result? else { return Ok(None) };
        if project.parts.get::<ModelViews>()?.get(view)?.model() != Some(model) {
            return Ok(None);
        }
        if let Some(target) = target {
            select(project, view, target)?;
        }
        Ok(Some(model))
    });
    if let Some(panic) = panic {
        resume_unwind(panic);
    }
    done
}

fn read_choice(cx: &TaskContext, args: &ChooseModel, current: &impl Fn(&Project) -> bool) -> Result<Option<DocId>> {
    let &ChooseModel { view, file, ref load, .. } = args;
    let read = models_in(cx, file);
    let names = cx.edit(|project| {
        if !current(project) {
            return Ok(None);
        }
        let page = ModelViews::page_mut(project, view)?;
        page.models = Some(read.clone().map_err(|error| error.message));
        ModelViews::emit(project, view, ViewChange::Active);
        read.map(Some)
    })?;
    let Some(names) = names else { return Ok(None) };

    let name = cx.read(|project| {
        let has_one = || super::shown(project, view).map(|model| model.is_some_and(|model| model.container == file));
        let takes_first = project.shared.get::<Settings>().model_editor.ModelEditor_Files_AutoLoadFirstEntry;
        Ok(match load {
            Wanted::None => None,
            // Loading it again would lose its history
            Wanted::First if has_one()? => None,
            Wanted::First => names.first().filter(|_| takes_first || names.len() == 1),
            Wanted::Named { name, or_first } => {
                let found = names.iter().find(|other| other.eq_ignore_ascii_case(name));
                found.or_else(|| names.first().filter(|_| *or_first))
            }
        })
    })?;
    let Some(name) = name else {
        return match load {
            Wanted::Named { name, .. } => {
                Err(AppError::not_found(cx.shared().get::<Localization>().format("MODEL_Link_No_Model", &[name])))
            }
            Wanted::None | Wanted::First => Ok(None),
        };
    };
    show_checked(
        cx,
        view,
        file,
        name,
        false,
        |project| {
            if current(project) {
                Ok(())
            } else {
                Err(AppError::cancelled())
            }
        },
    )
}

/// Makes the page start [`choose`]. The file is the chosen one at once.
pub(super) fn ask(project: &mut Project, view: u32, file: u32, load: Wanted) -> Result<()> {
    let request = Some(project.new_id());
    let page = ModelViews::page_mut(project, view)?;
    page.target = None;
    page.jump = None;
    page.choosing = None;
    page.asked = Some(ChooseModel { view, file, load, request });
    list_file(project, view, file)
}

fn list_file(project: &mut Project, view: u32, file: u32) -> Result<()> {
    let page = ModelViews::page_mut(project, view)?;
    if page.file.replace(file) != Some(file) {
        page.models = None;
    }
    ModelViews::emit(project, view, ViewChange::Active);
    Ok(())
}

/// Shows a model, and an object of it or the root, in the view that has it, or else in this one. The page then loads the model when it isn't
/// shown (`Jump` of `ModelQueryRunner.cs`).
pub(crate) fn go_to(project: &mut Project, view: u32, (file, name): (u32, &str), target: Option<Target>) -> Result<()> {
    let (bank, views) = (project.parts.get::<ModelBank>()?, project.parts.get::<ModelViews>()?);
    let open = bank.find(file, name).map(|model| model.id);
    let showing = open.and_then(|model| views.showing(model));
    let view = showing.or_else(|| views.keeping(open?)).unwrap_or(view);
    if target.is_some() {
        ModelViews::activate(project, view)?;
    }
    let views = project.parts.get::<ModelViews>()?;
    let shown = views.get(view)?;
    if showing.is_some() && shown.loading().is_none() && shown.page.asked.is_none() && shown.page.choosing.is_none() {
        list_file(project, view, file)?;
        return target.map_or(Ok(()), |target| select(project, view, target));
    }
    ask(project, view, file, Wanted::Named { name: name.to_owned(), or_first: false })?;
    ModelViews::page_mut(project, view)?.target = target;
    Ok(())
}

fn select(project: &mut Project, view: u32, target: Target) -> Result<()> {
    let Some(model) = super::shown(project, view)? else { return Err(AppError::not_found("The view shows no model")) };
    let Target::Object { kind, index, id } = target else {
        let root = model.id.0;
        ModelViews::page_mut(project, view)?.clicked = Some(root);
        return ModelViews::select_link(project, view, root);
    };
    let same = id.filter(|id| model.index(kind, *id).is_some());
    let object = same.or_else(|| model.objects(kind).get(index).copied());
    let missing = || AppError::not_found(text(project, "MODEL_Link_No_Object", &[&index]));
    let object = object.ok_or_else(missing)?;
    ModelViews::page_mut(project, view)?.clicked = Some(object);
    ModelViews::select_link(project, view, object)?;
    reveal(project, view, Some(object)).map(drop)
}

/// Selects objects of the model that the view shows, and opens what the first one is under.
pub(crate) fn select_objects(project: &mut Project, view: u32, objects: &[u32]) -> Result<()> {
    ModelViews::select(project, view, objects, SelectMode::Replace)?;
    reveal(project, view, objects.first().copied()).map(drop)
}

/// Follows a link, which is what comes after `model/`, in the active view: `load/<file>`, then maybe the kind of file, the map and
/// the model in the file; or `select/<kind>/<index>`.
pub fn navigate(project: &mut Project, command: &[&str]) -> Result<()> {
    let view = project.parts.get::<ModelViews>()?.active();
    match command {
        ["load", rest @ ..] if !rest.is_empty() => {
            let (file, load) = asked(project, rest)?;
            ask(project, view, file, load)
        }
        ["select", kind, index, ..] => {
            let kind = match *kind {
                "dummy" => ObjectKind::Dummy,
                "node" => ObjectKind::Node,
                "mesh" => ObjectKind::Mesh,
                "material" => ObjectKind::Material,
                kind => return Err(AppError::invalid(format!("There are no objects of the kind {kind}"))),
            };
            let wrong = |_| AppError::invalid(text(project, "MODEL_Command_Invalid_Select_Index", &[index]));
            let target = Target::Object { kind, index: index.parse().map_err(wrong)?, id: None };
            let shown = project.parts.get::<ModelViews>()?.get(view)?;
            if shown.loading().is_some() || shown.page.asked.is_some() || shown.page.choosing.is_some() {
                ModelViews::page_mut(project, view)?.target = Some(target);
                return Ok(());
            }
            select(project, view, target)
        }
        _ => Err(AppError::unsupported(format!("There is no \"model/{}\"", command.join("/")))),
    }
}

/// Which file and model a link means (`HandleLoadCommand`).
fn asked(project: &Project, link: &[&str]) -> Result<(u32, Wanted)> {
    let bank = project.parts.get::<ModelBank>()?;
    let list = link.get(1).and_then(|kind| ModelList::from_link(kind));
    let find = |name: &str| {
        let is_it = |file: &&crate::model_core::ModelContainer| file.name.eq_ignore_ascii_case(name);
        match list {
            Some(list) => bank.list(list).find(is_it),
            None => bank.containers().find(is_it),
        }
    };
    // All map pieces of a map of Dark Souls II are in one file, which is called like the map
    let map = link.get(2).filter(|_| list == Some(ModelList::MapPieces));
    let file = find(link[0]).or_else(|| map.and_then(|map| find(map)));
    let file = file.ok_or_else(|| AppError::not_found(text(project, "MODEL_Link_No_File", &[&link[0]])))?;
    let game = project.parts.get::<ProjectModel>()?.descriptor.project_type;
    let model = link.get(3).filter(|_| matches!(game, ProjectType::DS2 | ProjectType::DS2S)).unwrap_or(&link[0]);
    let load = Wanted::Named { name: (*model).to_owned(), or_first: link.len() < 4 };
    Ok((file.id, load))
}
