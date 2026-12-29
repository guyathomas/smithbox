//! Public tool descriptions, defaults and argument order match the C# MCP catalogue.
use super::*;
pub(super) fn tools() -> Vec<Tool> {
    vec![
        Tool::reads(
            "get_face",
            "Read a face's uses and parts",
            "For a face (a FaceParam/FaceGenParam row): the character rows that wear it \
                (NpcParam, CharaInitParam… by npcPlayerFaceGenId) and the model each part field \
                (head, hair, beard, eyebrows…) picks, with whether it falls back to a default. Read \
                its slider values with get_row.",
        )
        .input("id", Kind::Integer, "Face row ID.")
        .option("param", Kind::Text, Value::Null, "Optional: the face param. Default the one characters point at.")
        .option(
            "body",
            Kind::Text,
            Value::Null,
            "Optional: 'female' or 'male' body for the parts. Default as the first character wearing it.",
        )
        .runs(get_face),
        Tool::reads(
            "check_faces",
            "Check the faces",
            "Runs the FaceGen Editor's check: character rows pointing at faces that don't \
                exist, part fields naming no model, and sliders set where the game hides them. Also \
                counts the faces no character wears.",
        )
        .option("limit", Kind::Integer, 200, "At most this many issues. Default 200.")
        .runs(check_faces),
    ]
}
