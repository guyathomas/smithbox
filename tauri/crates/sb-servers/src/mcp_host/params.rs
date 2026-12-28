//! The part of the Param Editor, and the references of a row (`McpVanillaTools.cs`, `McpSearchTools.cs`).

use std::collections::HashMap;

use ed_param::assets::{ParamAssets, ParamMeta, ParamRef};
use ed_param::bank::{Bank, ParamBanks, ParamDoc};
use ed_param::edit_core::{FieldEdit, ParamField, ResetToVanilla, SetFields, HISTORY};
use sb_contract::{Description, HistoryId, Project};
use sb_core::app_host;
use sb_edit::Edit;
use sb_params::Value as Cell;
use serde_json::{json, Value};

use super::catalog::ToolSource;
use super::editors::EditorPart;
use super::tool::{Kind, Tool, ToolCall, ToolError, ToolResult};
use super::tools::vanilla::{listed, refused};

pub(super) struct ParamPart;

impl EditorPart for ParamPart {
    fn name(&self) -> &'static str {
        "params"
    }

    fn id(&self) -> &'static str {
        HISTORY.editor
    }

    fn require(&self, project: &Project) -> ToolResult<()> {
        if !app_host::descriptor(project)?.enable_param_editor {
            return Err(ToolError::new("The Param Editor is not enabled for this project."));
        }
        match project.parts.get::<ParamBanks>() {
            Ok(banks) if banks.primary.docs().len() > 0 => Ok(()),
            _ => Err(ToolError::new("The params are not loaded yet. Try again in a moment.")),
        }
    }

    fn history(&self, _project: &Project, _call: &ToolCall) -> ToolResult<HistoryId> {
        Ok(HISTORY)
    }

    fn words(&self) -> (&'static str, &'static str) {
        ("param", "modified param(s)")
    }

    fn not_saved(&self, _files: &[String]) -> String {
        "The param save failed. Check the Smithbox log.".to_owned()
    }

    fn compare(&self, call: &ToolCall) -> ToolResult<Value> {
        let (doc, vanilla) = call.read(|project| {
            self.require(project)?;
            let banks = project.parts.get::<ParamBanks>()?;
            let doc = require_param(&banks.primary, call.text("file"))?;
            Ok((doc.clone(), require_vanilla(banks, doc)?.clone()))
        })?;
        match call.trimmed("item") {
            Some(item) => compare_row(&doc, &vanilla, row_id(item, call.text("item"))?),
            None => Ok(compare_rows(&doc, &vanilla, call.limit("limit", 2000))),
        }
    }

    fn revert(&self, call: &ToolCall) -> ToolResult<Value> {
        call.edit(|project| {
            self.require(project)?;
            // A value that is being dragged isn't the one to keep for the undo
            project.take_back()?;
            let banks = project.parts.get::<ParamBanks>()?;
            let doc = require_param(&banks.primary, call.text("file"))?;
            let vanilla = require_vanilla(banks, doc)?;
            match call.trimmed("item") {
                Some(item) => {
                    let id = row_id(item, call.text("item"))?;
                    let (doc, vanilla) = (doc.clone(), vanilla.clone());
                    revert_row(project, &doc, &vanilla, id)
                }
                None => {
                    let doc = doc.clone();
                    revert_param(project, &doc)
                }
            }
        })
    }
}

/// Without regard to case. A miss lists similar names.
pub(super) fn require_param<'a>(bank: &'a Bank, name: &str) -> ToolResult<&'a ParamDoc> {
    let name = name.trim();
    if name.is_empty() {
        return Err(ToolError::new("A param name is required."));
    }
    bank.get(name).ok_or_else(|| {
        let lower = name.to_lowercase();
        let is_similar = |other: &&str| {
            let other = other.to_lowercase();
            other.contains(&lower) || lower.contains(&other)
        };
        let mut similar: Vec<_> = bank.docs().map(|doc| doc.name.as_str()).filter(is_similar).collect();
        similar.sort_by_key(|name| name.to_lowercase());
        similar.truncate(10);
        ToolError::new(match similar.is_empty() {
            true => format!("Param '{name}' not found. Use list_params to see the names."),
            false => format!("Param '{name}' not found. Similar: {}.", similar.join(", ")),
        })
    })
}

