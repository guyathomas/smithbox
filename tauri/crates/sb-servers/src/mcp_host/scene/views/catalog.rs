//! Public tool descriptions, defaults and argument order match the C# MCP catalogue.
use super::*;
pub(super) fn tools() -> Vec<Tool> {
    vec![
        Tool::reads(
            "render_fx",
            "Render an effect",
            "Renders an effect (FXR) in the FX Editor's viewport, paused at a time, and returns \
                the image. Opens the effect in the FX Editor (as the user would) and brings the FX \
                Editor to the front for the capture; the editor that was in front is shown again \
                afterwards.",
        )
        .option("id", Kind::Integer, Value::Null, "Optional: the effect ID. Default: the effect open in the FX Editor.")
        .option(
            "time",
            Kind::Number,
            Value::Null,
            "The playback time in seconds (particles need time to appear). Default 1, or the \
                effect's length if shorter.",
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
        .runs(render_fx),
        Tool::reads(
            "render_cutscene",
            "Render a cutscene frame",
            "Renders a frame of a cutscene in the Cutscene Editor's viewport and returns the \
                image. Without a camera it shows the view through the cutscene's own camera. Opens \
                the cutscene and cut in the Cutscene Editor (as the user would) and brings it to \
                the front for the capture; the editor that was in front is shown again afterwards.",
        )
        .option(
            "file",
            Kind::Text,
            Value::Null,
            "Optional: the cutscene file name. Default: the one open in the Cutscene Editor.",
        )
        .option(
            "cut",
            Kind::Integer,
            Value::Null,
            "Optional: the cut index in the file. Default: the open cut, or 0 for another file.",
        )
        .option(
            "frame",
            Kind::Number,
            Value::Null,
            "Optional: the frame of the cut to show. Default: the current frame.",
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
        .option("height", Kind::Integer, 432, "Image height in pixels (64–2048). Default 512.")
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
        .runs(render_cutscene),
        Tool::reads(
            "render_animation",
            "Render an animation frame",
            "Renders a character in the Animation Editor's viewport, posed at a frame of an \
                animation, and returns the image. Opens the character and animation in the \
                Animation Editor (as the user would; refused while it has unsaved changes to \
                another character) and brings it to the front for the capture; the editor that was \
                in front is shown again afterwards.",
        )
        .option(
            "character",
            Kind::Text,
            Value::Null,
            "Optional: the character, e.g. c1000. Default: the one open in the Animation Editor.",
        )
        .option(
            "animation",
            Kind::Long,
            Value::Null,
            "Optional: the animation ID, e.g. 3000. Default: the open animation.",
        )
        .option(
            "frame",
            Kind::Integer,
            Value::Null,
            "Optional: the frame of the animation to show. Default: the current frame.",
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
        .runs(render_animation),
        Tool::reads(
            "render_facegen",
            "Render a FaceGen character",
            "Renders a face param row's character in the FaceGen Editor's viewport and returns \
                the image: the face or the whole body, from the front unless a camera is given. \
                Selects the row in the FaceGen Editor (as the user would) and brings it to the \
                front for the capture; the editor that was in front is shown again afterwards.",
        )
        .option(
            "param",
            Kind::Text,
            Value::Null,
            "Optional: the face param (e.g. CharaInitParam, FaceParam). Default: the one open.",
        )
        .option("id", Kind::Integer, Value::Null, "Optional: the row ID. Default: the row open in the FaceGen Editor.")
        .option("shot", Kind::Text, "face", "'face' or 'body'. Default 'face'.")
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
        .runs(render_facegen),
        Tool::reads(
            "render_projectile",
            "Render a projectile simulation",
            "Renders a bullet or spell row's simulation in the Projectile Editor's viewport, \
                paused at a time, and returns the image. Selects the row in the Projectile Editor \
                (as the user would) and brings it to the front for the capture; the editor that was \
                in front is shown again afterwards.",
        )
        .option("param", Kind::Text, Value::Null, "Optional: the param (e.g. Bullet). Default: the one open.")
        .option(
            "id",
            Kind::Integer,
            Value::Null,
            "Optional: the row ID. Default: the row open in the Projectile Editor.",
        )
        .option(
            "time",
            Kind::Number,
            Value::Null,
            "Optional: the simulation time in seconds. Default: the current time.",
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
        .runs(render_projectile),
    ]
}
