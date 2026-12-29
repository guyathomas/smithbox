//! Public tool descriptions, defaults and argument order match the C# MCP catalogue.
use super::*;
pub(super) fn tools() -> Vec<Tool> {
    vec![
        Tool::reads(
            "list_sound_banks",
            "List sound banks",
            "Lists the sound banks (FMOD .fsb / sound binders, or Wwise .bnk): name, group, \
                language, kind, alias, whether the project has its own copy, and the sound count \
                once read.",
        )
        .option("filter", Kind::Text, Value::Null, "Optional: only names, groups or aliases containing this text.")
        .option("offset", Kind::Integer, 0, "Skip this many. Default 0.")
        .option("limit", Kind::Integer, 300, "At most this many. Default 300.")
        .runs(list_sound_banks),
        Tool::reads(
            "get_sound_bank",
            "Read a sound bank",
            "Reads a sound bank: its sounds (index, media ID, name, length, channels, sample \
                rate, codec, streamed, sound ID and alias, the events that play it) and its \
                events.",
        )
        .input(
            "bank",
            Kind::Text,
            "Bank name or path from list_sound_banks. Wwise banks in several languages need the path.",
        )
        .option(
            "filter",
            Kind::Text,
            Value::Null,
            "Optional: only sounds and events whose name, ID or alias contains this text.",
        )
        .option("offset", Kind::Integer, 0, "Skip this many sounds. Default 0.")
        .option("limit", Kind::Integer, 200, "At most this many sounds (and events). Default 200.")
        .runs(get_sound_bank),
        Tool::reads(
            "search_sounds",
            "Search sounds",
            "Finds the sound events for a sound ID (806100, s000806100, Play_s000806100), a \
                Sounds alias name, or part of an event name, and the banks they are in, as the \
                Sound Editor's search does. The first search builds the index, which can take a \
                while.",
        )
        .input("text", Kind::Text, "Sound ID, event name or alias text.")
        .option("limit", Kind::Integer, 100, "At most this many. Default 100.")
        .runs(search_sounds),
        Tool::new(
            "export_sound",
            "Export a sound to a file",
            "Writes one sound of a bank to a file: wav (decoded with vgmstream, which ships \
                with Smithbox) or wem (the Wwise data as it is; Wwise banks only). Returns the file \
                written. Needs Allow file access.",
            Hints { idempotent: Some(true), ..Hints::ADDITIVE },
        )
        .input("bank", Kind::Text, "Bank name or path, as get_sound_bank takes.")
        .input("sound", Kind::Text, "The sound: its index, media ID or name from get_sound_bank.")
        .input("path", Kind::Text, "The folder to write to (the file is named after the sound), or a full file path.")
        .option("format", Kind::Text, "wav", "wav (default) or wem.")
        .runs(export_sound),
    ]
}
