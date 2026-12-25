//! What a mass edit will do to each match (`ModelMassEditPlanner.cs`), and which fields it can set.
//!
//! An object is changed by every step or by none.

use std::collections::{HashMap, HashSet};

use indexmap::IndexMap;
use sb_fields::{FieldPath, FieldType, Value};
use sb_maps::query_core::type_name;
use sb_settings::Localization;
use serde::Serialize;
use ts_rs::TS;

use super::fields::{editable, fields, shown, FieldKind, Operator, Step};
use super::found::Found;

/// The fields to choose from are those of so many matches.
const MOST_LOOKED_AT: usize = 5000;

/// A field that some of the matches have.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "ModelEditableField")]
pub struct EditableField {
    pub path: String,
    /// `Int32`
    #[serde(rename = "type")]
    pub type_name: String,
    pub kind: FieldKind,
    /// How many of the matches have it.
    pub count: usize,
    pub operators: Vec<Operator>,
    /// The names of an enum.
    pub options: Vec<String>,
}

/// Sorted by their paths.
pub(super) fn editable_fields(found: &Found) -> Vec<EditableField> {
    let mut all: IndexMap<String, EditableField> = IndexMap::new();
    for object in found.matches.iter().filter_map(|found| found.copy.as_ref()).take(MOST_LOOKED_AT) {
        for (path, ty) in editable(object.object()) {
            let Some(kind) = FieldKind::of(&ty) else { continue };
            let field = all.entry(path).or_insert_with_key(|path| {
                let options = match ty.required() {
                    FieldType::Enum(ty) => ty.options.iter().map(|option| option.name.to_string()).collect(),
                    _ => Vec::new(),
                };
                let (type_name, operators) = (type_name(&ty).to_owned(), kind.operators().to_vec());
                EditableField { path: path.clone(), type_name, kind, count: 0, operators, options }
            });
            field.count += 1;
        }
    }
    let mut fields: Vec<_> = all.into_values().collect();
    fields.sort_by_cached_key(|field| field.path.to_uppercase());
    fields
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "ModelMassEditSkips")]
pub struct Skips {
    pub reason: String,
    pub count: usize,
}

/// A field that gets another value.
#[derive(Debug, Clone)]
pub(super) struct Change {
    /// The index of the match.
    pub found: usize,
    /// As it is written, for the list.
    pub field: String,
    pub path: FieldPath,
    pub old: Value,
    pub new: Value,
}

impl Change {
    /// `Flags: 0 → 1`
    pub fn text(&self) -> String {
        format!("{}: {} → {}", self.field, shown(&self.old), shown(&self.new))
    }
}

#[derive(Debug, Default)]
pub(super) struct Plan {
    /// Those of an object are next to each other.
    pub changes: Vec<Change>,
    /// How many objects change.
    pub objects: usize,
    /// How many models these are in.
    pub models: usize,
    pub skips: IndexMap<String, usize>,
    /// How many objects the steps make no difference to.
    pub unchanged: usize,
}

pub(super) fn plan(found: &Found, steps: &[Step], words: &Localization) -> Plan {
    let mut plan = Plan::default();
    let mut models = HashSet::new();
    for (index, found_at) in found.matches.iter().enumerate() {
        let Some(copy) = &found_at.copy else { continue };
        match changes(copy.object(), steps, words) {
            Err(reason) => *plan.skips.entry(reason).or_default() += 1,
            Ok(changes) if changes.is_empty() => plan.unchanged += 1,
            Ok(changes) => {
                plan.objects += 1;
                models.insert(found_at.model);
                plan.changes.extend(changes.into_iter().map(|change| Change { found: index, ..change }));
            }
        }
    }
    plan.models = models.len();
    plan
}

/// What the steps do to an object, or why they can't.
fn changes(object: &dyn sb_fields::Object, steps: &[Step], words: &Localization) -> Result<Vec<Change>, String> {
    let types: HashMap<_, _> = editable(object).into_iter().collect();
    let mut changes: Vec<Change> = Vec::new();
    for step in steps {
        let is_read_only = || fields(object, None).iter().any(|field| field.path == step.field);
        let ty = types.get(&step.field).ok_or_else(|| match is_read_only() {
            true => words.get("MODEL_MassEditTool_Skip_Read_Only").to_owned(),
            false => words.format("MODEL_MassEditTool_Skip_No_Field", &[&step.field]),
        })?;
        let at = changes.iter().position(|change| change.field == step.field);
        let at = match at {
            Some(at) => at,
            None => {
                let missing = |_| words.format("MODEL_MassEditTool_Skip_No_Field", &[&step.field]);
                let path: FieldPath = step.field.parse().map_err(missing)?;
                let old = path.get(object).map_err(missing)?;
                changes.push(Change { found: 0, field: step.field.clone(), path, new: old.clone(), old });
                changes.len() - 1
            }
        };
        changes[at].new = step.apply(ty, &changes[at].new, words)?;
    }
    changes.retain(|change| change.old != change.new);
    Ok(changes)
}