fn require_vanilla<'a>(banks: &'a ParamBanks, doc: &ParamDoc) -> ToolResult<&'a ParamDoc> {
    banks.vanilla.get(&doc.name).ok_or_else(|| {
        let name = &doc.name;
        ToolError::new(format!(
            "The game's {name} isn't available (the vanilla params aren't loaded, or the game has no such param)."
        ))
    })
}

fn row_id(item: &str, given: &str) -> ToolResult<i32> {
    item.parse().map_err(|_| ToolError::new(format!("'{given}' is not a valid row ID.")))
}

/// Nothing for a name that says nothing.
pub(super) fn name_of(doc: &ParamDoc, index: usize) -> Option<&str> {
    doc.param().rows()[index].name.as_deref().filter(|name| !name.trim().is_empty())
}

fn first_row(doc: &ParamDoc, id: i32) -> Option<usize> {
    doc.rows_with_id(id).next()
}

/// Numbers as .NET writes them, bytes as hexadecimal digits.
pub(super) fn cell_text(value: &Cell) -> String {
    match value {
        Cell::Bytes(bytes) => bytes.iter().map(|byte| format!("{byte:02X}")).collect(),
        value => value.to_string(),
    }
}

/// The fields in which a row differs from the game's, with the game's value. Those the game's version of the param
/// doesn't have, or has in another type, don't count.
fn differences(
    doc: &ParamDoc,
    index: usize,
    vanilla: &ParamDoc,
    other: usize,
) -> ToolResult<Vec<(ParamField, Cell, Cell)>> {
    let (param, theirs) = (doc.param(), vanilla.param());
    let mut found = Vec::new();
    for column in param.columns() {
        let field = ParamField::Column(*column);
        // By name only when the game's version has it elsewhere, because names repeat
        let same =
            field.in_other(param, theirs).or_else(|| theirs.column(field.name(param)).copied().map(ParamField::Column));
        let Some(same) = same else { continue };
        let (current, original) = (field.value(param, index)?, same.value(theirs, other)?);
        if std::mem::discriminant(&current) == std::mem::discriminant(&original) && current != original {
            found.push((field, current, original));
        }
    }
    Ok(found)
}

fn compare_row(doc: &ParamDoc, vanilla: &ParamDoc, id: i32) -> ToolResult<Value> {
    let name = &doc.name;
    let row_name = |doc: &ParamDoc, index: usize| doc.param().rows()[index].name.clone();
    let (index, other) = match (first_row(doc, id), first_row(vanilla, id)) {
        (None, None) => {
            return Err(ToolError::new(format!("Neither the project nor the game has {name} row {id}.")));
        }
        (None, Some(other)) => {
            let vanilla_name = row_name(vanilla, other);
            return Ok(json!({
                "editor": "params", "file": name, "item": id, "status": "removed", "vanillaName": vanilla_name
            }));
        }
        (Some(index), None) => {
            let name_there = row_name(doc, index);
            return Ok(json!({
                "editor": "params", "file": name, "item": id, "status": "added", "name": name_there
            }));
        }
        (Some(index), Some(other)) => (index, other),
    };
    let fields: Vec<_> = differences(doc, index, vanilla, other)?
        .into_iter()
        .map(|(field, current, original)| {
            json!({
                "field": field.name(doc.param()), "current": cell_text(&current), "vanilla": cell_text(&original)
            })
        })
        .collect();
    let names = (row_name(doc, index), row_name(vanilla, other));
    let is_modified = !fields.is_empty() || names.0 != names.1;
    Ok(json!({
        "editor": "params",
        "file": name,
        "item": id,
        "status": if is_modified { "modified" } else { "unchanged" },
        "name": (names.0 != names.1).then(|| json!({ "current": names.0, "vanilla": names.1 })),
        "fields": fields
    }))
}

