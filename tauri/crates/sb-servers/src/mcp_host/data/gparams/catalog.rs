//! Public tool descriptions, defaults and argument order match the C# MCP catalogue.
use super::*;
pub(super) fn tools() -> Vec<Tool> {
    vec![
        Tool::reads(
            "list_gparams",
            "List graphics param files",
            "Lists the project's graphics param (GPARAM) files: name (e.g. m10_00_0000), \
                extension, and whether it is loaded or has unsaved changes.",
        )
        .option("filter", Kind::Text, Value::Null, "Optional: only files whose name contains this text.")
        .option("offset", Kind::Integer, 0, "Files to skip (for paging). Default 0.")
        .option("limit", Kind::Integer, 300, "Files to return, at most 1000. Default 300.")
        .runs(list_gparams),
        Tool::reads(
            "get_gparam",
            "Read a graphics param file",
            "Without group: the file's groups (key, name, field count). With group: its fields \
                with their type and values (each value has an ID and a time of day). Vectors are \
                'x, y, z'; colours are 'r, g, b, a' (0-255).",
        )
        .input("file", Kind::Text, "File name from list_gparams.")
        .option("group", Kind::Text, Value::Null, "Optional: a group key or name, e.g. LightSet.")
        .option("fieldFilter", Kind::Text, Value::Null, "Optional: only fields whose key or name contains this text.")
        .runs(get_gparam),
        Tool::new(
            "set_gparam_values",
            "Set graphics param values",
            "Sets field values in a graphics param file, as one undoable edit. Keys are \
                'Group.Field' (every value of the field) or 'Group.Field#ID' (the value with that \
                ID), using keys or names from get_gparam. Vectors take 'x, y, z', colours 'r, g, b, \
                a' (0-255), bools true/false. operation 'add' or 'multiply' works on numbers and \
                vectors.",
            Hints { idempotent: Some(true), ..Hints::DESTRUCTIVE },
        )
        .input("file", Kind::Text, "File name from list_gparams.")
        .input(
            "values",
            Kind::TextMap,
            "Target to new value, e.g. {\"LightSet.GlobalLightIntensity\": \"1.5\", \
                \"FogVolume.FogColor#0\": \"200, 210, 255, 255\"}.",
        )
        .option("operation", Kind::Text, "set", "'set', 'add' or 'multiply'. Default 'set'.")
        .runs(set_gparam_values),
        Tool::reads(
            "select_gparam",
            "Show a graphics param",
            "Selects a graphics param file (and optionally a group and field) in the Graphics \
                Param Editor, to show it to the user. Changes no data.",
        )
        .input("file", Kind::Text, "File name from list_gparams.")
        .option("group", Kind::Text, Value::Null, "Optional: a group key or name.")
        .option("field", Kind::Text, Value::Null, "Optional: a field key or name in the group.")
        .runs(select_gparam),
        Tool::new(
            "add_gparam_value",
            "Add a graphics param value",
            "Adds a value to a field of a graphics param file, as one undoable edit. A field \
                has one value per ID (and time of day, in games that have it). Without a value, the \
                field type's default is used; set it afterwards with set_gparam_values and \
                'Group.Field#ID'.",
            Hints::ADDITIVE,
        )
        .input("file", Kind::Text, "File name from list_gparams.")
        .input("field", Kind::Text, "'Group.Field', using keys or names from get_gparam.")
        .option(
            "id",
            Kind::Integer,
            Value::Null,
            "Optional: the value's ID. Default: the lowest ID the group's other fields use, else 0.",
        )
        .option(
            "timeOfDay",
            Kind::Number,
            Value::Null,
            "Optional: time of day in hours (games with timed values only). Default 0.",
        )
        .option("value", Kind::Text, Value::Null, "Optional: the value, in set_gparam_values' text form.")
        .runs(add_gparam_value),
        Tool::new(
            "delete_gparam_values",
            "Delete graphics param values",
            "Deletes values of a graphics param field, as one undoable edit: 'Group.Field#ID' \
                deletes the values with that ID, 'Group.Field' every value of the field.",
            Hints { idempotent: Some(true), ..Hints::DESTRUCTIVE },
        )
        .input("file", Kind::Text, "File name from list_gparams.")
        .input("target", Kind::Text, "'Group.Field#ID' or 'Group.Field'.")
        .option("timeOfDay", Kind::Number, Value::Null, "Optional: only the value at this time of day.")
        .runs(delete_gparam_values),
        Tool::new(
            "set_gparam_value_id",
            "Change a graphics param value's ID",
            "Changes the ID and/or time of day of one value of a graphics param field, as one \
                undoable edit. The new ID and time must not be used by another value of the field.",
            Hints { idempotent: Some(true), ..Hints::DESTRUCTIVE },
        )
        .input("file", Kind::Text, "File name from list_gparams.")
        .input("target", Kind::Text, "'Group.Field#ID'.")
        .option("timeOfDay", Kind::Number, Value::Null, "Optional: the value's time of day, when the ID has several.")
        .option("newId", Kind::Integer, Value::Null, "Optional: the new ID.")
        .option(
            "newTimeOfDay",
            Kind::Number,
            Value::Null,
            "Optional: the new time of day in hours (games with timed values only).",
        )
        .runs(set_gparam_value_id),
    ]
}
