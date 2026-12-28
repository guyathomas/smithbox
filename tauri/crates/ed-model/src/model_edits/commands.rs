use sb_contract::list::SelectMode;
use sb_contract::{Action, AppError, Changes, DocId, Project, Registry, Result, TaskContext};
use sb_edit::Edit;
use sb_io::Vector3;
use sb_settings::Localization;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::add::{new_bone, new_dummy_in, new_material};
use super::describe::name_object;
use super::fields::gone;
use super::objects::{listed, DeleteObjects, DuplicateObjects, Move, ReorderObject};
use super::transform::{attach, has_transform, movable, pull_to_in, reparent};
use crate::model_core::{
    self, history, reload_from_disk, revert_to_vanilla, show_model, text, ModelBank, ModelList, ModelViews,
};

pub fn register(r: &mut Registry) {
    r.query("model/views", views);
    r.query("model/view/state", state);
    r.edit("model/view/open", |project, (): ()| ModelViews::open(project));
    r.edit("model/view/restore", |project, (): ()| ModelViews::restore(project));
    r.edit("model/view/close", |project, args: OfView| ModelViews::close(project, args.view));
    r.edit("model/view/activate", |project, args: OfView| ModelViews::activate(project, args.view));
    r.edit("model/view/select", |project, args: SelectObjects| {
        ModelViews::select(project, args.view, &args.objects, args.mode)
    });
    r.edit("model/view/unload", |project, args: OfView| ModelViews::unload(project, args.view));
    r.edit("model/forget", |project, args: OfModel| ModelViews::forget_parked(project, args.model));

    r.task("model/models", |cx, args: OfFile| model_core::models_in(&cx, args.file));
    r.task("model/view/load", |cx, args: LoadModel| show_model(&cx, args.view, args.file, &args.name));
    r.task("model/view/revert", |cx, args: OfView| revert_to_vanilla(&cx, args.view));
    r.task("model/view/reload", |cx, args: OfView| reload_from_disk(&cx, args.view));
    r.task("model/index-sidecars", |cx: TaskContext, args: OfList| model_core::index_sidecars(&cx, args.list));

    r.edit("model/object/add-dummy", |project, args: AddDummy| {
        with_model(project, args.view, |project, model, selected| {
            let point = args.point.map(vector).unwrap_or_else(|| crate::scene::dummy_point(project, args.view));
            Ok(boxed(Some(new_dummy_in(
                project,
                model,
                selected,
                point,
                project.parts.get::<ModelViews>()?.get(args.view)?.display_rotation(),
            )?)))
        })
    });
    r.edit("model/object/add-bone", |project, args: OfView| {
        with_model(project, args.view, |project, model, selected| Ok(boxed(Some(new_bone(project, model, selected)?))))
    });
    r.edit("model/object/add-material", |project, args: OfView| {
        with_model(project, args.view, |project, model, selected| {
            Ok(boxed(Some(new_material(project, model, selected)?)))
        })
    });
    r.edit("model/object/duplicate", |project, args: OfObjects| {
        with_objects(project, &args, |project, model, objects| {
            any(project, boxed(DuplicateObjects::new(project, model, objects)?))
        })
    });
    r.edit("model/object/delete", |project, args: OfObjects| {
        with_objects(project, &args, |project, model, objects| {
            any(project, boxed(DeleteObjects::new(project, model, objects)?))
        })
    });
    r.edit("model/object/move", |project, args: MoveObject| {
        with_objects(project, &args.objects, |project, model, objects| {
            match listed(project.parts.get::<ModelBank>()?.open(model)?, objects)[..] {
                [object] => Ok(boxed(ReorderObject::new(project, model, object, args.to)?)),
                [] => Err(nothing_selected(project)),
                _ => Err(AppError::refused(text(project, "MODEL_Action_Order_Map_Object_Error", &[]))),
            }
        })
    });
    r.edit("model/object/reparent", |project, args: SetBone| {
        with_model(project, args.view, |project, model, _| Ok(boxed(reparent(project, model, args.object, args.bone)?)))
    });
    r.edit("model/object/attach", |project, args: SetBone| {
        with_model(project, args.view, |project, model, _| Ok(boxed(attach(project, model, args.object, args.bone)?)))
    });
    r.edit("model/object/pull", |project, args: PullObjects| {
        let point = vector(args.point);
        with_objects(project, &args.objects, |project, model, objects| {
            // Nothing to do when they are there already
            match movable(project.parts.get::<ModelBank>()?.open(model)?, objects)[..] {
                [] => Err(nothing_selected(project)),
                _ => pull_to_in(
                    project,
                    model,
                    objects,
                    point,
                    project.parts.get::<ModelViews>()?.get(args.objects.view)?.display_rotation(),
                    |_| None,
                ),
            }
        })
    });
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "OfModelView")]
pub struct OfView {
    pub view: u32,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub struct OfModel {
    pub model: DocId,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "OfModelList")]