/// The n-th row with an ID is compared with the n-th with it in the game, as for the reset.
fn compare_rows(doc: &ParamDoc, vanilla: &ParamDoc, limit: usize) -> Value {
    let shown =
        |doc: &ParamDoc, index: usize| json!({ "id": doc.param().rows()[index].id, "name": name_of(doc, index) });
    let mut seen: HashMap<i32, usize> = HashMap::new();
    let (mut added, mut modified, mut removed) = (Vec::new(), Vec::new(), Vec::new());
    for (index, row) in doc.param().rows().iter().enumerate() {
        let place = seen.entry(row.id).or_default();
        let other = vanilla.rows_with_id(row.id).nth(*place);
        *place += 1;
        match other {
            None => added.push(shown(doc, index)),
            Some(other) if !doc.param().rows_equal(index, vanilla.param(), other).unwrap_or(false) => {
                modified.push(shown(doc, index));
            }
            Some(_) => {}
        }
    }
    let mut listed_ids = std::collections::HashSet::new();
    for row in vanilla.param().rows() {
        if listed_ids.insert(row.id) {
            let kept = seen.get(&row.id).copied().unwrap_or_default();
            removed.extend(vanilla.rows_with_id(row.id).skip(kept).map(|index| shown(vanilla, index)));
        }
    }
    let counts = json!({ "added": added.len(), "modified": modified.len(), "removed": removed.len() });
    json!({
        "editor": "params",
        "file": doc.name,
        "added": listed(added, limit),
        "modified": listed(modified, limit),
        "removed": listed(removed, limit),
        "counts": counts
    })
}

fn revert_param(project: &mut Project, doc: &ParamDoc) -> ToolResult<Value> {
    let name = &doc.name;
    let reset = match ResetToVanilla::new(project, doc) {
        Ok(Some(reset)) => reset,
        Ok(None) => {
            return Ok(json!({ "reverted": false, "message": format!("{name} is already as the game has it.") }));
        }
        // The game has it, so that is the only reason
        Err(error) if error.code == sb_contract::ErrorCode::Refused => {
            return Err(ToolError::new(format!("{name} can't be reset: its layout differs from the game's.")));
        }
        Err(error) => return Err(error.into()),
    };
    let counts = reset.counts();
    project.execute(HISTORY, Box::new(reset)).map_err(refused)?;
    Ok(json!({
        "reverted": true,
        "param": name,
        "rowsReset": counts.changed,
        "rowsRemoved": counts.removed,
        "rowsRestored": counts.restored
    }))
}

fn revert_row(project: &mut Project, doc: &ParamDoc, vanilla: &ParamDoc, id: i32) -> ToolResult<Value> {
    let name = &doc.name;
    let index = first_row(doc, id).ok_or_else(|| {
        ToolError::new(format!(
            "{name} has no row {id}. (Restoring a removed row: revert the whole param, or duplicate_row.)"
        ))
    })?;
    let other = first_row(vanilla, id)
        .ok_or_else(|| ToolError::new(format!("The game has no {name} row {id}; nothing to revert to.")))?;
    let row = doc.row_uid(index);
    let changed = differences(doc, index, vanilla, other)?;
    let fields: Vec<_> = changed.iter().map(|(field, ..)| field.name(doc.param()).to_owned()).collect();
    let edits = changed.into_iter().map(|(field, _, value)| FieldEdit { row, field, value }).collect();
    let Some(action) = SetFields::new(project, edits)? else {
        let message = format!("{name} row {id}'s fields are already as the game has them.");
        return Ok(json!({ "reverted": false, "message": message }));
    };
    let action = action.described(Description::new(format!("AI edit: revert {name} row {id} to vanilla")));
    project.execute(HISTORY, Box::new(action)).map_err(refused)?;
    Ok(json!({ "reverted": true, "param": name, "id": id, "fields": fields }))
}

