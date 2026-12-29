use super::*;
use crate::mcp_host::data::gparams;
use ed_gparam::{gparam_core, ui::GparamViews, viewport};
use sb_project::vfs::VfsPath;

fn selected(p: &Project) -> ToolResult<(u32, Option<VfsPath>)> {
    let views = p
        .parts
        .get::<GparamViews>()
        .map_err(|_| ToolError::new("The Graphics Param Editor is not enabled for this project."))?;
    let view = views.active();
    let shown = views.get(view).map_err(|_| ToolError::new("The Graphics Param Editor has no open view."))?;
    Ok((view, shown.file().cloned()))
}

pub(in super::super) fn render_gparam(c: &ToolCall) -> ToolResult<Reply> {
    let mode = c.trimmed("mode").unwrap_or("game").to_lowercase();
    let game = match mode.as_str() {
        "game" => true,
        "editor" => false,
        _ => return Err(ToolError::new(format!("Unknown mode '{mode}': use 'game' or 'editor'."))),
    };
    let capture = Capture::new(c)?;
    let hours = number(c, "hours")?;
    let map = c.trimmed("map").map(str::to_owned);
    let (view, open) = capture.read(selected)?;
    let file = match c.trimmed("file") {
        Some(name) => capture.read(|p| Ok(gparams::resolve(p, name)?.path.clone()))?,
        None => open.clone().ok_or_else(|| ToolError::new("No graphics param is selected: give 'file'."))?,
    };
    let doc = gparam_core::open(&capture.cx, &file).map_err(refused)?;
    c.navigate(|p| {
        if p.id != capture.project
            || selected(p)? != (view, open)
            || p.parts.get::<gparam_core::GparamFiles>()?.doc(doc).is_none()
        {
            return Err(ToolError::new("The Graphics Param Editor changed while reading the file."));
        }
        GparamViews::select_file(p, view, file.clone()).map_err(refused)
    })?;
    let lease = capture.lease("gparam", view, viewport::open_capture)?;
    let previous = viewport::pause(&capture.cx, view, map, hours, game).map_err(refused)?;
    let previous = Restore::new(&capture.cx, previous, viewport::Previous::restore);
    let check = |p: &Project| {
        if !previous.current(p) || selected(p)? != (view, Some(file.clone())) {
            return Err(ToolError::new("The graphics param changed during capture."));
        }
        Ok(())
    };
    capture.render(
        &lease,
        previous.bounds,
        |p| {
            check(p)?;
            let note = (!previous.lit).then_some("The graphics param lighting isn't supported for this game: the map is shown with the default lighting.");
            Ok(json!({"file":previous.file, "map":previous.map, "hours":previous.hours, "mode":mode, "lit":previous.lit, "note":note}))
        },
        check,
    )
}
