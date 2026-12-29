//! Public tool descriptions, defaults and argument order match the C# MCP catalogue.
use super::*;
pub(super) fn tools() -> Vec<Tool> {
    vec![
        Tool::reads(
            "list_models",
            "List models",
            "Lists the project's model files of a kind ('character', 'asset', 'part', \
                'mappiece' or 'collision'; default all), and whether each has unsaved changes. Pass \
                file to list the FLVER models inside one file.",
        )
        .option("kind", Kind::Text, Value::Null, "Optional: the kind of model file.")
        .option("file", Kind::Text, Value::Null, "Optional: a model file, to list its models.")
        .option("filter", Kind::Text, Value::Null, "Optional: only names containing this text.")
        .option("offset", Kind::Integer, 0, "Skip this many. Default 0.")
        .option("limit", Kind::Integer, 300, "At most this many. Default 300.")
        .runs(list_models),
        Tool::reads(
            "get_model",
            "Read a model",
            "Reads a FLVER model, with unsaved edits: counts, and its dummies, nodes (bones), \
                materials (with textures) and meshes by index. Pass part to list one kind in full, \
                and index for one object's properties (the names set_model_properties takes).",
        )
        .input("file", Kind::Text, "Model file from list_models, e.g. c1000.")
        .option("model", Kind::Text, Value::Null, "Optional: the model in the file. Default the first.")
        .option("part", Kind::Text, Value::Null, "Optional: 'dummies', 'nodes', 'materials' or 'meshes'.")
        .option(
            "index",
            Kind::Integer,
            Value::Null,
            "Optional, with part: one object's index, to read all its properties.",
        )
        .runs(get_model),
        Tool::reads(
            "check_model",
            "Check a model",
            "Runs the Model Editor's check on a model, with unsaved edits: out-of-range \
                material, node and layout indices, broken parent chains, duplicate dummy IDs… The \
                check's errors (or warnings, as set) stop a save.",
        )
        .input("file", Kind::Text, "Model file from list_models.")
        .option("model", Kind::Text, Value::Null, "Optional: the model in the file. Default the first.")
        .runs(check_model),
        Tool::new(
            "set_model_properties",
            "Edit a model object",
            "Sets properties of one dummy, node, material or mesh (names from get_model with \
                part and index), as one undoable edit, as the Model Editor's properties panel does. \
                Loads the model into the editor first (the model it had open keeps its history). \
                Paths: 'Name', 'Position', 'Textures[0].Path'. Values: numbers, true/false, enums \
                by name or number, text, 'x, y, z' vectors, 'r, g, b, a' colours. Changing a parent \
                index moves the object in the hierarchy.",
            Hints { idempotent: Some(true), ..Hints::DESTRUCTIVE },
        )
        .input("file", Kind::Text, "Model file from list_models.")
        .input("model", Kind::Text, "The model in the file, or empty for the first.")
        .input("part", Kind::Text, "'dummies', 'nodes', 'materials' or 'meshes'.")
        .input("index", Kind::Integer, "The object's index.")
        .input("values", Kind::TextMap, "Property path to new value.")
        .runs(set_model_properties),
        Tool::reads(
            "select_model",
            "Show a model",
            "Opens a model in the Model Editor, to show it to the user. The model it had open \
                keeps its unsaved changes and history. Changes no data.",
        )
        .input("file", Kind::Text, "Model file from list_models.")
        .option("model", Kind::Text, Value::Null, "Optional: the model in the file. Default the first.")
        .runs(select_model),
    ]
}