pub(super) struct ParamReferences;

impl ToolSource for ParamReferences {
    fn group(&self) -> Option<&'static str> {
        Some("params")
    }

    fn tools(&self) -> Vec<Tool> {
        vec![Tool::reads(
            "find_row_references",
            "Find a row's references",
            "The references of a param row, as Smithbox's param meta defines them: 'incoming' lists the rows of every \
            param whose reference fields point at this row (e.g. which weapons use a given SpEffectParam row); \
            'outgoing' lists the rows this row's fields point at. A reference only counts when its condition field \
            (if any) has the condition value.",
        )
        .input("param", Kind::Text, "Param name.")
        .input("id", Kind::Integer, "Row ID.")
        .option("direction", Kind::Text, "both", "'incoming', 'outgoing' or 'both'. Default 'both'.")
        .option("limit", Kind::Integer, 200, "Most incoming references to list, at most 1000. Default 200.")
        .runs(find_row_references)]
    }
}

/// The columns of a param that refer to rows, with what they refer to.
struct References {
    doc: ParamDoc,
    columns: Vec<(ParamField, Vec<ParamRef>)>,
}

impl References {
    fn of(doc: &ParamDoc, meta: Option<&ParamMeta>, keep: impl Fn(&ParamRef) -> bool) -> Self {
        let param = doc.param();
        let columns = param.columns().iter().filter_map(|column| {
            let field = ParamField::Column(*column);
            let refs = &meta?.field(field.name(param))?.refs;
            let refs: Vec<_> = refs.iter().filter(|other| keep(other)).cloned().collect();
            (!refs.is_empty()).then_some((field, refs))
        });
        Self { columns: columns.collect(), doc: doc.clone() }
    }

    /// The fields of a row with an integer, and the references that count in this row.
    fn in_row(&self, index: usize) -> impl Iterator<Item = (&str, i32, &ParamRef)> {
        let param = self.doc.param();
        self.columns.iter().flat_map(move |(field, refs)| {
            let value = field.value(param, index).ok().and_then(|value| integer(&value));
            let refs = refs.iter().filter(move |other| condition_holds(&self.doc, index, other));
            value.into_iter().flat_map(move |value| refs.clone().map(move |other| (field.name(param), value, other)))
        })
    }
}

/// A param that is referred to, and how its values stand for rows.
struct Referred {
    doc: ParamDoc,
    row0_dummy: bool,
    fixed_offset: i32,
    offset_size: i32,
}

impl Referred {
    fn new(doc: &ParamDoc, meta: Option<&ParamMeta>) -> Self {
        Self {
            doc: doc.clone(),
            row0_dummy: meta.is_some_and(|meta| meta.row0_dummy),
            fixed_offset: meta.map_or(0, |meta| meta.fixed_offset),
            offset_size: meta.map_or(0, |meta| meta.offset_size),
        }
    }

    /// The row a value stands for: with the offset of the reference, or else with the offsets of this param.
    fn resolve(&self, value: i32, offset: i32) -> Option<usize> {
        let mut id = value.wrapping_add(offset);
        if self.row0_dummy && id == 0 {
            return None;
        }
        first_row(&self.doc, id).or_else(|| {
            if id <= 0 {
                return None;
            }
            if self.fixed_offset != 0 {
                id = value.wrapping_add(self.fixed_offset);
            }
            if self.offset_size > 0 {
                id -= id % self.offset_size;
            }
            first_row(&self.doc, id)
        })
    }
}

fn integer(value: &Cell) -> Option<i32> {
    match value {
        Cell::F32(_) | Cell::F64(_) | Cell::Bytes(_) | Cell::Text(_) => None,
        value => value.to_i32().ok(),
    }
}

