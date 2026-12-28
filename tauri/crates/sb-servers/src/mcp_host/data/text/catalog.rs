//! Public tool descriptions, defaults and argument order match the C# MCP catalogue.
use super::*;
pub(super) fn tools() -> Vec<Tool> {
    vec![
        Tool::reads(
            "list_text_files",
            "List text files",
            "Lists the project's text files (each holds several FMGs), with their language and \
                whether they have unsaved changes. Paths are what the other text tools take.",
        )
        .option(
            "language",
            Kind::Text,
            Value::Null,
            "Optional: only files of this language (e.g. English, or the folder name like engus).",
        )
        .runs(list_text_files),
        Tool::reads(
            "list_fmgs",
            "List FMGs in a text file",
            "Lists the FMGs (text tables such as item names or descriptions) in a text file: \
                ID, name and entry count.",
        )
        .input(
            "file",
            Kind::Text,
            "Text file path from list_text_files, or its file name when only one language has it.",
        )
        .runs(list_fmgs),
        Tool::reads(
            "get_text",
            "Get text entries",
            "Text entries of an FMG, by ID. With no IDs, lists the entries a page at a time.",
        )
        .input("file", Kind::Text, "Text file path from list_text_files.")
        .input("fmg", Kind::Text, "FMG ID or name from list_fmgs.")
        .option("ids", Kind::Integers, Value::Null, "Optional: entry IDs. Missing IDs come back with found = false.")
        .option("offset", Kind::Integer, 0, "Without ids: entries to skip. Default 0.")
        .option("limit", Kind::Integer, 100, "Without ids: entries to return, at most 500. Default 100.")
        .runs(get_text),
        Tool::reads(
            "search_text",
            "Search text",
            "Finds text entries containing a string (ignoring case), across files and FMGs, or within one.",
        )
        .input("query", Kind::Text, "Text to look for.")
        .option(
            "language",
            Kind::Text,
            Value::Null,
            "Optional: only files of this language (e.g. English or engus). Recommended, as \
                each language repeats the same entries.",
        )
        .option("file", Kind::Text, Value::Null, "Optional: only this text file.")
        .option("fmg", Kind::Text, Value::Null, "Optional: only this FMG (ID or name); needs file.")
        .option("limit", Kind::Integer, 50, "Results to return, at most 500. Default 50.")
        .runs(search_text),
        Tool::new(
            "set_text",
            "Set a text entry",
            "Sets the text of an FMG entry, or adds the entry when the ID doesn't exist (as one \
                undoable edit). Line breaks are ordinary newline characters.",
            Hints { idempotent: Some(true), ..Hints::DESTRUCTIVE },
        )
        .input("file", Kind::Text, "Text file path from list_text_files.")
        .input("fmg", Kind::Text, "FMG ID or name from list_fmgs.")
        .input("id", Kind::Integer, "Entry ID.")
        .input("text", Kind::Text, "The new text.")
        .runs(set_text),
        Tool::new(
            "delete_text",
            "Delete a text entry",
            "Deletes an FMG entry, and by default the entries of its group, as one undoable edit.",
            Hints { idempotent: Some(true), ..Hints::DESTRUCTIVE },
        )
        .input("file", Kind::Text, "Text file path from list_text_files.")
        .input("fmg", Kind::Text, "FMG ID or name from list_fmgs.")
        .input("id", Kind::Integer, "Entry ID.")
        .option(
            "group",
            Kind::Flag,
            true,
            "Default true: also the entries with this ID in the FMGs grouped with this one (an \
                item's name, summary and description), as the Text Editor does with grouped entries \
                on.",
        )
        .runs(delete_text),
        Tool::new(
            "change_text_id",
            "Change a text entry's ID",
            "Changes an FMG entry's ID, and by default its group's, as one undoable edit. The \
                new ID must be free in each FMG changed. Params that point at the old ID are not \
                changed.",
            Hints { idempotent: Some(true), ..Hints::DESTRUCTIVE },
        )
        .input("file", Kind::Text, "Text file path from list_text_files.")
        .input("fmg", Kind::Text, "FMG ID or name from list_fmgs.")
        .input("id", Kind::Integer, "Entry ID.")
        .input("newId", Kind::Integer, "The new ID.")
        .option(
            "group",
            Kind::Flag,
            true,
            "Default true: also the entries with this ID in the FMGs grouped with this one (an \
                item's name, summary and description), as the Text Editor does with grouped entries \
                on.",
        )
        .runs(change_text_id),
        Tool::new(
            "duplicate_text",
            "Duplicate a text entry",
            "Copies an FMG entry to a new ID, and by default its group's entries, as one \
                undoable edit. The new ID must be free in each FMG. Use set_text afterwards to \
                change the copies.",
            Hints::ADDITIVE,
        )
        .input("file", Kind::Text, "Text file path from list_text_files.")
        .input("fmg", Kind::Text, "FMG ID or name from list_fmgs.")
        .input("id", Kind::Integer, "Entry ID to copy.")
        .input("newId", Kind::Integer, "ID for the copy.")
        .option(
            "group",
            Kind::Flag,
            true,
            "Default true: also the entries with this ID in the FMGs grouped with this one (an \
                item's name, summary and description), as the Text Editor does with grouped entries \
                on.",
        )
        .runs(duplicate_text),
    ]
}
