//! Public tool descriptions, defaults and argument order match the C# MCP catalogue.
use super::*;
pub(super) fn tools() -> Vec<Tool> {
    vec![
        Tool::reads(
            "list_cutscenes",
            "List cutscenes",
            "Lists the project's cutscene files: name, path, whether it has unsaved changes and \
                whether it differs from the game's files.",
        )
        .option("filter", Kind::Text, Value::Null, "Optional: only names containing this text.")
        .option("offset", Kind::Integer, 0, "Skip this many. Default 0.")
        .option("limit", Kind::Integer, 300, "At most this many. Default 300.")
        .runs(list_cutscenes),
        Tool::reads(
            "get_cutscene",
            "Read a cutscene",
            "Reads a cutscene. Without cut: its framerate, resources (models, cameras, effects, \
                sounds…) and cuts. With cut: that cut's events (ID, resource, start frame, duration \
                and parameters), grouped by timeline. Use get_cutscene_event for an event's keys \
                and transforms.",
        )
        .input("file", Kind::Text, "Cutscene name from list_cutscenes.")
        .option("cut", Kind::Text, Value::Null, "Optional: cut index or name.")
        .option(
            "resourceFilter",
            Kind::Text,
            Value::Null,
            "Optional, with cut: only events of resources whose name contains this text.",
        )
        .runs(get_cutscene),
        Tool::reads(
            "get_cutscene_event",
            "Read a cutscene event",
            "Reads one event of a cut in full: its fields, its parameters with their keyframes \
                (frames are from the event's start), its timeline's parameters, its transforms and \
                its resource.",
        )
        .input("file", Kind::Text, "Cutscene name from list_cutscenes.")
        .input("cut", Kind::Text, "Cut index or name.")
        .input("eventId", Kind::Integer, "Event ID from get_cutscene.")
        .runs(get_cutscene_event),
        Tool::new(
            "set_cutscene_event",
            "Edit a cutscene event",
            "Changes an event's start frame, duration and/or parameter values (by internal or \
                community name, from get_cutscene_event), as one undoable edit. Values keep the \
                parameter's type: numbers, true/false, 'x, y, z' vectors, 'r, g, b' colours \
                (0-255). Keyframed parameters change their base value only.",
            Hints { idempotent: Some(true), ..Hints::DESTRUCTIVE },
        )
        .input("file", Kind::Text, "Cutscene name from list_cutscenes.")
        .input("cut", Kind::Text, "Cut index or name.")
        .input("eventId", Kind::Integer, "Event ID from get_cutscene.")
        .option("start", Kind::Integer, Value::Null, "Optional: new start frame.")
        .option("duration", Kind::Integer, Value::Null, "Optional: new duration in frames (at least 1).")
        .option("params", Kind::TextMap, Value::Null, "Optional: parameter name to new value.")
        .option(
            "timelineParams",
            Kind::TextMap,
            Value::Null,
            "Optional: parameter of the event's timeline to new value.",
        )
        .runs(set_cutscene_event),
        Tool::new(
            "set_cutscene_resource",
            "Edit a cutscene resource",
            "Changes a resource's parameter values and/or name, as one undoable edit. Models, \
                cameras, offsets and animations can't be renamed (their names tie them to their \
                files).",
            Hints { idempotent: Some(true), ..Hints::DESTRUCTIVE },
        )
        .input("file", Kind::Text, "Cutscene name from list_cutscenes.")
        .input("resource", Kind::Text, "Resource index or name from get_cutscene.")
        .option("params", Kind::TextMap, Value::Null, "Optional: parameter name to new value.")
        .option("name", Kind::Text, Value::Null, "Optional: a new name (at most 31 characters, unique in the file).")
        .runs(set_cutscene_resource),
        Tool::new(
            "duplicate_cutscene_event",
            "Duplicate a cutscene event",
            "Copies an event into a new timeline of the same cut, as one undoable edit, as the \
                editor's Duplicate does. With newResource, the copy also gets its own copy of the \
                resource (a second light, subtitle, effect…). Returns the copy's ID; change it with \
                set_cutscene_event.",
            Hints::ADDITIVE,
        )
        .input("file", Kind::Text, "Cutscene name from list_cutscenes.")
        .input("cut", Kind::Text, "Cut index or name.")
        .input("eventId", Kind::Integer, "Event ID from get_cutscene.")
        .option(
            "newResource",
            Kind::Flag,
            false,
            "Optional: give the copy its own copy of the resource. Default false.",
        )
        .runs(duplicate_cutscene_event),
        Tool::new(
            "delete_cutscene_event",
            "Delete a cutscene event",
            "Deletes an event, as one undoable edit. Its timeline stays (empty if the event was \
                its only one), as in the editor.",
            Hints::DESTRUCTIVE,
        )
        .input("file", Kind::Text, "Cutscene name from list_cutscenes.")
        .input("cut", Kind::Text, "Cut index or name.")
        .input("eventId", Kind::Integer, "Event ID from get_cutscene.")
        .runs(delete_cutscene_event),
        Tool::reads(
            "select_cutscene",
            "Show a cutscene",
            "Opens a cutscene and cut in the Cutscene Editor, and optionally selects an event, \
                to show it to the user. Changes no data.",
        )
        .input("file", Kind::Text, "Cutscene name from list_cutscenes.")
        .option("cut", Kind::Text, Value::Null, "Optional: cut index or name. Default the first.")
        .option("eventId", Kind::Integer, Value::Null, "Optional: an event ID to select.")
        .runs(select_cutscene),
    ]
}
