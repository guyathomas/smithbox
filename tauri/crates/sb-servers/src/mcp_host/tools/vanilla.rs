//! `compare_vanilla` and `revert_to_vanilla` (`McpVanillaTools.cs`): what the project changed from the game's own files, and
//! taking it back.

use sb_contract::{AppError, ErrorCode};
use serde_json::Value;

use super::super::editors;
use super::super::tool::{Hints, Kind, Tool, ToolCall, ToolError, ToolResult};

pub(super) fn tools() -> [Tool; 2] {
    let compare = Tool::reads(
        "compare_vanilla",
        "Compare with the game's files",
        "What the project changed from the game's own (vanilla) data, unsaved edits included: the items added, modified \
        and removed in a file, or the detail of one item. Editors and what 'file' / 'item' are: params (param name / \
        row ID: field differences), text (text file + 'fmg' / entry ID), maps (a loaded map / object name: field \
        differences), gparams (file / group key), timeacts (source / animation name), emevd (file / event ID), esd \
        (file), materials (material name), lua (binder).",
    )
    .input("editor", Kind::Text, "Editor: params, text, maps, gparams, timeacts, emevd, esd, materials or lua.")
    .input("file", Kind::Text, "The file (see the tool description for each editor).")
    .option("item", Kind::Text, Value::Null, "Optional: one item in the file, for its detail.")
    .option("fmg", Kind::Text, Value::Null, "text only: the FMG (ID or name).")
    .option(
        "limit",
        Kind::Integer,
        200,
        "Most items to list per kind (added, modified, removed). Default 200.",
    )
    .runs(compare);

    let revert = Tool::new(
        "revert_to_vanilla",
        "Revert to the game's data",
        "Puts an item back as the game has it, as one undoable edit (undo with the undo tool). Editors and what is \
        reverted: params (a whole param, or one row with 'item' = row ID; a row the game doesn't have is left alone), \
        text (one entry with 'item' = ID, or every modified and removed entry of an FMG; entries the game doesn't have \
        are left alone), maps (one object of a loaded map: its changed fields, or a removed object restored), gparams \
        (a whole file), timeacts (an animation with 'item', or with 'timeAct' a whole time act), materials (one \
        material). Use compare_vanilla first to see what changes.",
        Hints::DESTRUCTIVE,
    )
    .input("editor", Kind::Text, "Editor: params, text, maps, gparams, timeacts or materials.")
    .input("file", Kind::Text, "The file, as for compare_vanilla.")
    .option(
        "item",
        Kind::Text,
        Value::Null,
        "The item (row ID, entry ID, object name, animation name). Required for maps.",
    )
    .option("fmg", Kind::Text, Value::Null, "text only: the FMG (ID or name).")
    .option(
        "timeAct",
        Kind::Text,
        Value::Null,
        "timeacts only: revert this whole time act (its name, as compare_vanilla gives it) instead of one animation.",
    )
    .runs(revert);
    [compare, revert]
}

/// The first `limit`, for an answer that has the count beside it.
pub(in super::super) fn listed(mut items: Vec<Value>, limit: usize) -> Vec<Value> {
    items.truncate(limit);
    items
}

/// Why an edit wasn't made. The client can try again when Smithbox only refused it now.
pub(in super::super) fn refused(error: AppError) -> ToolError {
    match error.code {
        ErrorCode::Refused => {
            ToolError::new("Smithbox refused the edit (a save may be running). Try again in a moment.")
        }
        _ => ToolError::Failed(error),
    }
}

const COMPARED: [&str; 9] = ["params", "text", "maps", "gparams", "timeacts", "emevd", "esd", "materials", "lua"];

fn compare(call: &ToolCall) -> ToolResult<Value> {
    call.project()?;
    let given = call.text("editor");
    let Some(editor) = editors::named(given, &COMPARED) else {
        let names = "params, text, maps, gparams, timeacts, emevd, esd, materials or lua";
        return Err(ToolError::new(format!("Unknown editor '{given}'. Use {names}.")));
    };
    editors::require_part(&call.host().shared, editor)?.compare(call)
}

const REVERTED: [&str; 6] = ["params", "text", "maps", "gparams", "timeacts", "materials"];

fn revert(call: &ToolCall) -> ToolResult<Value> {
    call.require_edits()?;
    call.project()?;
    let given = call.text("editor");
    let name = given.trim().to_lowercase();
    if matches!(name.as_str(), "emevd" | "esd" | "lua" | "behaviors") {
        return Err(editors::no_revert(&name));
    }
    let Some(editor) = editors::named(given, &REVERTED) else {
        let names = "params, text, maps, gparams, timeacts or materials";
        return Err(ToolError::new(format!("Unknown editor '{given}'. Use {names}.")));
    };
    editors::require_part(&call.host().shared, editor)?.revert(call)
}
