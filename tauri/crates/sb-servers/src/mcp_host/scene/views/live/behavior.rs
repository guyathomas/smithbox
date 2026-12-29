use super::*;
use ed_havok::{bank::BEHAVIOR, editor_ui::HavokViews, viewport};

pub(in super::super) fn render_behavior(c: &ToolCall) -> ToolResult<Reply> {
    let capture = Capture::new(c)?;
    let at = number(c, "time")?.map(|t| t.max(0.));
    capture.read(|p| {
        p.parts
            .get::<HavokViews>()
            .and_then(|views| views.active(BEHAVIOR))
            .map_err(|_| ToolError::new("The Behavior Editor is not enabled for this project."))?;
        Ok(())
    })?;
    // All graph views share a character viewer.
    let lease = capture.lease(BEHAVIOR, 0, viewport::open_capture)?;
    let character = c.trimmed("character").map(str::to_owned);
    let animation = c.trimmed("animation").map(str::to_owned);
    let previous = viewport::pause(&capture.cx, 0, character, animation, at).map_err(refused)?;
    let previous = Restore::new(&capture.cx, previous, viewport::Previous::restore);
    let check = |p: &Project| {
        if !previous.current(p) {
            return Err(ToolError::new("The behavior preview changed during capture."));
        }
        Ok(())
    };
    capture.render(
        &lease,
        previous.bounds,
        |p| {
            check(p)?;
            Ok(json!({"character":previous.character,"animation":previous.animation,"time":previous.time}))
        },
        check,
    )
}