pub struct OfList {
    pub list: ModelList,
}

/// A file with models, by its id.
#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "OfModelFile")]
pub struct OfFile {
    pub file: u32,
}

/// Shows a model in a view. The answer is null when the view was told to show another one meanwhile.
#[derive(Debug, Clone, Deserialize, TS)]
pub struct LoadModel {
    pub view: u32,
    pub file: u32,
    pub name: String,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "SelectModelObjects")]
pub struct SelectObjects {
    pub view: u32,
    /// Objects that are gone are left out.
    pub objects: Vec<u32>,
    pub mode: SelectMode,
}

/// The objects that an edit is for: these, or without them those that the view has selected.
#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "OfModelObjects")]
pub struct OfObjects {
    pub view: u32,
    pub objects: Option<Vec<u32>>,
}

/// With one dummy selected, the new one goes to its group and place. Otherwise it follows the one bone that is selected.
#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub struct AddDummy {
    pub view: u32,
    /// Where it goes without either, in the space of the viewport.
    pub point: Option<[f32; 3]>,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "MoveModelObject")]
pub struct MoveObject {
    #[serde(flatten)]
    pub objects: OfObjects,
    pub to: Move,
}

/// Gives a bone or dummy another parent bone, or a dummy another bone to follow. Null for none.
#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "SetModelBone")]
pub struct SetBone {
    pub view: u32,
    pub object: u32,
    pub bone: Option<u32>,
}

/// Moves objects together so that their middle is at the point, in the space of the viewport.
#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "PullModelObjects")]
pub struct PullObjects {
    #[serde(flatten)]
    pub objects: OfObjects,
    pub point: [f32; 3],
}

/// An open view.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "ModelViewInfo")]
pub struct ViewInfo {
    pub view: u32,
    /// The one that links use.
    pub active: bool,
    /// The model it shows or loads.
    pub shown: Option<String>,
}

