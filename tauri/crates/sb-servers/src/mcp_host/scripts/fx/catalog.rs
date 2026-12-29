//! Public tool descriptions, defaults and argument order match the C# MCP catalogue.
use super::*;
pub(super) fn tools() -> Vec<Tool> {
    vec![
        Tool::reads(
            "list_effects",
            "List effects",
            "Lists the project's effects (SFX): ID, name (the Particles alias), the binders \
                holding it, whether it has unsaved changes and how it differs from the game's \
                files. The first call waits for the effect index to be built.",
        )
        .option("filter", Kind::Text, Value::Null, "Optional: only IDs or names containing this text.")
        .option("changedOnly", Kind::Flag, false, "Optional: only effects that differ from the game's files.")
        .option("offset", Kind::Integer, 0, "Skip this many. Default 0.")
        .option("limit", Kind::Integer, 200, "At most this many. Default 200.")
        .runs(list_effects),
        Tool::reads(
            "get_effect",
            "Read an effect",
            "Reads an effect's structure: its states (with exits and conditions), and its node \
                tree with each node's kind, the effect a proxy starts, and its actions by address \
                (e.g. 'r/0/2#3'). Pass node to read one branch. Use get_effect_action for an \
                action's values.",
        )
        .input("id", Kind::Integer, "Effect ID from list_effects.")
        .option("node", Kind::Text, Value::Null, "Optional: a node address, e.g. 'r/0', to list only that branch.")
        .runs(get_effect),
        Tool::reads(
            "get_effect_action",
            "Read an effect action",
            "Reads one action of an effect (by address from get_effect): its type and each \
                value's name, kind, value (display units, as the Inspector shows them), enum \
                choices and description. Curves are described, not listed point by point.",
        )
        .input("id", Kind::Integer, "Effect ID from list_effects.")
        .input("action", Kind::Text, "Action address from get_effect, e.g. 'r/0/2#3'.")
        .option(
            "includeUnknown",
            Kind::Flag,
            false,
            "Optional: include values the editor marks as unknown. Default false.",
        )
        .runs(get_effect_action),
        Tool::reads(
            "find_effect_uses",
            "Find where an effect is used",
            "Lists what an effect starts (its proxies' targets), the effects that start it, and \
                the param rows that name it. Time act and map uses are included when the FX \
                Editor's reference scan has run (it is started from the editor's Usage tool). The \
                first call may wait for the effect scan.",
        )
        .input("id", Kind::Integer, "Effect ID.")
        .runs(find_effect_uses),
        Tool::new(
            "set_effect_values",
            "Edit effect values",
            "Changes values of one effect action (from get_effect_action), as one undoable \
                edit. Give numbers in the display units get_effect_action shows; vectors and \
                colours as 'a, b, c'; true/false for bools; an enum value by number or name; int \
                lists as '1, 2, 3'. Curves can't be set here.",
            Hints { idempotent: Some(true), ..Hints::DESTRUCTIVE },
        )
        .input("id", Kind::Integer, "Effect ID.")
        .input("action", Kind::Text, "Action address from get_effect, e.g. 'r/0/2#3'.")
        .input("values", Kind::TextMap, "Value name to new value.")
        .runs(set_effect_values),
        Tool::reads(
            "select_effect",
            "Show an effect",
            "Opens an effect in the FX Editor, to show it to the user. Changes no data.",
        )
        .input("id", Kind::Integer, "Effect ID.")
        .runs(select_effect),
    ]
}
