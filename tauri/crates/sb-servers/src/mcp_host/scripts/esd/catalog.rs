//! Public tool descriptions, defaults and argument order match the C# MCP catalogue.
use super::*;
pub(super) fn tools() -> Vec<Tool> {
    vec![
        Tool::reads(
            "list_esd_files",
            "List state machine files",
            "Lists the project's ESD files (binders such as t000000.talkesdbnd, or loose .esd \
                files): name (used by the other ESD tools), kind (Talk, Menu, Chr, AI, Event, \
                Other), the ESD count once read, and unsaved changes.",
        )
        .option("filter", Kind::Text, Value::Null, "Optional: only files whose name contains this text.")
        .option("kind", Kind::Text, Value::Null, "Optional: only this kind (Talk, Menu, Chr, AI, Event, Other).")
        .runs(list_esd_files),
        Tool::reads(
            "get_esd",
            "Read a state machine",
            "Without machine: the file's ESDs and each one's machines (ID, label, name, state \
                count). With machine: every state with its entry/exit/while commands and its \
                conditions (test expression, target state, pass commands, sub-conditions). Each \
                condition has a path ('0', '0.1' for a sub-condition) used by set_esd_condition. \
                Expressions are in the editor's text form, e.g. GetEventFlag(1234) == 1.",
        )
        .input("file", Kind::Text, "File name from list_esd_files.")
        .option("esd", Kind::Text, Value::Null, "Optional: the ESD in a binder (its name); default the first.")
        .option(
            "machine",
            Kind::Text,
            Value::Null,
            "Optional: machine ID (as get_esd lists it; sub-machines as x1, x2...).",
        )
        .option("state", Kind::Long, Value::Null, "Optional: only this state ID.")
        .runs(get_esd),
        Tool::new(
            "set_esd_condition",
            "Edit an ESD condition",
            "Changes a condition of a state, as one undoable edit: its test expression (editor \
                text form, e.g. 'GetEventFlag(1234) == 1 && f57(0) != 1'), and/or the state it goes \
                to ('none' for a condition that only leads to sub-conditions). A condition shared \
                by several states changes in all of them.",
            Hints { idempotent: Some(true), ..Hints::DESTRUCTIVE },
        )
        .input("file", Kind::Text, "File name from list_esd_files.")
        .input("machine", Kind::Text, "Machine ID.")
        .input("state", Kind::Long, "State ID.")
        .input("condition", Kind::Text, "Condition path from get_esd, e.g. '0' or '0.1'.")
        .option("test", Kind::Text, Value::Null, "Optional: the new test expression.")
        .option("target", Kind::Text, Value::Null, "Optional: the new target state ID, or 'none'.")
        .option("esd", Kind::Text, Value::Null, "Optional: the ESD in a binder; default the first.")
        .runs(set_esd_condition),
        Tool::new(
            "set_esd_command_args",
            "Edit ESD command args",
            "Sets args of one command, as one undoable edit. The command is in a state's \
                'entry', 'exit' or 'while' list, or a condition's 'pass' list (give the condition \
                path). Args are by position ('0', '1', ...) and take expressions in the editor's \
                text form (usually a number).",
            Hints { idempotent: Some(true), ..Hints::DESTRUCTIVE },
        )
        .input("file", Kind::Text, "File name from list_esd_files.")
        .input("machine", Kind::Text, "Machine ID.")
        .input("state", Kind::Long, "State ID.")
        .input("list", Kind::Text, "'entry', 'exit', 'while' or 'pass'.")
        .input("command", Kind::Integer, "Command index in that list (from get_esd).")
        .input("args", Kind::TextMap, "Arg position to new expression, e.g. {\"0\": \"10010100\", \"2\": \"1\"}.")
        .option("condition", Kind::Text, Value::Null, "For 'pass': the condition path, e.g. '0'.")
        .option("esd", Kind::Text, Value::Null, "Optional: the ESD in a binder; default the first.")
        .runs(set_esd_command_args),
        Tool::reads(
            "select_esd_state",
            "Show an ESD state",
            "Selects a machine (and optionally a state) in the ESD Editor, to show it to the \
                user. Changes no data.",
        )
        .input("file", Kind::Text, "File name from list_esd_files.")
        .input("machine", Kind::Text, "Machine ID.")
        .option("state", Kind::Long, Value::Null, "Optional: state ID.")
        .option("esd", Kind::Text, Value::Null, "Optional: the ESD in a binder; default the first.")
        .runs(select_esd_state),
        Tool::new(
            "add_esd_state",
            "Add an ESD state",
            "Adds a state to a machine, empty or a copy of another state, as one undoable edit. \
                It gets the next free ID. Nothing leads to it yet: add a condition to another state \
                with set_esd_condition.",
            Hints::ADDITIVE,
        )
        .input("file", Kind::Text, "File name from list_esd_files.")
        .input("machine", Kind::Text, "Machine ID.")
        .option("copyOf", Kind::Long, Value::Null, "Optional: a state to copy (its commands and conditions).")
        .option(
            "after",
            Kind::Long,
            Value::Null,
            "Optional: the state to put it after in the list. Default: the copied state, else the end.",
        )
        .option("esd", Kind::Text, Value::Null, "Optional: the ESD in a binder; default the first.")
        .runs(add_esd_state),
        Tool::new(
            "delete_esd_state",
            "Delete an ESD state",
            "Deletes a state, as one undoable edit. Refused for state 0 (where the machine \
                starts) and for a state a condition still leads to: change those conditions first.",
            Hints::DESTRUCTIVE,
        )
        .input("file", Kind::Text, "File name from list_esd_files.")
        .input("machine", Kind::Text, "Machine ID.")
        .input("state", Kind::Long, "State ID.")
        .option("esd", Kind::Text, Value::Null, "Optional: the ESD in a binder; default the first.")
        .runs(delete_esd_state),
        Tool::new(
            "add_esd_machine",
            "Add an ESD machine",
            "Adds a state machine, as one undoable edit: a copy of another, or a new one (state \
                0 going to state 1, which returns; in Demon's Souls an entry machine with one empty \
                state). It gets the next free ID.",
            Hints::ADDITIVE,
        )
        .input("file", Kind::Text, "File name from list_esd_files.")
        .option("copyOf", Kind::Text, Value::Null, "Optional: a machine to copy.")
        .option("esd", Kind::Text, Value::Null, "Optional: the ESD in a binder; default the first.")
        .runs(add_esd_machine),
        Tool::new(
            "delete_esd_machine",
            "Delete an ESD machine",
            "Deletes a state machine, as one undoable edit. Refused for the last machine and \
                for one another machine still calls.",
            Hints::DESTRUCTIVE,
        )
        .input("file", Kind::Text, "File name from list_esd_files.")
        .input("machine", Kind::Text, "Machine ID.")
        .option("esd", Kind::Text, Value::Null, "Optional: the ESD in a binder; default the first.")
        .runs(delete_esd_machine),
    ]
}

pub(super) fn resources() -> Vec<Resource> {
    vec![
Resource { uri:"smithbox://esd/{kind}", name:"esd_functions",title:"ESD commands and functions",description:"The ESD commands (bank:id) and functions (id) of one script kind (talk, chr, menu, event or ai) for the project's game, with arguments and return values, then the enums. The ESD Editor's catalogue.",mime_type:"text/plain", read:esd_functions },
]
}
