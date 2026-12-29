//! Public tool descriptions, defaults and argument order match the C# MCP catalogue.
use super::*;
pub(super) fn tools() -> Vec<Tool> {
    vec![
        Tool::reads(
            "list_emevd_files",
            "List event script files",
            "Lists the project's event script (EMEVD) files: name (common, common_func, or a \
                map ID such as m10_00_00_00), whether the project has its own copy, the event count \
                once read, and unsaved changes.",
        )
        .option("filter", Kind::Text, Value::Null, "Optional: only files whose name contains this text.")
        .runs(list_emevd_files),
        Tool::reads(
            "list_emevd_events",
            "List the events of a script",
            "Lists the events in an event script file: ID, name, instruction count, parameter \
                count and rest behaviour. Reads the file if needed.",
        )
        .input("file", Kind::Text, "File name from list_emevd_files, e.g. m10_00_00_00 or common_func.")
        .option("filter", Kind::Text, Value::Null, "Optional: only events whose ID or name contains this text.")
        .option(
            "instruction",
            Kind::Text,
            Value::Null,
            "Optional: only events using this instruction (its name, or bank[id] such as 2003[66]).",
        )
        .runs(list_emevd_events),
        Tool::reads(
            "get_emevd_event",
            "Read an event",
            "An event's instructions in order: index (used by set_emevd_args), bank[id], name, \
                and args with their name, type and value (enum values by name). An arg filled from \
                the event's parameters at run time shows 'param' (e.g. X0_4: source byte 0, 4 \
                bytes); setting it changes only the default. Instructions whose bytes fit no known \
                layout show raw hex.",
        )
        .input("file", Kind::Text, "File name from list_emevd_files.")
        .input("eventId", Kind::Long, "Event ID from list_emevd_events.")
        .runs(get_emevd_event),
        Tool::new(
            "set_emevd_args",
            "Set instruction args",
            "Sets args of one instruction of an event, as one undoable edit. Args are named as \
                get_emevd_event shows them (or by position, '0', '1', ...); values are numbers or \
                enum value names. The instruction keeps its layout: this changes values, not which \
                instruction it is.",
            Hints { idempotent: Some(true), ..Hints::DESTRUCTIVE },
        )
        .input("file", Kind::Text, "File name from list_emevd_files.")
        .input("eventId", Kind::Long, "Event ID from list_emevd_events.")
        .input("instructionIndex", Kind::Integer, "Instruction index from get_emevd_event.")
        .input(
            "args",
            Kind::TextMap,
            "Arg name (or position) to new value, e.g. {\"Event Flag ID\": \"11000800\", \
                \"State\": \"ON\"}.",
        )
        .runs(set_emevd_args),
        Tool::new(
            "insert_emevd_instruction",
            "Insert an instruction",
            "Inserts one instruction into an event, as one undoable edit: either a new one from \
                the game's instruction layouts ('instruction': its name or bank[id], required args \
                at their defaults), or a copy of an existing instruction ('copyFromIndex', from \
                this event or another event or file). 'args' then sets its values by name or \
                position, as set_emevd_args does. It goes after the instruction at 'afterIndex' \
                (-1: the top of the event); when that instruction heads a block (a skip or goto \
                with the lines it covers) it goes after the whole block. Skip counts and parameters \
                of the other lines are kept right. A copy keeps the parameters that fill its args \
                only within the same event. Refused when the edit would add a problem the event \
                didn't have (as the editor's Problems tool sees it).",
            Hints { idempotent: Some(false), ..Hints::DESTRUCTIVE },
        )
        .input("file", Kind::Text, "File name from list_emevd_files.")
        .input("eventId", Kind::Long, "Event ID from list_emevd_events.")
        .input(
            "afterIndex",
            Kind::Integer,
            "Insert after this instruction index (from get_emevd_event); -1 for the top of the event.",
        )
        .option(
            "instruction",
            Kind::Text,
            Value::Null,
            "For a new instruction: its name or bank[id], e.g. 2003[66] or 'Set Event Flag'. \
                Leave out when copying.",
        )
        .option(
            "copyFromIndex",
            Kind::Integer,
            -1,
            "For a copy: the index of the instruction to copy. Leave out (-1) for a new instruction.",
        )
        .option(
            "copyFromEventId",
            Kind::Long,
            Value::Null,
            "For a copy from another event: its ID. Default: this event.",
        )
        .option("copyFromFile", Kind::Text, Value::Null, "For a copy from another file: its name. Default: this file.")
        .option(
            "args",
            Kind::TextMap,
            Value::Null,
            "Optional: arg name (or position) to value for the new instruction, e.g. {\"Target \
                Event Flag ID\": \"1042360002\"}.",
        )
        .runs(insert_emevd_instruction),
        Tool::new(
            "delete_emevd_instruction",
            "Delete an instruction",
            "Deletes one instruction from an event, as one undoable edit. When it heads a block \
                (a skip or goto with the lines it covers, or a condition of one) the whole block \
                goes, as in the editor. Skip counts and parameters of the other lines are kept \
                right; the instruction's own parameters go with it. Refused when the edit would add \
                a problem the event didn't have (e.g. a goto losing its label).",
            Hints { idempotent: Some(false), ..Hints::DESTRUCTIVE },
        )
        .input("file", Kind::Text, "File name from list_emevd_files.")
        .input("eventId", Kind::Long, "Event ID from list_emevd_events.")
        .input("instructionIndex", Kind::Integer, "Instruction index from get_emevd_event.")
        .runs(delete_emevd_instruction),
        Tool::new(
            "add_emevd_event",
            "Add an event",
            "Adds an event to a file, as one undoable edit: an empty one, or a copy of an \
                existing event (its instructions and parameters) from this file or another. It is \
                placed in ID order. A new event does nothing until something starts it: add an \
                Initialize Event instruction (2000[0]) to event 0 or 50 with \
                insert_emevd_instruction.",
            Hints { idempotent: Some(false), ..Hints::ADDITIVE },
        )
        .input("file", Kind::Text, "File name from list_emevd_files.")
        .input("eventId", Kind::Long, "ID for the new event. Must not be in use in the file.")
        .option("copyFromEventId", Kind::Long, Value::Null, "Optional: ID of an event to copy.")
        .option("copyFromFile", Kind::Text, Value::Null, "Optional: file to copy from. Default: this file.")
        .option(
            "restBehavior",
            Kind::Text,
            Value::Null,
            "For an empty event: 'Default', 'Restart' or 'End' (what it does when the player \
                rests). Default 'Default'.",
        )
        .runs(add_emevd_event),
        Tool::new(
            "delete_emevd_event",
            "Delete an event",
            "Deletes an event from a file, as one undoable edit. Instructions in the file that \
                start it are left in place, and counted in the result.",
            Hints { idempotent: Some(false), ..Hints::DESTRUCTIVE },
        )
        .input("file", Kind::Text, "File name from list_emevd_files.")
        .input("eventId", Kind::Long, "Event ID from list_emevd_events.")
        .runs(delete_emevd_event),
        Tool::reads(
            "select_emevd_event",
            "Show an event",
            "Selects an event (and optionally an instruction) in the EMEVD Editor, to show it \
                to the user. Changes no data.",
        )
        .input("file", Kind::Text, "File name from list_emevd_files.")
        .input("eventId", Kind::Long, "Event ID from list_emevd_events.")
        .option("instructionIndex", Kind::Integer, -1, "Optional: instruction index to select.")
        .runs(select_emevd_event),
    ]
}

pub(super) fn resources() -> Vec<Resource> {
    vec![
Resource { uri:"smithbox://emevd/instructions", name:"emevd_instructions",title:"EMEVD instructions",description:"Every EMEVD instruction of the project's game, by bank[id], with its arguments (type, enum, what it refers to), then the enums. The EMEVD Editor's instruction catalogue.",mime_type:"text/plain", read:emevd_instructions },
]
}
