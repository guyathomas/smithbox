//! Public tool descriptions, defaults and argument order match the C# MCP catalogue.
use super::*;
pub(super) fn tools() -> Vec<Tool> {
    vec![
        Tool::reads(
            "list_params",
            "List params",
            "Lists the project's params: name, row count and whether it has unsaved changes.",
        )
        .option("filter", Kind::Text, Value::Null, "Optional: only params whose name contains this text.")
        .runs(list_params),
        Tool::reads(
            "describe_param",
            "Describe a param",
            "The fields of a param: internal name (used by the other tools), display name, \
                type, description, enum values, and which params or text the field refers to. Call \
                before reading or editing a param.",
        )
        .input("param", Kind::Text, "Param name, e.g. EquipParamWeapon.")
        .option(
            "fieldFilter",
            Kind::Text,
            Value::Null,
            "Optional: only fields whose internal or display name contains this text.",
        )
        .option(
            "includeEnumValues",
            Kind::Flag,
            false,
            "Include the full value list of enum fields (can be long). Default false: only the \
                enum's name.",
        )
        .runs(describe_param),
        Tool::reads("list_rows", "List param rows", "Lists row IDs and names of a param, in order, a page at a time.")
            .input("param", Kind::Text, "Param name.")
            .option("nameFilter", Kind::Text, Value::Null, "Optional: only rows whose name contains this text.")
            .option("offset", Kind::Integer, 0, "Rows to skip (for paging). Default 0.")
            .option("limit", Kind::Integer, 100, "Rows to return, at most 500. Default 100.")
            .runs(list_rows),
        Tool::reads(
            "find_rows",
            "Search param rows",
            "Finds rows with the Param Editor's row search, e.g. 'prop wepType 1', 'proprange \
                weight 5 100', 'name Dagger', 'id 1000', 'modified', or several joined with && \
                ('proprange weight 5 100 && name Sword'). get_mass_edit_help lists every row search \
                command. Returns IDs and names; use get_row for the values.",
        )
        .input("param", Kind::Text, "Param name.")
        .input("query", Kind::Text, "Row search, as typed in the Param Editor's row search box.")
        .option("limit", Kind::Integer, 100, "Rows to return, at most 500. Default 100.")
        .runs(find_rows),
        Tool::reads("get_row", "Get a param row", "The field values of a row. Enum fields also give the value's name.")
            .input("param", Kind::Text, "Param name.")
            .input("id", Kind::Integer, "Row ID.")
            .option("fields", Kind::Texts, Value::Null, "Optional: only these fields (internal names).")
            .option(
                "includeDefaults",
                Kind::Flag,
                true,
                "Include fields at their default value (0, empty). Default true.",
            )
            .option("occurrence", Kind::Integer, 0, "When several rows share the ID: which one (0 = first). Default 0.")
            .runs(get_row),
        Tool::reads(
            "get_mass_edit_help",
            "Mass edit syntax",
            "The mass edit syntax and every search, operation and argument command, as this \
                Smithbox version supports them. Read before using run_mass_edit or find_rows.",
        )
        .runs(get_mass_edit_help),
        Tool::new(
            "set_fields",
            "Set row fields",
            "Sets one or more fields of one row, as one undoable edit. Values are text: \
                numbers, true/false for bool fields, or an enum value's name. Returns the old and \
                new values.",
            Hints { idempotent: Some(true), ..Hints::DESTRUCTIVE },
        )
        .input("param", Kind::Text, "Param name.")
        .input("id", Kind::Integer, "Row ID.")
        .input(
            "values",
            Kind::TextMap,
            "Field internal name to new value, e.g. {\"weight\": \"2.5\", \"sortId\": \"100\"}.",
        )
        .option("occurrence", Kind::Integer, 0, "When several rows share the ID: which one (0 = first). Default 0.")
        .runs(set_fields),
        Tool::new(
            "duplicate_row",
            "Duplicate a param row",
            "Copies a row to a new ID (as one undoable edit). Use set_fields afterwards to \
                change the copy.",
            Hints::ADDITIVE,
        )
        .input("param", Kind::Text, "Param name.")
        .input("sourceId", Kind::Integer, "ID of the row to copy.")
        .input("newId", Kind::Integer, "ID for the copy. Must not be in use.")
        .option("newName", Kind::Text, Value::Null, "Optional: name for the copy. Default: the source row's name.")
        .runs(duplicate_row),
        Tool::new(
            "run_mass_edit",
            "Run a mass edit",
            "Runs a mass edit script (see get_mass_edit_help), as one undoable edit. Use it for \
                changes to many rows or fields. Returns Smithbox's result message.",
            Hints::DESTRUCTIVE,
        )
        .input("script", Kind::Text, "The script, e.g. 'param EquipParamWeapon: name Dagger: weight: * 1.2;'.")
        .runs(run_mass_edit),
        Tool::new(
            "add_row",
            "Add a param row",
            "Adds a row at a new ID with the paramdef's default values, as one undoable edit. \
                To start from an existing row instead, use duplicate_row. Use set_fields afterwards \
                to fill it in.",
            Hints::ADDITIVE,
        )
        .input("param", Kind::Text, "Param name.")
        .input("id", Kind::Integer, "ID for the new row. Must not be in use.")
        .option("name", Kind::Text, Value::Null, "Optional: the row's name.")
        .runs(add_row),
        Tool::new(
            "delete_rows",
            "Delete param rows",
            "Deletes rows by ID, as one undoable edit. Every row with a given ID goes (in \
                table-group params, rows of one group share an ID). Fails without deleting anything \
                if an ID has no row.",
            Hints { idempotent: Some(true), ..Hints::DESTRUCTIVE },
        )
        .input("param", Kind::Text, "Param name.")
        .input("ids", Kind::Integers, "Row IDs to delete.")
        .runs(delete_rows),
        Tool::new(
            "set_row_id_and_name",
            "Change a param row's ID or name",
            "Changes a row's ID and/or name, as one undoable edit. The new ID must not be in \
                use. References to the old ID from other params are not changed: check them first \
                with find_row_references.",
            Hints { idempotent: Some(true), ..Hints::DESTRUCTIVE },
        )
        .input("param", Kind::Text, "Param name.")
        .input("id", Kind::Integer, "The row's current ID.")
        .option("newId", Kind::Integer, Value::Null, "Optional: the new ID.")
        .option("name", Kind::Text, Value::Null, "Optional: the new name ('' clears it).")
        .option("occurrence", Kind::Integer, 0, "Optional: which row when several share the ID (0 = first). Default 0.")
        .runs(set_row_id_and_name),
    ]
}

pub(super) fn resources() -> Vec<Resource> {
    vec![
Resource { uri:"smithbox://reference/mass-edit", name:"mass_edit_syntax",title:"Param mass edit syntax",description:"The param mass edit syntax and every search, operation and argument command (as get_mass_edit_help).",mime_type:"text/plain", read:mass_edit_syntax },
Resource { uri:"smithbox://params/{param}", name:"param_fields",title:"A param's fields",description:"A param's fields with types, descriptions, enum values and references (as describe_param with enum values).",mime_type:"application/json", read:param_fields },
]
}
