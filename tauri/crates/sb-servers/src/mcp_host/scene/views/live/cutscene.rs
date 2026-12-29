use super::*;
use ed_cutscene::{
    core::bank::{self, CutsceneBank},
    ui::CutsceneViews,
    viewport,
};

fn selected(p: &Project) -> ToolResult<(u32, Option<DocId>)> {
    let views = p
        .parts
        .get::<CutsceneViews>()
        .map_err(|_| ToolError::new("The Cutscene Editor is not enabled for this project."))?;
    let view = views.active();
    let shown = views.get(view).map_err(|_| ToolError::new("The Cutscene Editor has no open view."))?;
    Ok((view, shown.cutscene(p.parts.get::<CutsceneBank>()?).map(|scene| scene.doc)))
}

pub(in super::super) fn render_cutscene(c: &ToolCall) -> ToolResult<Reply> {
    let mut capture = Capture::new(c)?;
    let frame = number(c, "frame")?.map(|f| f.max(0.));
    let cut = c
        .given_integer("cut")
        .map(usize::try_from)
        .transpose()
        .map_err(|_| ToolError::new("A cut index cannot be negative."))?;
    let (view, open) = capture.read(selected)?;
    let doc = capture.read(|p| {
        let bank = p.parts.get::<CutsceneBank>()?;
        match c.trimmed("file") {
            Some(file) => bank
                .find(file)
                .map(|scene| scene.doc)
                .ok_or_else(|| ToolError::new(format!("No cutscene '{file}'. Use list_cutscenes."))),
            None => open.ok_or_else(|| ToolError::new("No cutscene is open in the Cutscene Editor. Give 'file'.")),
        }
    })?;
    bank::open(&capture.cx, doc).map_err(refused)?;
    if Some(doc) != open || cut.is_some() {
        c.navigate(|p| {
            if p.id != capture.project || selected(p)? != (view, open) {
                return Err(ToolError::new("The Cutscene Editor changed while reading the file."));
            }
            CutsceneViews::show(p, view, doc, cut.unwrap_or_default(), None).map_err(refused)
        })?;
    }
    let lease = capture.lease("cutscene", view, viewport::open_capture)?;
    let through = !capture.orbit.specified();
    capture.owner_camera = through;
    if !through {
        let mut free = capture.cx.shared().get::<ViewportHandles>().get(lease.id).ok_or_else(closed)?.camera();
        free.fov_override = None;
        capture.preset = Some(free);
    }
    let previous = viewport::pause(&capture.cx, view, frame, through).map_err(refused)?;
    let previous = Restore::new(&capture.cx, previous, viewport::Previous::restore);
    let check = |p: &Project| {
        if !previous.current(p) || selected(p)? != (view, Some(doc)) || cut.is_some_and(|at| at != previous.cut) {
            return Err(ToolError::new("The cut changed during capture."));
        }
        Ok(())
    };
    capture.render(
        &lease,
        previous.bounds,
        |p| {
            check(p)?;
            Ok(json!({"file":previous.file,"cut":previous.cut,"frame":previous.frame,"throughCutsceneCamera":through}))
        },
        check,
    )
}
