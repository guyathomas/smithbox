//! The check of models before they are saved (`ModelCheck.cs`, `ModelSaveCheckWindow.cs`).

use sb_contract::{DocId, Project, ProjectType, Registry, Result};
use sb_edit::Edit;
use sb_project::project_model::ProjectModel;
use sb_settings::{Localization, Settings};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::rules::{check, Place, Severity};
use crate::model_core::{is_written, pending_model, ModelBank, ModelDoc, ModelViews, ObjectKind};
use crate::model_edits::OfModel;

pub(super) fn register(r: &mut Registry) {
    r.query("model/check", check_models);
    r.query("model/check/places", find_places);
    r.task("model/save", |cx, args: OfModel| sb_edit::save(&cx, |project| pending_model(project, args.model)));
}

/// The models to look at: these, or without them those that a save of the view, or without a view of everything, would write
/// because they have changes or the settings say so.
#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "ModelsToCheck")]
pub struct ToCheck {
    pub view: Option<u32>,
    /// Closed ones are left out.
    pub models: Option<Vec<DocId>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "CheckedModels")]
pub struct Checked {
    /// The models that were looked at.
    pub models: Vec<DocId>,
    /// Errors first, then by model.
    pub problems: Vec<Problem>,
    /// Whether one of them stops a save, as the settings say.
    pub stops_save: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "ModelProblem")]
pub struct Problem {
    pub severity: Severity,
    pub model: DocId,
    pub model_name: String,
    /// What to select. Null when it is the model.
    pub object: Option<u32>,
    pub object_name: String,
    pub text: String,
}

fn check_models(project: &Project, args: ToCheck) -> Result<Checked> {
    let (bank, views) = (project.parts.get::<ModelBank>()?, project.parts.get::<ModelViews>()?);
    let documents = project.documents();
    let docs: Vec<&ModelDoc> = match (args.models, args.view) {
        (Some(models), _) => models.into_iter().filter_map(|model| bank.doc(model)).collect(),
        (None, Some(view)) => {
            let shown = views.get(view)?.model().and_then(|model| bank.doc(model));
            shown.filter(|doc| is_written(project, doc)).into_iter().collect()
        }
        (None, None) => bank.docs().filter(|doc| documents.is_unsaved(doc.id)).collect(),
    };
    let words = project.shared.get::<Localization>();
    let is_flver0 = project.parts.get::<ProjectModel>()?.descriptor.project_type == ProjectType::DES;
    let mut found = Vec::new();
    for doc in &docs {
        found.extend(check(doc.flver(), is_flver0).into_iter().map(|finding| (*doc, finding)));
    }
    found.sort_by(|(doc, a), (other, b)| {
        (a.severity, &doc.name, doc.id.0, a.issue.order()).cmp(&(b.severity, &other.name, other.id.0, b.issue.order()))
    });
    let problems: Vec<_> = found
        .into_iter()
        .map(|(doc, finding)| {
            let (object, object_name) = name(&words, doc, finding.place);
            Problem {
                severity: finding.severity,
                model: doc.id,
                model_name: doc.name.clone(),
                object,
                object_name,
                text: finding.issue.text(&words),
            }
        })
        .collect();
    let on_warnings = project.shared.get::<Settings>().model_editor.ModelEditor_SaveCheck_Stop_On_Warnings;
    let stops_save = problems.iter().any(|problem| match problem.severity {
        Severity::Error => true,
        Severity::Warning => on_warnings,
        Severity::Info => false,
    });
    Ok(Checked { models: docs.iter().map(|doc| doc.id).collect(), problems, stops_save })
}

/// What problems are about. Null when it is the model.
#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "ModelProblemPlace")]
pub struct ProblemPlace {
    pub model: DocId,
    pub object: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "ModelProblemViews")]
pub struct ProblemViews {
    /// For each the view where it can be selected. Null when none shows the model, or the object is gone.
    pub views: Vec<Option<u32>>,
    pub docs: Vec<DocId>,
}

fn find_places(project: &Project, places: Vec<ProblemPlace>) -> Result<ProblemViews> {
    let (bank, views) = (project.parts.get::<ModelBank>()?, project.parts.get::<ModelViews>()?);
    let view_of = |place: &ProblemPlace| {
        bank.doc(place.model)?.place(place.object?)?;
        views.showing(place.model)
    };
    let mut docs: Vec<_> = places.iter().map(|place| place.model).collect();
    docs.dedup();
    Ok(ProblemViews { views: places.iter().map(view_of).collect(), docs })
}

fn name(words: &Localization, doc: &ModelDoc, place: Place) -> (Option<u32>, String) {
    let flver = doc.flver();
    let object = |kind, index: usize| doc.objects(kind).get(index).copied();
    match place {
        Place::Model => (None, words.get("MODEL_SaveCheck_Object_Model").to_owned()),
        Place::Mesh(index) => (object(ObjectKind::Mesh, index), words.format("MODEL_SaveCheck_Object_Mesh", &[&index])),
        Place::Node(index) => {
            let name = words.format("MODEL_SaveCheck_Object_Node", &[&index, &flver.nodes[index].name]);
            (object(ObjectKind::Node, index), name)
        }
        Place::Dummy(index) => {
            let name = words.format("MODEL_SaveCheck_Object_Dummy", &[&index, &flver.dummies[index].reference_id]);
            (object(ObjectKind::Dummy, index), name)
        }
        Place::Skeletons => {
            (object(ObjectKind::Skeletons, 0), words.get("MODEL_SaveCheck_Object_Skeleton_Set").to_owned())
        }
    }
}
