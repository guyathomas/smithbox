//! Model commands identify entries by index in the captured NVA. Model IDs are not unique
//! in all shipped maps. Duplicating into a slot preserves its NameID and binder file IDs.

use super::{
    data::{Edited, Source},
    display::{point, xyz},
    operation,
};
use sb_contract::{AppError, Result, TaskContext};
use sb_navmesh::nav_model::{edit, NavigationMap, NavmeshSet};
use sb_settings::Localization;
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, sync::Arc};
use ts_rs::TS;

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Model {
    pub id: i32,
    pub n: usize,
    pub o: Option<usize>,
    pub quarters: Vec<usize>,
    pub placeholder: bool,
    pub slot: bool,
    pub removable: bool,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Roster {
    pub game: String,
    pub can_add_error: Option<String>,
    pub models: Vec<Model>,
    pub has_nvc: bool,
    pub mesh_links: bool,
    pub costs: bool,
    pub max_gates: usize,
    #[serde(skip)]
    #[ts(skip)]
    pub gate_warnings: [super::gates::Warnings; 2],
}

impl Roster {
    /// Build once off the project lock. Testing which models share files is quadratic.
    pub fn new(map: &NavigationMap) -> Self {
        let slots: HashSet<_> = edit::free_slots(map).iter().map(|m| m.n_entry).collect();
        let removable: HashSet<_> = edit::removable(map).iter().map(|m| m.n_entry).collect();
        Self {
            game: map.profile.game.to_owned(),
            can_add_error: edit::why_not_add(map).map(str::to_owned),
            models: map
                .models()
                .into_iter()
                .map(|m| Model {
                    id: m.model_id,
                    n: m.n_entry,
                    o: m.o_entry,
                    placeholder: map.is_placeholder(&m),
                    slot: slots.contains(&m.n_entry),
                    removable: removable.contains(&m.n_entry),
                    quarters: m.quarters,
                })
                .collect(),
            has_nvc: map.profile.has_nvc,
            mesh_links: map.profile.has_mesh_user_edges,
            costs: map.profile.stores_gate_costs,
            max_gates: map.profile.max_gates(),
            gate_warnings: [NavmeshSet::N, NavmeshSet::O].map(|set| super::gates::Warnings::new(map, set)),
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, TS)]
#[serde(tag = "kind")]
pub enum Destination {
    Add { id: i32 },
    Slot { n: usize },
    Replace { n: usize },
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, TS)]
#[serde(tag = "kind")]
pub enum ModelAction {
    Remove { n: usize },
    Duplicate { n: usize, target: Destination, offset: [f32; 3] },
}

pub struct Change {
    pub data: Edited,
    pub n: usize,
    pub message: String,
}

pub fn apply(cx: &TaskContext, source: &Source, action: ModelAction) -> Result<Change> {
    let old = source.modern()?;
    let mut map = old.clone();
    let text = cx.shared().get::<Localization>();
    let n = match action {
        ModelAction::Remove { n } | ModelAction::Duplicate { n, .. } => n,
    };
    let model = edit::removable(old)
        .into_iter()
        .find(|m| m.n_entry == n)
        .ok_or_else(|| AppError::invalid(text.get("MAP_Navigation_Model_Error_Source")))?;
    let (changes, selected, message) = match action {
        ModelAction::Remove { .. } => (
            operation(cx, edit::remove(&mut map, &model))?,
            n,
            text.format("MAP_Navigation_Models_Removed", &[&model.model_id]),
        ),
        ModelAction::Duplicate { target, offset, .. } => {
            // The input is in map space. The vertices are stored relative to the NVA entry.
            let local = source.to_map(n)?.invert().ok_or_else(|| AppError::invalid("Invalid mesh placement"))?;
            let offset = point(xyz(point(offset)?.transform_normal(&local)))?;
            let (edits, selected, id) = match target {
                Destination::Slot { n } => {
                    let slot = edit::free_slots(old)
                        .into_iter()
                        .find(|m| m.n_entry == n)
                        .ok_or_else(|| AppError::invalid(text.get("MAP_Navigation_Model_Error_Slot")))?;
                    (operation(cx, edit::duplicate(&mut map, &model, &slot, offset))?, n, slot.model_id)
                }
                Destination::Add { id } => {
                    let copy = |i| {
                        let entry = &old.navmeshes()[i];
                        let file = old
                            .file_of(entry)
                            .ok_or_else(|| AppError::invalid(text.get("MAP_Navigation_Model_Error_Source")))?;
                        Ok::<_, AppError>(Arc::new(edit::translated_copy(&file.document, offset)?))
                    };
                    let n_copy = copy(n)?;
                    let o_copy = model.o_entry.filter(|_| old.profile.has_o_set).map(copy).transpose()?;
                    let change = operation(cx, edit::add(&mut map, id, &n_copy, o_copy.as_ref(), Some(n)))?;
                    let (entry, _) = change.added.ok_or_else(|| AppError::internal("Missing added entry"))?;
                    (change, entry, id)
                }
                Destination::Replace { .. } => {
                    return Err(AppError::invalid(text.get("MAP_Navigation_Model_Error_Slot")))
                }
            };
            (edits, selected, text.format("MAP_Navigation_Models_Duplicated", &[&model.model_id, &id]))
        }
    };
    map.replace_files(&changes.files)?;
    Ok(Change { data: Edited::Havok(Box::new(map)), n: selected, message })
}
