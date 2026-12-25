//! Dummies by their reference IDs (`ModelDummyTool.cs`). Time act events, params and effects find dummies by these.

use std::collections::HashSet;

use sb_contract::{Action, AppError, Project, Registry, Result};
use sb_edit::Edit;
use sb_settings::Localization;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::{need_shown, shown};
use crate::model_core::{history, text, ModelDoc, ModelViews, ObjectKind};
use crate::model_edits::{EditFields, FieldEdit};
use crate::ui_lists::{select_objects, RefIds};

pub(super) fn register(r: &mut Registry) {
    r.query("model/dummies/state", state);
    r.edit("model/dummies/select", select);
    r.query("model/dummies/plan", |project, change: Change| match shown(project, change.view)? {
        Some(doc) => planned(project, doc, &change).map(|(_, planned)| Some(planned)),
        None => Ok(None),
    });
    r.edit("model/dummies/change", change);
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "ModelDummiesOf")]
pub struct Of {
    pub view: u32,
    /// Reference IDs as numbers and ranges.
    pub ids: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "ModelDummyState")]
pub struct DummyState {
    pub count: usize,
    /// How many have one of the IDs that were asked for.
    pub matching: usize,
    pub selected: usize,
    /// The reference IDs of the selected ones, each once.
    pub selected_ids: Vec<i16>,
}

/// With their reference IDs, in the order of the model.
fn all(doc: &ModelDoc) -> impl Iterator<Item = (u32, i16)> + '_ {
    let ids = doc.flver().dummies.iter().map(|dummy| dummy.reference_id);
    doc.objects(ObjectKind::Dummy).iter().copied().zip(ids)
}

fn with_ids(doc: &ModelDoc, ids: &str) -> Vec<(u32, i16)> {
    RefIds::parse(ids).map_or(Vec::new(), |ids| all(doc).filter(|(_, id)| ids.contains((*id).into())).collect())
}

fn selected(project: &Project, view: u32, doc: &ModelDoc) -> Result<Vec<(u32, i16)>> {
    let view = project.parts.get::<ModelViews>()?.get(view)?;
    Ok(all(doc).filter(|(object, _)| view.is_selected(*object)).collect())
}

fn state(project: &Project, args: Of) -> Result<Option<DummyState>> {
    let Some(doc) = shown(project, args.view)? else { return Ok(None) };
    let selected = selected(project, args.view, doc)?;
    let mut selected_ids = Vec::new();
    for (_, id) in &selected {
        if !selected_ids.contains(id) {
            selected_ids.push(*id);
        }
    }
    let matching = with_ids(doc, &args.ids).len();
    let count = doc.flver().dummies.len();
    Ok(Some(DummyState { count, matching, selected: selected.len(), selected_ids }))
}

/// Selects the dummies with these reference IDs, and nothing else. Without one nothing changes.
fn select(project: &mut Project, args: Of) -> Result<()> {
    let objects: Vec<_> =
        with_ids(need_shown(project, args.view)?, &args.ids).into_iter().map(|(object, _)| object).collect();
    match objects[..] {
        [] => Ok(()),
        _ => select_objects(project, args.view, &objects),
    }
}

/// Which dummies to change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind")]
#[ts(rename = "ModelDummyTargets")]
pub enum Targets {
    Selected,
    /// Those with one of these reference IDs.
    WithIds {
        ids: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(rename = "ModelDummyOperation")]
pub enum Operation {
    Offset,
    Set,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, TS)]
#[ts(rename = "ChangeDummyIds")]
pub struct Change {
    pub view: u32,
    pub targets: Targets,
    pub operation: Operation,
    pub value: i32,
}

/// What a change is going to do.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "ModelDummyPlan")]
pub struct Planned {
    pub targets: usize,
    pub changes: usize,
    /// Some of the changes, as old and new ID.
    #[ts(type = "Array<[number, number]>")]
    pub examples: Vec<(i16, i64)>,
    /// How many can't have their new ID. Nothing can be changed then.
    pub out_of_range: usize,
    /// How many of the new IDs other dummies have. The games group dummies that way.
    pub shared: usize,
}

fn planned(project: &Project, doc: &ModelDoc, change: &Change) -> Result<(Vec<(u32, i64)>, Planned)> {
    let targets = match &change.targets {
        Targets::Selected => selected(project, change.view, doc)?,
        Targets::WithIds { ids } => with_ids(doc, ids),
    };
    let new_id = |id: i16| match change.operation {
        Operation::Offset => i64::from(id) + i64::from(change.value),
        Operation::Set => change.value.into(),
    };
    let changes = targets.iter().map(|(object, id)| (*object, *id, new_id(*id)));
    let changes: Vec<_> = changes.filter(|(_, old, new)| i64::from(*old) != *new).collect();
    let mut examples = Vec::new();
    for (_, old, new) in &changes {
        if examples.len() < 4 && !examples.contains(&(*old, *new)) {
            examples.push((*old, *new));
        }
    }
    let objects: HashSet<u32> = targets.iter().map(|(object, _)| *object).collect();
    let others: HashSet<i64> =
        all(doc).filter(|(object, _)| !objects.contains(object)).map(|(_, id)| id.into()).collect();
    let new_ids: HashSet<i64> = changes.iter().map(|(_, _, new)| *new).collect();
    let planned = Planned {
        targets: targets.len(),
        changes: changes.len(),
        examples,
        out_of_range: changes.iter().filter(|(_, _, new)| i16::try_from(*new).is_err()).count(),
        shared: new_ids.intersection(&others).count(),
    };
    Ok((changes.into_iter().map(|(object, _, new)| (object, new)).collect(), planned))
}

/// One step in the history of the view. Gives how many it changed.
fn change(project: &mut Project, change: Change) -> Result<usize> {
    // Before the step is made, or it goes by a value that is only shown
    project.take_back()?;
    let doc = need_shown(project, change.view)?;
    let (changes, planned) = planned(project, doc, &change)?;
    if planned.out_of_range > 0 {
        return Err(AppError::refused(text(project, "MODEL_Dummy_Tool_Out_Of_Range", &[&planned.out_of_range])));
    }
    let edits = changes.iter().map(|(object, new)| FieldEdit::set_field(*object, "ReferenceID", *new as i16)).collect();
    let Some(action) = EditFields::new(project, doc.id, edits)? else { return Ok(0) };
    let name = project.shared.get::<Localization>().format("MODEL_Dummy_History_Change", &[&changes.len()]);

    let action: Box<dyn Action> = Box::new(action.named(name));
    project.execute(history(change.view), action)?;
    Ok(changes.len())
}
