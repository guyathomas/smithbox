//! Public tool descriptions, defaults and argument order match the C# MCP catalogue.
use super::*;
pub(super) fn tools() -> Vec<Tool> {
    vec![
        Tool::reads(
            "list_animation_characters",
            "List animated characters",
            "Lists the characters that have animations (anibnd files), and the character open \
                in the Animation Editor.",
        )
        .option("filter", Kind::Text, Value::Null, "Optional: only names containing this text.")
        .runs(list_animation_characters),
        Tool::reads(
            "list_animations",
            "List a character's animations",
            "Lists a character's animations: name (e.g. a000_003000), ID, binder, whether its \
                behavior uses it, how many time act events it has, and whether the Animation Editor \
                has edits to it. Characters that share an animation set (e.g. c0000's) list that \
                set's animations.",
        )
        .input("character", Kind::Text, "Character from list_animation_characters, e.g. c3000.")
        .option("filter", Kind::Text, Value::Null, "Optional: only names containing this text.")
        .option("offset", Kind::Integer, 0, "Skip this many. Default 0.")
        .option("limit", Kind::Integer, 300, "At most this many. Default 300.")
        .runs(list_animations),
        Tool::reads(
            "get_animation",
            "Read an animation",
            "Reads one animation of a character: duration, frame rate and count, blend mode, \
                compression, how many bones it moves, root motion (where the character ends up, and \
                how far it travels), and its time act events. With bones, also samples those bones' \
                local transforms at the given times.",
        )
        .input("character", Kind::Text, "Character from list_animation_characters.")
        .input("animation", Kind::Text, "Animation name (a000_003000) or ID (3000).")
        .option("bones", Kind::Texts, Value::Null, "Optional: bone names to sample.")
        .option(
            "times",
            Kind::Numbers,
            Value::Null,
            "Optional, with bones: times in seconds. Default the start, middle and end.",
        )
        .runs(get_animation),
        Tool::reads(
            "get_animation_skeleton",
            "Read a character's skeleton",
            "Lists a character's animation skeleton: each bone's index, name, parent and \
                reference pose, and its float slots.",
        )
        .input("character", Kind::Text, "Character from list_animation_characters.")
        .option("filter", Kind::Text, Value::Null, "Optional: only bones whose name contains this text.")
        .runs(get_animation_skeleton),
    ]
}
