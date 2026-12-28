//! Public tool descriptions, defaults and argument order match the C# MCP catalogue.
use super::*;
pub(super) fn tools() -> Vec<Tool> {
    vec![
        Tool::reads(
            "list_havok_files",
            "List Havok binders",
            "Lists the binders of a Havok category (behaviors have their own tools) or, with \
                binder, the files in one binder: name, whether it is read and whether it has \
                unsaved changes. Without category, lists the categories and how many binders each \
                has.",
        )
        .option(
            "category",
            Kind::Text,
            Value::Null,
            "Optional: 'animation', 'character', 'map_collision', 'asset_collision', 'navmesh', \
                'cutscene', 'part_collidable' or 'rumble'.",
        )
        .option("binder", Kind::Text, Value::Null, "Optional, with category: a binder name, to list its files.")
        .option("filter", Kind::Text, Value::Null, "Optional: only names containing this text.")
        .option("offset", Kind::Integer, 0, "Skip this many. Default 0.")
        .option("limit", Kind::Integer, 300, "At most this many. Default 300.")
        .runs(list_havok_files),
        Tool::reads(
            "get_havok_file",
            "Read a Havok file",
            "Reads a Havok file of a category. Without object: its objects (skeletons, \
                animations, physics systems, shapes, navmeshes…) with their class and a reference. \
                With object: that object's fields, lists cut at 64 items and nested objects as '-> \
                reference'.",
        )
        .input(
            "category",
            Kind::Text,
            "'animation', 'character', 'map_collision', 'asset_collision', 'navmesh', \
                'cutscene', 'part_collidable' or 'rumble'.",
        )
        .input("binder", Kind::Text, "Binder name from list_havok_files.")
        .input("file", Kind::Text, "File in the binder from list_havok_files.")
        .option("object", Kind::Text, Value::Null, "Optional: an object reference from the list, to read its fields.")
        .option(
            "filter",
            Kind::Text,
            Value::Null,
            "Optional, without object: only classes or references containing this text.",
        )
        .runs(get_havok_file),
        Tool::new(
            "set_havok_fields",
            "Set Havok object fields",
            "Sets value fields of an object in a Havok file, as one undoable edit: 'm_field' or \
                'm_list[2]'. Numbers, enums by name or number, true/false, strings, and vectors as \
                'x, y, z, w'. Fields pointing at other objects, and quaternions, can't be set \
                here.",
            Hints { idempotent: Some(true), ..Hints::DESTRUCTIVE },
        )
        .input(
            "category",
            Kind::Text,
            "'animation', 'character', 'map_collision', 'asset_collision', 'navmesh', \
                'cutscene', 'part_collidable' or 'rumble'.",
        )
        .input("binder", Kind::Text, "Binder name from list_havok_files.")
        .input("file", Kind::Text, "File in the binder.")
        .input("object", Kind::Text, "Object reference from get_havok_file.")
        .input("values", Kind::TextMap, "Field to new value, e.g. {\"m_friction\": \"0.5\"}.")
        .runs(set_havok_fields),
        Tool::reads(
            "select_havok_file",
            "Show a Havok file",
            "Opens a Havok file in the Havok Editor, to show it to the user. Changes no data.",
        )
        .input(
            "category",
            Kind::Text,
            "'animation', 'character', 'map_collision', 'asset_collision', 'navmesh', \
                'cutscene', 'part_collidable' or 'rumble'.",
        )
        .input("binder", Kind::Text, "Binder name from list_havok_files.")
        .input("file", Kind::Text, "File in the binder.")
        .runs(select_havok_file),
    ]
}