/// A condition that can't be read doesn't hide the reference.
fn condition_holds(doc: &ParamDoc, index: usize, reference: &ParamRef) -> bool {
    let Some(condition) = &reference.condition else { return true };
    let column = doc.param().column(&condition.field);
    let value = column.and_then(|column| doc.param().value(index, column).ok()).and_then(|value| integer(&value));
    value.is_none_or(|value| value == condition.value)
}

fn find_row_references(call: &ToolCall) -> ToolResult<Value> {
    let (id, limit) = (call.integer("id"), call.limit("limit", 1000));
    let direction = call.given("direction").unwrap_or("both").trim().to_lowercase();
    if !matches!(direction.as_str(), "incoming" | "outgoing" | "both") {
        let direction = call.text("direction");
        return Err(ToolError::new(format!("Unknown direction '{direction}'. Use incoming, outgoing or both.")));
    }
    let wants = |other: &str| direction == other || direction == "both";
    // Copies, so that nobody waits while they are searched
    let (target, own, referred, sources) = call.read(|project| {
        ParamPart.require(project)?;
        let bank = &project.parts.get::<ParamBanks>()?.primary;
        let assets = project.parts.get::<ParamAssets>()?;
        let meta = |doc: &ParamDoc| doc.param().param_type.as_deref().and_then(|kind| assets.meta(kind));
        let target = require_param(bank, call.text("param"))?;
        let own = wants("outgoing").then(|| References::of(target, meta(target), |_| true));
        let named = own.iter().flat_map(|own| &own.columns).flat_map(|(_, refs)| refs).map(|other| &other.param);
        let named = named.filter_map(|name| bank.get(name).filter(|doc| doc.name == *name));
        let referred: HashMap<_, _> = named.map(|doc| (doc.name.clone(), Referred::new(doc, meta(doc)))).collect();
        let sources: Vec<_> = if wants("incoming") {
            let sources = bank.docs().map(|doc| References::of(doc, meta(doc), |other| other.param == target.name));
            sources.filter(|source| !source.columns.is_empty()).collect()
        } else {
            Vec::new()
        };
        Ok((Referred::new(target, meta(target)), own, referred, sources))
    })?;
    let name = &target.doc.name;
    let row = first_row(&target.doc, id);
    if row.is_none() && direction != "incoming" {
        return Err(ToolError::new(format!("{name} has no row {id}.")));
    }

    let outgoing = own.zip(row).map(|(own, row)| {
        let found = own.in_row(row).filter_map(|(field, value, reference)| {
            let referred = referred.get(&reference.param)?;
            let index = referred.resolve(value, reference.offset)?;
            Some(json!({
                "field": field,
                "value": value,
                "param": reference.param,
                "id": referred.doc.param().rows()[index].id,
                "name": name_of(&referred.doc, index)
            }))
        });
        found.collect::<Vec<_>>()
    });

    let (mut incoming, mut total) = (Vec::new(), 0usize);
    for source in &sources {
        for (index, row) in source.doc.param().rows().iter().enumerate() {
            let mut last = None;
            for (field, value, reference) in source.in_row(index) {
                // One field can refer to the param in several ways
                let hits = |found: usize| target.doc.param().rows()[found].id == id;
                if last == Some(field) || !target.resolve(value, reference.offset).is_some_and(hits) {
                    continue;
                }
                last = Some(field);
                total += 1;
                if incoming.len() < limit {
                    incoming.push(json!({
                        "param": source.doc.name, "id": row.id, "name": name_of(&source.doc, index), "field": field
                    }));
                }
            }
        }
        if call.is_cancelled() {
            break;
        }
    }
    let is_wanted = wants("incoming");
    Ok(json!({
        "param": name,
        "id": id,
        "name": row.and_then(|row| name_of(&target.doc, row)),
        "exists": row.is_some(),
        "outgoing": outgoing,
        "incoming": is_wanted.then_some(incoming),
        "incomingTotal": is_wanted.then_some(total),
        "truncated": (total > limit).then_some(true)
    }))
}
