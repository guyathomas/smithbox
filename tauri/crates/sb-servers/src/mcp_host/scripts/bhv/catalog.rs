//! Public tool descriptions, defaults and argument order match the C# MCP catalogue.
use super::*;
pub(super) fn tools() -> Vec<Tool> {
    vec![
        Tool::reads(
            "list_bhv_files",
            "List AC6 behavior files",
            "Lists Armored Core VI's behavior files (.bhv inside each character's behbnd): \
                binder, file, kind (base, weapon), state and animation counts, and unsaved \
                changes.",
        )
        .option("filter", Kind::Text, Value::Null, "Optional: only binders or files whose name contains this text.")
        .runs(list_bhv_files),
        Tool::reads(
            "get_bhv_file",
            "Read an AC6 behavior file",
            "Reads a .bhv file: version and kind, the preamble's fields, its states (index, ID, \
                kind, animation, transitions), its animations (index, TAE animation ID), and the \
                struct counts. Read one part in detail with get_bhv_part.",
        )
        .input("binder", Kind::Text, "Binder (behbnd) name, e.g. c0200.")
        .input("file", Kind::Text, "File name, e.g. w315.bhv or basenormal.bhv.")
        .option("offset", Kind::Integer, 0, "Skip this many states. Default 0.")
        .option("limit", Kind::Integer, 300, "At most this many states and animations. Default 300.")
        .runs(get_bhv_file),
        Tool::reads(
            "get_bhv_part",
            "Read part of an AC6 behavior file",
            "Reads one part of a .bhv file by path: its record values (ID, Kind, \
                TargetStateIndex, condition Type and flags…) and the known fields in its data \
                (name, offset, type, value, meaning: enum name, state, animation or param row), \
                plus the raw bytes. A state also lists its transitions and conditions and how many \
                transitions lead into it. Paths: file, preamble, state/<i>, \
                state/<i>/transition/<j>, state/<i>/transition/<j>/condition/<k>, animation/<i>, \
                structc/<i>, structd/<i>, structd/<i>/da/<j> (indices from get_bhv_file).",
        )
        .input("binder", Kind::Text, "Binder (behbnd) name, e.g. c0200.")
        .input("file", Kind::Text, "File name, e.g. w315.bhv.")
        .input("path", Kind::Text, "The part's path, e.g. state/3 or state/3/transition/0.")
        .runs(get_bhv_part),
        Tool::new(
            "set_bhv_values",
            "Set values in an AC6 behavior file",
            "Sets values of one part of a .bhv file, as the Behavior Editor's Properties panel \
                does: record values by name (ID, Kind, TargetStateIndex, Type, Unk02, Unk03, Unk08, \
                Unk0B, Unk10) and data fields by the name get_bhv_part shows (e.g. \
                State_Animation), or raw data as '@<offset>:<u8|s16|s32|f32>' (e.g. '@0x1C:s32'). \
                One undoable edit per value. Paths: file, preamble, state/<i>, \
                state/<i>/transition/<j>, state/<i>/transition/<j>/condition/<k>, animation/<i>, \
                structc/<i>, structd/<i>, structd/<i>/da/<j> (indices from get_bhv_file).",
            Hints { idempotent: Some(true), ..Hints::DESTRUCTIVE },
        )
        .input("binder", Kind::Text, "Binder (behbnd) name.")
        .input("file", Kind::Text, "File name.")
        .input("path", Kind::Text, "The part's path, e.g. state/3/transition/0.")
        .input("values", Kind::TextMap, "Name → value, e.g. {\"TargetStateIndex\":\"12\",\"State_Animation\":\"4\"}.")
        .runs(set_bhv_values),
        Tool::new(
            "add_bhv_entry",
            "Add to an AC6 behavior file",
            "Adds a state, animation, transition or condition to a .bhv file, or duplicates one \
                (copyOf). New states and animations go at the end (a new state gets a free ID); a \
                new transition goes at the end of its state, a duplicate right after the original. \
                One undoable edit.",
            Hints { idempotent: Some(false), ..Hints::ADDITIVE },
        )
        .input("binder", Kind::Text, "Binder (behbnd) name.")
        .input("file", Kind::Text, "File name.")
        .input("kind", Kind::Text, "What to add: state, animation, transition or condition.")
        .option("state", Kind::Integer, Value::Null, "For a transition or condition: the state index.")
        .option("transition", Kind::Integer, Value::Null, "For a condition: the transition index.")
        .option(
            "copyOf",
            Kind::Integer,
            Value::Null,
            "Optional: the index of the entry to duplicate (a state, animation, transition or \
                condition of the same parent).",
        )
        .option("target", Kind::Integer, Value::Null, "Optional, for a new transition: the target state index.")
        .runs(add_bhv_entry),
        Tool::new(
            "delete_bhv_entry",
            "Delete from an AC6 behavior file",
            "Deletes a state, animation, transition or condition of a .bhv file. Deleting a \
                state drops the transitions into it and renumbers the rest (and the preamble's \
                state slots); deleting an animation renumbers the states' animation references. One \
                undoable edit. Paths: file, preamble, state/<i>, state/<i>/transition/<j>, \
                state/<i>/transition/<j>/condition/<k>, animation/<i>, structc/<i>, structd/<i>, \
                structd/<i>/da/<j> (indices from get_bhv_file).",
            Hints { idempotent: Some(false), ..Hints::DESTRUCTIVE },
        )
        .input("binder", Kind::Text, "Binder (behbnd) name.")
        .input("file", Kind::Text, "File name.")
        .input(
            "path",
            Kind::Text,
            "Path of what to delete: state/<i>, animation/<i>, state/<i>/transition/<j> or \
                state/<i>/transition/<j>/condition/<k>.",
        )
        .runs(delete_bhv_entry),
        Tool::new(
            "select_bhv",
            "Show an AC6 behavior file part",
            "Shows a .bhv file, and optionally a state, transition, condition or animation in \
                it, in the Behavior Editor. Paths: file, preamble, state/<i>, \
                state/<i>/transition/<j>, state/<i>/transition/<j>/condition/<k>, animation/<i>, \
                structc/<i>, structd/<i>, structd/<i>/da/<j> (indices from get_bhv_file).",
            Hints { idempotent: Some(true), ..Hints::ADDITIVE },
        )
        .input("binder", Kind::Text, "Binder (behbnd) name.")
        .input("file", Kind::Text, "File name.")
        .option("path", Kind::Text, Value::Null, "Optional: the part's path.")
        .runs(select_bhv),
    ]
}
