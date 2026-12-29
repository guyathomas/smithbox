//! Public tool descriptions, defaults and argument order match the C# MCP catalogue.
use super::*;
pub(super) fn tools() -> Vec<Tool> {
    vec![
        Tool::reads(
            "list_materials",
            "List materials",
            "Lists the project's materials (MTD and MATBIN files): short name (used by the \
                other material tools), type, the binder holding it, and unsaved changes. Models \
                refer to materials by short name.",
        )
        .option("type", Kind::Text, "all", "'mtd', 'matbin' or 'all'. Default 'all'.")
        .option("filter", Kind::Text, Value::Null, "Optional: only materials whose name contains this text.")
        .option(
            "shader",
            Kind::Text,
            Value::Null,
            "Optional: only materials using a shader whose path contains this text.",
        )
        .option("offset", Kind::Integer, 0, "Materials to skip (for paging). Default 0.")
        .option("limit", Kind::Integer, 300, "Materials to return, at most 1000. Default 300.")
        .runs(list_materials),
        Tool::reads(
            "get_material",
            "Get a material",
            "A material's shader, params (name, type, value; vectors as comma-separated \
                numbers) and samplers or textures (type and texture path), plus Smithbox's checks \
                of it (errors block saving).",
        )
        .input("name", Kind::Text, "Material short name from list_materials, e.g. c2010_body.")
        .option(
            "type",
            Kind::Text,
            Value::Null,
            "Optional: 'mtd' or 'matbin', when both exist (MATBIN is used otherwise, as the game does).",
        )
        .runs(get_material),
        Tool::new(
            "set_material_values",
            "Set material values",
            "Sets param values and/or texture paths of a material, as one undoable edit. A \
                param value keeps its type and length: give one number per component ('1, 0.5, 0.5, \
                1'), one number for all components, or true/false for a bool. Textures are set by \
                sampler or texture type (e.g. g_DiffuseTexture). Params and textures can't be added \
                or removed here.",
            Hints { idempotent: Some(true), ..Hints::DESTRUCTIVE },
        )
        .input("name", Kind::Text, "Material short name from list_materials.")
        .option(
            "params",
            Kind::TextMap,
            Value::Null,
            "Optional: param name to new value, e.g. {\"g_DiffuseColor\": \"1, 0, 0, 1\"}.",
        )
        .option(
            "textures",
            Kind::TextMap,
            Value::Null,
            "Optional: sampler/texture type to new texture path, e.g. {\"g_DiffuseTexture\": \
                \"N:\\\\...\\\\c2010_a.tif\"}.",
        )
        .option("type", Kind::Text, Value::Null, "Optional: 'mtd' or 'matbin', when both exist.")
        .runs(set_material_values),
        Tool::reads(
            "select_material",
            "Show a material",
            "Selects a material in the Material Editor, to show it to the user. Changes no data.",
        )
        .input("name", Kind::Text, "Material short name from list_materials.")
        .option("type", Kind::Text, Value::Null, "Optional: 'mtd' or 'matbin', when both exist.")
        .runs(select_material),
        Tool::new(
            "add_material_entries",
            "Add material params or textures",
            "Adds params and/or samplers (textures, in MTD) to a material, as one undoable \
                edit, as the Material Editor's Add Missing does: each must be one that other \
                materials of its shader have, and it gets the type and value most of them use. \
                Without entries, adds every entry all the shader's other materials have. Change the \
                values afterwards with set_material_values.",
            Hints::ADDITIVE,
        )
        .input("name", Kind::Text, "Material short name from list_materials.")
        .option(
            "entries",
            Kind::Texts,
            Value::Null,
            "Optional: param names and sampler/texture types, e.g. [\"g_DiffuseColor\", \
                \"g_NormalTexture\"].",
        )
        .option("type", Kind::Text, Value::Null, "Optional: 'mtd' or 'matbin', when both exist.")
        .runs(add_material_entries),
        Tool::new(
            "remove_material_entries",
            "Remove material params or textures",
            "Removes params and/or samplers (textures, in MTD) from a material by name or type, \
                as one undoable edit.",
            Hints { idempotent: Some(true), ..Hints::DESTRUCTIVE },
        )
        .input("name", Kind::Text, "Material short name from list_materials.")
        .input("entries", Kind::Texts, "Param names and sampler/texture types to remove.")
        .option("type", Kind::Text, Value::Null, "Optional: 'mtd' or 'matbin', when both exist.")
        .runs(remove_material_entries),
    ]
}
