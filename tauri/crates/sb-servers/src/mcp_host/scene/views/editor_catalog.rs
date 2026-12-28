//! Public tool descriptions, defaults and argument order match the C# MCP catalogue.
use super::*;
pub(super) fn tools() -> Vec<Tool> {
    vec![
        Tool::reads(
            "render_gparam",
            "Render a graphics param's lighting",
            "Renders the Graphics Param Editor's viewport (a map lit by the selected graphics \
                param, unsaved edits included) and returns the image. Loads the param's map there \
                when it isn't loaded, and frames the whole map unless a camera is given. Brings the \
                editor to the front for the capture; the editor that was in front is shown again \
                afterwards.",
        )
        .option(
            "file",
            Kind::Text,
            Value::Null,
            "Optional: the graphics param file (from list_gparams) to select first. Default: \
                the selected one.",
        )
        .option("map", Kind::Text, Value::Null, "Optional: the map to show it on. Default: the file's own map.")
        .option("hours", Kind::Number, Value::Null, "Optional: the time of day in hours (0–24) for the lighting.")
        .option(
            "mode",
            Kind::Text,
            "game",
            "'game' (the lighting, shadows and fog, as the graphics param sets them) or \
                'editor' (fullbright, as the viewport's Editor render mode). Default 'game'; the \
                user's setting is put back afterwards.",
        )
        .option(
            "yaw",
            Kind::Number,
            Value::Null,
            "Camera yaw in degrees (turns around the vertical axis). Default: 35 when framing \
                something; otherwise the current view's, turning around the point the view looks \
                at.",
        )
        .option(
            "pitch",
            Kind::Number,
            Value::Null,
            "Camera pitch in degrees, positive looks down. Default: 20 when framing something, \
                else the current view's.",
        )
        .option(
            "distance",
            Kind::Number,
            Value::Null,
            "Camera distance from what is framed. Default: fitted so it fills the view.",
        )
        .option(
            "position",
            Kind::Text,
            Value::Null,
            "Optional: camera position 'x, y, z'. With 'target', places the camera exactly \
                (yaw, pitch and distance are then ignored).",
        )
        .option("target", Kind::Text, Value::Null, "Optional: the point 'x, y, z' to look at.")
        .option("width", Kind::Integer, 768, "Image width in pixels (64–2048). Default 768.")
        .option("height", Kind::Integer, 512, "Image height in pixels (64–2048). Default 512.")
        .option(
            "hideHelpers",
            Kind::Flag,
            true,
            "Hide editor helpers (regions, collision, navmesh, lights, dummies, bones, grid). \
                Default true.",
        )
        .option(
            "name",
            Kind::Text,
            Value::Null,
            "Optional: keep the image under this name, for compare_captures (e.g. 'before').",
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
        .runs(render_gparam),
        Tool::reads(
            "render_behavior",
            "Render a behavior character",
            "Renders the Behavior Editor's viewport (a character, optionally playing an \
                animation paused at a time) and returns the image. Brings the editor to the front \
                for the capture; the editor that was in front is shown again afterwards.",
        )
        .option("character", Kind::Text, Value::Null, "Optional: the character, e.g. c1000. Default: the one shown.")
        .option("animation", Kind::Text, Value::Null, "Optional: the animation to play, e.g. a000_003000.")
        .option(
            "time",
            Kind::Number,
            Value::Null,
            "Optional: the playback time in seconds to show; playback is paused there for the \
                capture and resumed afterwards if it was playing.",
        )
        .option(
            "yaw",
            Kind::Number,
            Value::Null,
            "Camera yaw in degrees (turns around the vertical axis). Default: 35 when framing \
                something; otherwise the current view's, turning around the point the view looks \
                at.",
        )
        .option(
            "pitch",
            Kind::Number,
            Value::Null,
            "Camera pitch in degrees, positive looks down. Default: 20 when framing something, \
                else the current view's.",
        )
        .option(
            "distance",
            Kind::Number,
            Value::Null,
            "Camera distance from what is framed. Default: fitted so it fills the view.",
        )
        .option(
            "position",
            Kind::Text,
            Value::Null,
            "Optional: camera position 'x, y, z'. With 'target', places the camera exactly \
                (yaw, pitch and distance are then ignored).",
        )
        .option("target", Kind::Text, Value::Null, "Optional: the point 'x, y, z' to look at.")
        .option("width", Kind::Integer, 768, "Image width in pixels (64–2048). Default 768.")
        .option("height", Kind::Integer, 768, "Image height in pixels (64–2048). Default 512.")
        .option(
            "hideHelpers",
            Kind::Flag,
            true,
            "Hide editor helpers (regions, collision, navmesh, lights, dummies, bones, grid). \
                Default true.",
        )
        .option(
            "name",
            Kind::Text,
            Value::Null,
            "Optional: keep the image under this name, for compare_captures (e.g. 'before').",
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
        .runs(render_behavior),
        Tool::reads(
            "render_lua",
            "Render the Lua Editor's characters",
            "Renders the Lua Editor's viewport (the character of the selected AI script, and \
                its target; select a script with select_lua_script) with their animations paused, \
                and returns the image. Brings the editor to the front for the capture; the editor \
                that was in front is shown again afterwards.",
        )
        .option(
            "yaw",
            Kind::Number,
            Value::Null,
            "Camera yaw in degrees (turns around the vertical axis). Default: 35 when framing \
                something; otherwise the current view's, turning around the point the view looks \
                at.",
        )
        .option(
            "pitch",
            Kind::Number,
            Value::Null,
            "Camera pitch in degrees, positive looks down. Default: 20 when framing something, \
                else the current view's.",
        )
        .option(
            "distance",
            Kind::Number,
            Value::Null,
            "Camera distance from what is framed. Default: fitted so it fills the view.",
        )
        .option(
            "position",
            Kind::Text,
            Value::Null,
            "Optional: camera position 'x, y, z'. With 'target', places the camera exactly \
                (yaw, pitch and distance are then ignored).",
        )
        .option("target", Kind::Text, Value::Null, "Optional: the point 'x, y, z' to look at.")
        .option("width", Kind::Integer, 768, "Image width in pixels (64–2048). Default 768.")
        .option("height", Kind::Integer, 512, "Image height in pixels (64–2048). Default 512.")
        .option(
            "hideHelpers",
            Kind::Flag,
            true,
            "Hide editor helpers (regions, collision, navmesh, lights, dummies, bones, grid). \
                Default true.",
        )
        .option(
            "name",
            Kind::Text,
            Value::Null,
            "Optional: keep the image under this name, for compare_captures (e.g. 'before').",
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
        .runs(render_lua),
        Tool::reads(
            "render_time_act",
            "Render a time act frame",
            "Renders the Time Act Editor's viewport (the character playing the selected \
                animation; select it with select_time_act_animation) paused at a time, and returns \
                the image. Brings the editor to the front for the capture; the editor that was in \
                front is shown again afterwards.",
        )
        .option(
            "time",
            Kind::Number,
            Value::Null,
            "Optional: the playback time in seconds to show; playback is paused there for the \
                capture and resumed afterwards if it was playing.",
        )
        .option(
            "yaw",
            Kind::Number,
            Value::Null,
            "Camera yaw in degrees (turns around the vertical axis). Default: 35 when framing \
                something; otherwise the current view's, turning around the point the view looks \
                at.",
        )
        .option(
            "pitch",
            Kind::Number,
            Value::Null,
            "Camera pitch in degrees, positive looks down. Default: 20 when framing something, \
                else the current view's.",
        )
        .option(
            "distance",
            Kind::Number,
            Value::Null,
            "Camera distance from what is framed. Default: fitted so it fills the view.",
        )
        .option(
            "position",
            Kind::Text,
            Value::Null,
            "Optional: camera position 'x, y, z'. With 'target', places the camera exactly \
                (yaw, pitch and distance are then ignored).",
        )
        .option("target", Kind::Text, Value::Null, "Optional: the point 'x, y, z' to look at.")
        .option("width", Kind::Integer, 768, "Image width in pixels (64–2048). Default 768.")
        .option("height", Kind::Integer, 768, "Image height in pixels (64–2048). Default 512.")
        .option(
            "hideHelpers",
            Kind::Flag,
            true,
            "Hide editor helpers (regions, collision, navmesh, lights, dummies, bones, grid). \
                Default true.",
        )
        .option(
            "name",
            Kind::Text,
            Value::Null,
            "Optional: keep the image under this name, for compare_captures (e.g. 'before').",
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
        .runs(render_time_act),
        Tool::reads(
            "render_map",
            "Render a map view",
            "Renders the Map Editor's scene (every loaded map, unsaved edits included) from a \
                capture camera and returns the image. Frames an object when 'entity' is given; \
                otherwise looks at 'target', or uses the current view. The user's camera is not \
                moved (the viewport shows the capture for a moment). Waits for loading to finish \
                and exposure to settle. Load the map first (load_map).",
        )
        .input("map", Kind::Text, "Map ID of a loaded map.")
        .option("entity", Kind::Text, Value::Null, "Optional: an object's name to frame.")
        .option(
            "yaw",
            Kind::Number,
            Value::Null,
            "Camera yaw in degrees (turns around the vertical axis). Default: 35 when framing \
                something; otherwise the current view's, turning around the point the view looks \
                at.",
        )
        .option(
            "pitch",
            Kind::Number,
            Value::Null,
            "Camera pitch in degrees, positive looks down. Default: 20 when framing something, \
                else the current view's.",
        )
        .option(
            "distance",
            Kind::Number,
            Value::Null,
            "Camera distance from what is framed. Default: fitted so it fills the view.",
        )
        .option(
            "position",
            Kind::Text,
            Value::Null,
            "Optional: camera position 'x, y, z'. With 'target', places the camera exactly \
                (yaw, pitch and distance are then ignored).",
        )
        .option("target", Kind::Text, Value::Null, "Optional: the point 'x, y, z' to look at.")
        .option("width", Kind::Integer, 768, "Image width in pixels (64–2048). Default 768.")
        .option("height", Kind::Integer, 512, "Image height in pixels (64–2048). Default 512.")
        .option(
            "hideHelpers",
            Kind::Flag,
            true,
            "Hide editor helpers (regions, collision, navmesh, lights, dummies, bones, grid). \
                Default true.",
        )
        .option(
            "name",
            Kind::Text,
            Value::Null,
            "Optional: keep the image under this name, for compare_captures (e.g. 'before').",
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
        .runs(render_map),
        Tool::reads(
            "render_model",
            "Render a model",
            "Renders a model in the Model Editor's viewport (full materials and lighting, \
                unsaved edits included) from a capture camera and returns the image. The model is \
                opened in the Model Editor's view when it isn't the one open there, as if the user \
                had opened it. The user's camera is put back afterwards.",
        )
        .input("file", Kind::Text, "Model file (container) name, e.g. c1000 or aeg099_001.")
        .option("model", Kind::Text, Value::Null, "Optional: the model inside the file. Default: its first model.")
        .option(
            "yaw",
            Kind::Number,
            Value::Null,
            "Camera yaw in degrees (turns around the vertical axis). Default: 35 when framing \
                something; otherwise the current view's, turning around the point the view looks \
                at.",
        )
        .option(
            "pitch",
            Kind::Number,
            Value::Null,
            "Camera pitch in degrees, positive looks down. Default: 20 when framing something, \
                else the current view's.",
        )
        .option(
            "distance",
            Kind::Number,
            Value::Null,
            "Camera distance from what is framed. Default: fitted so it fills the view.",
        )
        .option(
            "position",
            Kind::Text,
            Value::Null,
            "Optional: camera position 'x, y, z'. With 'target', places the camera exactly \
                (yaw, pitch and distance are then ignored).",
        )
        .option("target", Kind::Text, Value::Null, "Optional: the point 'x, y, z' to look at.")
        .option("width", Kind::Integer, 768, "Image width in pixels (64–2048). Default 768.")
        .option("height", Kind::Integer, 768, "Image height in pixels (64–2048). Default 512.")
        .option(
            "hideHelpers",
            Kind::Flag,
            true,
            "Hide editor helpers (regions, collision, navmesh, lights, dummies, bones, grid). \
                Default true.",
        )
        .option(
            "name",
            Kind::Text,
            Value::Null,
            "Optional: keep the image under this name, for compare_captures (e.g. 'before').",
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
        .runs(render_model),
    ]
}
