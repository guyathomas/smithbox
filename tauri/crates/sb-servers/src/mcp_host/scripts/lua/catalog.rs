//! Public tool descriptions, defaults and argument order match the C# MCP catalogue.
use super::*;
pub(super) fn tools() -> Vec<Tool> {
    vec![
        Tool::reads(
            "list_lua_files",
            "List Lua binders",
            "Lists the project's Lua binders (*.luabnd): name (e.g. 430000_battle, \
                m10_00_00_00), kind (Battle, Logic, Common, Map, Other), whether the project has \
                its own copy, and unsaved changes.",
        )
        .option("filter", Kind::Text, Value::Null, "Optional: only binders whose name contains this text.")
        .option("kind", Kind::Text, Value::Null, "Optional: only this kind (Battle, Logic, Common, Map, Other).")
        .option("offset", Kind::Integer, 0, "Binders to skip (for paging). Default 0.")
        .option("limit", Kind::Integer, 300, "Binders to return, at most 1000. Default 300.")
        .runs(list_lua_files),
        Tool::reads(
            "list_lua_scripts",
            "List the scripts in a Lua binder",
            "Lists the Lua scripts in a binder: entry name (e.g. 430000_battle.lua), kind, goal \
                ID and character, and unsaved changes. Loads the binder if needed.",
        )
        .input("file", Kind::Text, "Binder name from list_lua_files, e.g. 430000_battle.")
        .runs(list_lua_scripts),
        Tool::reads(
            "get_lua_script",
            "Read a Lua script",
            "A Lua script's text (vanilla bytecode is decompiled, which can take a moment the \
                first time), with line numbers, plus its syntax problems and whether it can be \
                saved. Long scripts are returned in pages of lines.",
        )
        .input("file", Kind::Text, "Binder name from list_lua_files.")
        .option(
            "entry",
            Kind::Text,
            Value::Null,
            "Optional: entry name from list_lua_scripts; default the binder's first script.",
        )
        .option("startLine", Kind::Integer, 1, "First line to return (1-based). Default 1.")
        .option("lineCount", Kind::Integer, 2000, "Lines to return, at most 2000. Default 2000.")
        .option("lineNumbers", Kind::Flag, true, "Prefix each line with its number. Default true.")
        .runs(get_lua_script),
        Tool::reads(
            "search_lua",
            "Search Lua scripts",
            "Finds lines containing a text (ignoring case) in one binder's scripts, or in every \
                script that is already decompiled (searching all binders would decompile every \
                script, which is slow). Returns the binder, entry, line number and line.",
        )
        .input("text", Kind::Text, "Text to find.")
        .option(
            "file",
            Kind::Text,
            Value::Null,
            "Optional: a binder name; its scripts are decompiled if needed. Without it, only \
                scripts already decompiled are searched.",
        )
        .runs(search_lua),
        Tool::new(
            "set_lua_script",
            "Replace a Lua script's text",
            "Replaces a script's whole text, as one undoable edit. Prefer replace_lua_text for \
                small changes. The result reports syntax problems; a script with problems stays \
                edited but can't be saved until fixed.",
            Hints { idempotent: Some(true), ..Hints::DESTRUCTIVE },
        )
        .input("file", Kind::Text, "Binder name from list_lua_files.")
        .input("entry", Kind::Text, "Entry name from list_lua_scripts.")
        .input("text", Kind::Text, "The new text of the whole script.")
        .runs(set_lua_script),
        Tool::new(
            "replace_lua_text",
            "Edit part of a Lua script",
            "Replaces an exact piece of a script's text (case and whitespace must match) with \
                new text, as one undoable edit. The piece must occur once unless all is true. \
                Reports syntax problems after the edit.",
            Hints::DESTRUCTIVE,
        )
        .input("file", Kind::Text, "Binder name from list_lua_files.")
        .input("entry", Kind::Text, "Entry name from list_lua_scripts.")
        .input("find", Kind::Text, "The exact text to replace (without the line-number prefix get_lua_script adds).")
        .input("replace", Kind::Text, "The new text.")
        .option("all", Kind::Flag, false, "Replace every occurrence instead of requiring one. Default false.")
        .runs(replace_lua_text),
        Tool::reads(
            "select_lua_script",
            "Show a Lua script",
            "Selects a script in the Lua Editor and scrolls to a line, to show it to the user. \
                Changes no data.",
        )
        .input("file", Kind::Text, "Binder name from list_lua_files.")
        .option("entry", Kind::Text, Value::Null, "Optional: entry name; default the binder's first script.")
        .option("line", Kind::Integer, 0, "Optional: line to show (1-based).")
        .runs(select_lua_script),
    ]
}
