//! Editor-specific MCP providers for script, event, animation, cutscene and effect files.
mod animations;
mod behaviors;
mod bhv;
mod cutscenes;
mod emevd;
mod esd;
mod fx;
mod havok;
mod lua;
mod timeacts;
use sb_contract::Registry;

pub fn register(r: &mut Registry) {
    animations::register(r);
    behaviors::register(r);
    bhv::register(r);
    cutscenes::register(r);
    emevd::register(r);
    esd::register(r);
    fx::register(r);
    havok::register(r);
    lua::register(r);
    timeacts::register(r);
}

/// Prevent a small repeated match from expanding a script beyond the
/// message limit. A large original can still be shortened.
fn replace(body: &str, find: &str, replace: &str, count: usize) -> super::ToolResult<String> {
    let size = (body.len() - count * find.len()).saturating_add(count.saturating_mul(replace.len()));
    if size > super::http::MAX_REQUEST.max(body.len()) {
        return Err(super::ToolError::new("The replacement script would exceed the MCP request size limit."));
    }
    let mut text = String::new();
    text.try_reserve_exact(size).map_err(|_| super::ToolError::new("The replacement script is too large."))?;
    let mut rest = body;
    while let Some((before, after)) = rest.split_once(find) {
        text.push_str(before);
        text.push_str(replace);
        rest = after;
    }
    text.push_str(rest);

    Ok(text)
}
