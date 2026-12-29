//! Public tool descriptions, defaults and argument order match the C# MCP catalogue.
use super::*;
pub(super) fn tools() -> Vec<Tool> {
    vec![
        Tool::reads(
            "render_icon",
            "Show a row's icon",
            "Returns the icon a param row's icon field shows in the param editor (e.g. an \
                item's iconId), cut from its icon sheet, as an image. 'field' picks the field when \
                a row has several icon fields.",
        )
        .input("param", Kind::Text, "Param name.")
        .input("id", Kind::Integer, "Row ID.")
        .option(
            "field",
            Kind::Text,
            Value::Null,
            "Optional: the icon field (internal name). Default: the row's first icon field.",
        )
        .option(
            "maxSide",
            Kind::Integer,
            Value::Null,
            "Longest side of the returned image in pixels (64–1536). Default 768; never scaled up.",
        )
        .option(
            "saveTo",
            Kind::Text,
            Value::Null,
            "Optional: also write the full-size PNG to this absolute path (needs Allow File Access).",
        )
        .option(
            "name",
            Kind::Text,
            Value::Null,
            "Optional: keep the image under this name, for compare_captures (e.g. 'before').",
        )
        .runs(render_icon),
        Tool::reads(
            "render_texture",
            "Show a texture",
            "Returns a texture from one of the project's texture files (as the Texture Viewer \
                lists them) as an image, with unsaved Texture Viewer edits. Without 'texture', \
                lists the file's texture names instead.",
        )
        .input("file", Kind::Text, "Texture file: its name (e.g. c1000, 00_solo) or path.")
        .option("texture", Kind::Text, Value::Null, "Texture name in the file. Leave out to list them.")
        .option(
            "maxSide",
            Kind::Integer,
            Value::Null,
            "Longest side of the returned image in pixels (64–1536). Default 768; never scaled up.",
        )
        .option(
            "saveTo",
            Kind::Text,
            Value::Null,
            "Optional: also write the full-size PNG to this absolute path (needs Allow File Access).",
        )
        .option(
            "name",
            Kind::Text,
            Value::Null,
            "Optional: keep the image under this name, for compare_captures (e.g. 'before').",
        )
        .runs(render_texture),
        Tool::reads(
            "render_model_thumbnail",
            "Show a model thumbnail",
            "Renders a character, asset or map piece model offscreen (256x256, flat shading: it \
                shows the shape, not the materials or textures) and returns the image. Nothing is \
                opened in the editors. Uses the project's files as saved.",
        )
        .input(
            "model",
            Kind::Text,
            "Model name: a character (c1000), an asset (aeg099_001, o000100) or a map piece (m000100).",
        )
        .option("map", Kind::Text, Value::Null, "Map pieces only: the map ID (e.g. m10_00_00_00).")
        .option(
            "maxSide",
            Kind::Integer,
            Value::Null,
            "Longest side of the returned image in pixels (64–1536). Default 768; never scaled up.",
        )
        .option(
            "saveTo",
            Kind::Text,
            Value::Null,
            "Optional: also write the full-size PNG to this absolute path (needs Allow File Access).",
        )
        .option(
            "name",
            Kind::Text,
            Value::Null,
            "Optional: keep the image under this name, for compare_captures (e.g. 'before').",
        )
        .runs(render_model_thumbnail),
    ]
}
