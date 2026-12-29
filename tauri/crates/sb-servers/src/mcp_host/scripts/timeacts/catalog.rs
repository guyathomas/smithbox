//! Public tool descriptions, defaults and argument order match the C# MCP catalogue.
use super::*;
pub(super) fn tools() -> Vec<Tool> {
    vec![
        Tool::reads(
            "list_time_act_sources",
            "List time act sources",
            "Lists the project's time act sources (a character's or asset's animation binder; \
                for AC6 also behaviors): name (e.g. c0000, c2010), list (Character, Asset, \
                Behavior) and unsaved changes. The list is built in the background after the \
                project loads; 'scanning' is true until it is complete.",
        )
        .option("filter", Kind::Text, Value::Null, "Optional: only sources whose name contains this text.")
        .option("list", Kind::Text, Value::Null, "Optional: 'character', 'asset' or 'behavior'.")
        .option("offset", Kind::Integer, 0, "Sources to skip (for paging). Default 0.")
        .option("limit", Kind::Integer, 300, "Sources to return, at most 1000. Default 300.")
        .runs(list_time_act_sources),
        Tool::reads(
            "list_time_act_animations",
            "List a source's animations",
            "Lists the animations of a time act source: name (e.g. a000_003000, used by the \
                other time act tools), the time act file holding it, and its event count. Reads the \
                source's time acts if needed.",
        )
        .input("source", Kind::Text, "Source name from list_time_act_sources, e.g. c2010.")
        .option("filter", Kind::Text, Value::Null, "Optional: only animations whose name contains this text.")
        .option("eventType", Kind::Integer, Value::Null, "Optional: only animations with an event of this type ID.")
        .option("offset", Kind::Integer, 0, "Animations to skip (for paging). Default 0.")
        .option("limit", Kind::Integer, 300, "Animations to return, at most 1000. Default 300.")
        .runs(list_time_act_animations),
        Tool::reads(
            "get_time_act_animation",
            "Read an animation's events",
            "The events of an animation: index (used by set_time_act_event), type ID and name, \
                start and end time (seconds), and parameters by name. Events with no matching \
                template show no parameters.",
        )
        .input("source", Kind::Text, "Source name from list_time_act_sources.")
        .input(
            "animation",
            Kind::Text,
            "Animation name from list_time_act_animations, e.g. a000_003000 (or its full ID).",
        )
        .option("eventType", Kind::Integer, Value::Null, "Optional: only events of this type ID.")
        .runs(get_time_act_animation),
        Tool::new(
            "set_time_act_event",
            "Edit a time act event",
            "Changes one event of an animation, as one undoable edit: its start and/or end time \
                (seconds) and/or parameters by name (from get_time_act_animation). Values keep the \
                parameter's type; true/false for bools.",
            Hints { idempotent: Some(true), ..Hints::DESTRUCTIVE },
        )
        .input("source", Kind::Text, "Source name from list_time_act_sources.")
        .input("animation", Kind::Text, "Animation name from list_time_act_animations.")
        .input("eventIndex", Kind::Integer, "Event index from get_time_act_animation.")
        .option(
            "params",
            Kind::TextMap,
            Value::Null,
            "Optional: parameter name to new value, e.g. {\"BehaviorJudgeID\": \"100\"}.",
        )
        .option("start", Kind::Number, Value::Null, "Optional: new start time in seconds.")
        .option("end", Kind::Number, Value::Null, "Optional: new end time in seconds.")
        .runs(set_time_act_event),
        Tool::reads(
            "select_time_act_animation",
            "Show an animation",
            "Opens a source in the Time Act Editor and selects an animation, to show it to the \
                user (this loads the source's model in the viewport). Changes no data.",
        )
        .input("source", Kind::Text, "Source name from list_time_act_sources.")
        .input("animation", Kind::Text, "Animation name from list_time_act_animations.")
        .runs(select_time_act_animation),
        Tool::new(
            "add_time_act_event",
            "Add a time act event",
            "Adds an event to an animation, with the type's default parameters, as one undoable \
                edit. Returns its index; set its parameters afterwards with set_time_act_event.",
            Hints::ADDITIVE,
        )
        .input("source", Kind::Text, "Source name from list_time_act_sources.")
        .input("animation", Kind::Text, "Animation name from list_time_act_animations.")
        .input(
            "type",
            Kind::Text,
            "Event type: its number, or its name from the game's templates (as \
                get_time_act_animation shows).",
        )
        .input("start", Kind::Number, "Start time in seconds.")
        .option("end", Kind::Number, Value::Null, "Optional: end time in seconds. Default: start + 10 frames.")
        .runs(add_time_act_event),
        Tool::new(
            "delete_time_act_events",
            "Delete time act events",
            "Deletes events of an animation by index (from get_time_act_animation), as one \
                undoable edit. The events after them move down, so read the animation again before \
                using indices.",
            Hints::DESTRUCTIVE,
        )
        .input("source", Kind::Text, "Source name from list_time_act_sources.")
        .input("animation", Kind::Text, "Animation name from list_time_act_animations.")
        .input("eventIndices", Kind::Integers, "Event indices.")
        .runs(delete_time_act_events),
    ]
}

pub(super) fn resources() -> Vec<Resource> {
    vec![
Resource { uri:"smithbox://timeacts/events", name:"time_act_events",title:"Time act event types",description:"The time act event types of the project's game (the character event set): each type's ID, name and parameters, with their annotated names and descriptions, and the params or aliases they refer to.",mime_type:"text/plain", read:time_act_events },
]
}
