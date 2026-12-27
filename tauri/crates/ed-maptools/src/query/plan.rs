//! What an edit would do, as the page shows it.

use std::collections::BTreeSet;

use sb_fields::FieldType;
use sb_maps::query_core::{matched_fields, type_name, EditStep, FieldKind, Operator, Plan, QueryMatch};
use sb_project::vfs::Text;
use serde::Serialize;
use ts_rs::TS;

/// A field that some of what was found has.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "MapEditableField")]
pub struct EditableField {
    pub path: String,
    /// The name that the community has for it, if it says more than the path.
    pub name: Option<String>,
    /// No step can change an unsupported one.
    pub kind: FieldKind,
    /// `Single`
    pub type_name: String,
    /// How many of those found have it.
    pub count: usize,
    pub operators: Vec<Operator>,
    /// The names of an enum.
    pub options: Vec<String>,
}

pub(super) fn editable_fields(found: &[QueryMatch]) -> Vec<EditableField> {
    let fields = matched_fields(found).into_iter().map(|field| {
        let info = &field.info;
        let options = match info.ty.required() {
            FieldType::Enum(ty) => ty.options.iter().map(|option| option.name.to_string()).collect(),
            _ => Vec::new(),
        };
        EditableField {
            path: info.path.clone(),
            name: (!info.path.ends_with(&info.display_name)).then(|| info.display_name.clone()),
            kind: field.kind,
            type_name: type_name(&info.ty).to_owned(),
            count: field.count,
            operators: Operator::of(field.kind).to_vec(),
            options,
        }
    });
    fields.collect()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "MapPlanned")]
pub struct Planned {
    /// For the lists `map/mass-edit/changes` and `map/mass-edit/skips`.
    pub id: u32,
    pub steps: Vec<EditStep>,
    /// How many rows the list has. An object can change in several fields.
    pub changes: usize,
    pub objects: usize,
    pub maps: usize,
    /// How many objects the steps make no difference to.
    pub unchanged: usize,
    /// The objects that are left alone.
    pub skips: Vec<Skips>,
    /// The maps among them that no view has. They are written right away.
    pub unloaded: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "MapSkips")]
pub struct Skips {
    pub reason: String,
    pub count: usize,
}

pub(super) struct Made {
    pub planned: Planned,
    pub plan: Plan,
    /// What each reason keeps from being changed, by number in what was found.
    pub skipped: Vec<Vec<usize>>,
    pub maps: BTreeSet<String>,
}

impl Made {
    pub fn new(id: u32, steps: Vec<EditStep>, plan: Plan, found: &[QueryMatch], text: &Text) -> Self {
        let mut skips: Vec<Skips> = Vec::new();
        let mut skipped: Vec<Vec<usize>> = Vec::new();
        for skip in &plan.skips {
            let reason = skip.reason.text(text);
            let at = skips.iter().position(|skips| skips.reason == reason).unwrap_or_else(|| {
                skips.push(Skips { reason, count: 0 });
                skipped.push(Vec::new());
                skips.len() - 1
            });
            skips[at].count += 1;
            skipped[at].push(skip.found);
        }
        let maps = plan.changes.iter().map(|change| &found[change.found].map.name).collect::<BTreeSet<_>>();
        Self {
            planned: Planned {
                id,
                steps,
                changes: plan.changes.len(),
                objects: plan.changed,
                maps: plan.maps,
                unchanged: plan.unchanged,
                skips,
                unloaded: Vec::new(),
            },
            skipped,
            maps: maps.into_iter().cloned().collect(),
            plan,
        }
    }
}
