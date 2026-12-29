use super::*;
use ed_lua::{
    editor::{read_text, LuaBank, LuaView},
    viewport,
};

fn selected(p: &Project) -> ToolResult<(u32, u32)> {
    let view = p.parts.get::<LuaView>().map_err(|_| ToolError::new("This project has no Lua Editor."))?;
    let script = view
        .shown(p.parts.get::<LuaBank>()?)
        .ok_or_else(|| ToolError::new("No script is selected in the Lua Editor: use select_lua_script first."))?;
    Ok((script.id, script.revision))
}

pub(in super::super) fn render_lua(c: &ToolCall) -> ToolResult<Reply> {
    let capture = Capture::new(c)?;
    let target = capture.read(selected)?;
    let check = |p: &Project| {
        if selected(p)? != target {
            return Err(ToolError::new("The selected Lua script changed during capture."));
        }
        Ok(())
    };
    // Script selection only opens the binder. Without the editor page there
    // is no UI request for the text which the battle preview synchronizes.
    read_text(&capture.cx, target.0).map_err(refused)?;
    capture.read(check)?;
    let lease = capture.lease("lua", 0, viewport::open_capture)?;
    viewport::synchronize(&capture.cx, 0).map_err(refused)?;
    let previous = capture.read(|p| {
        lease.check(p)?;
        check(p)?;
        viewport::pause(p, 0).map_err(refused)
    })?;
    let previous = Restore::new(&capture.cx, previous, viewport::Previous::restore);
    if previous.actor.is_none() {
        return Err(ToolError::new(
            "The Lua Editor shows no character for this script (it names none the editor can find).",
        ));
    }
    capture.render(
        &lease,
        previous.bounds,
        |_| Ok(json!({"script":previous.script,"self":previous.actor,"target":previous.target})),
        |p| {
            check(p)?;
            if !previous.current(p) {
                return Err(ToolError::new("The Lua preview changed during capture."));
            }
            Ok(())
        },
    )
}