/// What a view shows. It changes with every `view-changed` of the view, and with its `docs`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "ModelViewState")]
pub struct ViewState {
    pub view: u32,
    pub model: Option<ShownModel>,
    pub loading: Option<LoadingModel>,
    /// In the order they were selected.
    pub selection: Vec<u32>,
    /// What the only selected object is called.
    pub selected_name: Option<String>,
    pub root_selected: bool,
    pub can_pull: bool,
    /// The models it showed before that keep their history, the last one at the end.
    pub parked: Vec<ParkedModel>,
    pub version: u32,
    pub docs: Vec<DocId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct ShownModel {
    pub model: DocId,
    pub file: u32,
    pub name: String,
    pub unsaved: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct LoadingModel {
    pub file: u32,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct ParkedModel {
    #[serde(flatten)]
    pub model: ShownModel,
    /// Its undo and redo steps.
    pub steps: usize,
}

fn views(project: &Project, (): ()) -> Result<Vec<ViewInfo>> {
    let (views, bank) = (project.parts.get::<ModelViews>()?, project.parts.get::<ModelBank>()?);
    let name = |view: &model_core::ModelView| match view.loading() {
        Some(loading) => Some(loading.name.clone()),
        None => Some(bank.doc(view.model()?)?.name.clone()),
    };
    let info = |(number, view)| ViewInfo { view: number, active: number == views.active(), shown: name(view) };
    Ok(views.open_views().map(info).collect())
}

fn state(project: &Project, args: OfView) -> Result<ViewState> {
    let (view, bank) = (project.parts.get::<ModelViews>()?.get(args.view)?, project.parts.get::<ModelBank>()?);
    let documents = project.documents();
    let shown = |model: DocId| {
        let doc = bank.doc(model)?;
        let unsaved = documents.is_unsaved(model);
        Some(ShownModel { model, file: doc.container, name: doc.name.clone(), unsaved })
    };
    let loading = view.loading();
    let doc = view.model().and_then(|model| bank.doc(model));
    let selected_name = match (view.selection(), doc) {
        ([object], Some(doc)) => Some(name_object(&project.shared.get::<Localization>(), doc, *object)),
        _ => None,
    };
    let parked = view.parked().iter();
    Ok(ViewState {
        view: args.view,
        model: view.model().and_then(shown),
        loading: loading.map(|loading| LoadingModel { file: loading.container, name: loading.name.clone() }),
        selection: view.selection().to_vec(),
        selected_name,
        root_selected: view.root_selected(),
        can_pull: doc.is_some_and(|doc| view.selection().iter().any(|&object| has_transform(doc, object))),
        parked: parked.filter_map(|p| Some(ParkedModel { model: shown(p.model)?, steps: p.steps() })).collect(),
        version: project.version(),
        docs: view.model().into_iter().chain(view.parked().iter().map(|parked| parked.model)).collect(),
    })
}

fn boxed<A: Action + 'static>(action: Option<A>) -> Option<Box<dyn Action>> {
    action.map(|action| Box::new(action) as Box<dyn Action>)
}

/// Runs an action on the model of a view, made from what is selected there. Null when there is nothing to do.
pub(crate) fn with_model(
    project: &mut Project,
    view: u32,
    action: impl FnOnce(&Project, DocId, &[u32]) -> Result<Option<Box<dyn Action>>>,
) -> Result<Option<Changes>> {
    // Before the action is made, or it takes a value that is only shown for the old one
    project.take_back()?;
    let shown = project.parts.get::<ModelViews>()?.get(view)?;
    let model = shown.model().ok_or_else(|| AppError::not_found("The view shows no model"))?;
    let action = action(project, model, shown.selection())?;
    action.map(|action| project.execute(history(view), action)).transpose()
}

fn with_objects(
    project: &mut Project,
    args: &OfObjects,
    action: impl FnOnce(&Project, DocId, &[u32]) -> Result<Option<Box<dyn Action>>>,
) -> Result<Option<Changes>> {
    with_model(project, args.view, |project, model, selected| {
        let doc = project.parts.get::<ModelBank>()?.open(model)?;
        let objects: Vec<u32> = match &args.objects {
            Some(objects) => objects.iter().copied().filter(|object| doc.place(*object).is_some()).collect(),
            None => selected.to_vec(),
        };
        if objects.is_empty() {
            return Err(match &args.objects {
                Some(objects) if !objects.is_empty() => gone(),
                _ => nothing_selected(project),
            });
        }
        action(project, model, &objects)
    })
}

/// None of the objects can be edited this way.
fn any(project: &Project, action: Option<Box<dyn Action>>) -> Result<Option<Box<dyn Action>>> {
    action.map(Some).ok_or_else(|| nothing_selected(project))
}

pub(crate) fn nothing_selected(project: &Project) -> AppError {
    AppError::refused(text(project, "MODEL_Tools_Log_No_Object_Selected", &[]))
}

fn vector([x, y, z]: [f32; 3]) -> Vector3 {
    Vector3::new(x, y, z)
}
