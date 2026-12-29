//! Public tool descriptions, defaults and argument order match the C# MCP catalogue.
use super::*;
pub(super) fn tools() -> Vec<Tool> {
    vec![
        Tool::reads(
            "get_texture_info",
            "List a texture file's textures",
            "Lists the textures in a texture file (a .tpf, a binder holding TPFs such as a \
                chrbnd/texbnd, or a packed .tpfbhd): each texture's TPF, size, mip levels, DXGI \
                format, type (texture, cubemap, volume) and whether it can be edited (PC TPFs \
                only). Use render_texture to see one.",
        )
        .input("file", Kind::Text, "Texture file name or path, e.g. c1000 or /chr/c1000.texbnd.dcx.")
        .option("filter", Kind::Text, Value::Null, "Optional: only textures whose name contains this text.")
        .runs(get_texture_info),
        Tool::new(
            "export_texture",
            "Export a texture to a file",
            "Writes a texture to an image file (png, dds, tga, tiff, bmp, jpeg or webp), as the \
                Texture Viewer's export does. Returns the file written. Needs Allow file access.",
            Hints { idempotent: Some(true), ..Hints::ADDITIVE },
        )
        .input("file", Kind::Text, "Texture file name or path, as get_texture_info takes.")
        .input("texture", Kind::Text, "Texture name.")
        .input(
            "path",
            Kind::Text,
            "The folder to write to (the file is named after the texture), or a full file path \
                without extension.",
        )
        .option("format", Kind::Text, "png", "png (default), dds, tga, tiff, bmp, jpeg or webp.")
        .option("tpf", Kind::Text, Value::Null, "Optional: the TPF (binder file) when the name is in several.")
        .runs(export_texture),
        Tool::new(
            "replace_texture",
            "Replace a texture from an image file",
            "Replaces a texture with an image file (dds, png, tga, tif, bmp, jpg or webp), as \
                the Texture Viewer's Replace does: converted to the texture's format (or the one \
                given), keeping its header style and mip chain, at the image's size. One undoable \
                edit; save with save('textures'). Needs Allow file access. PC texture files only.",
            Hints { idempotent: Some(false), ..Hints::DESTRUCTIVE },
        )
        .input("file", Kind::Text, "Texture file name or path, as get_texture_info takes.")
        .input("texture", Kind::Text, "Texture name.")
        .input("path", Kind::Text, "The image file to read.")
        .option(
            "format",
            Kind::Text,
            Value::Null,
            "Optional: a DXGI format to convert to instead (e.g. BC7_UNORM_SRGB, BC1_UNORM).",
        )
        .option(
            "mips",
            Kind::Text,
            Value::Null,
            "Optional: 'keep' (default: as the texture has), 'full' (a full mip chain) or \
                'none' (top level only).",
        )
        .option(
            "matchSize",
            Kind::Flag,
            false,
            "Optional: resize the image to the texture's current size. Default false.",
        )
        .option("tpf", Kind::Text, Value::Null, "Optional: the TPF (binder file) when the name is in several.")
        .runs(replace_texture),
    ]
}
