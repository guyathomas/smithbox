//! Public tool descriptions, defaults and argument order match the C# MCP catalogue.
use super::*;
pub(in super::super) fn tools() -> Vec<Tool> {
    vec![
        Tool::reads(
            "list_captures",
            "List kept captures",
            "The images kept by name for compare_captures (the most recent 16).",
        )
        .runs(list_captures),
        Tool::reads(
            "compare_captures",
            "Compare two captures",
            "Compares two images kept with 'name' by an image tool (render_map, render_model, \
                render_texture, ...): returns them side by side over a difference image, with the \
                share of pixels that changed and where. Use it to check an edit changed what was \
                intended and nothing else: capture with the same camera and size before and after.",
        )
        .input("a", Kind::Text, "The first capture's name (e.g. 'before').")
        .input("b", Kind::Text, "The second capture's name (e.g. 'after').")
        .option(
            "threshold",
            Kind::Integer,
            8,
            "A pixel counts as changed when a channel differs by more than this (0–255). Default 8.",
        )
        .option(
            "maxSide",
            Kind::Integer,
            Value::Null,
            "Longest side of the returned image in pixels (64–1536). Default 768; never scaled up.",
        )
        .runs(compare_captures),
    ]
}
