use super::*;
use ed_animation::{
    bank::{self, AnimationBank, Open},
    viewport,
};
use sb_edit::Edit;
use sb_project::project_model::ProjectModel;

#[derive(PartialEq)]
struct Selected {
    doc: DocId,
    version: Option<u32>,
    clip: Option<u32>,
}
fn selected(p: &Project) -> sb_contract::Result<Option<Selected>> {
    let bank = p.parts.get::<AnimationBank>()?;
    Ok(bank.open().ok().map(|open| Selected {
        doc: open.doc,
        version: p.documents().version(open.doc),
        clip: open.selected().map(|s| s.id),
    }))
}

fn show(capture: &Capture<'_>) -> ToolResult<Option<Selected>> {
    let c = capture.c;
    let (before, name) = capture.read(|p| {
        let bank =
            p.parts.get::<AnimationBank>().map_err(|_| ToolError::new("This project has no Animation Editor."))?;
        let open = bank.open().ok();
        let name = c
            .trimmed("character")
            .or_else(|| open.map(|o| o.character.name.as_str()))
            .ok_or_else(|| ToolError::new("No character is open in the Animation Editor. Give 'character'."))?;
        let other = open.is_none_or(|o| !o.character.name.eq_ignore_ascii_case(name));
        let load = if other {
            if let Some(current) = open.filter(|o| p.documents().is_unsaved(o.doc)) {
                return Err(ToolError::new(format!(
                    "The Animation Editor has unsaved changes to {}. Save or discard them first.",
                    current.character.name
                )));
            }
            Some(
                bank::characters(&p.parts.get::<ProjectModel>()?.locator)
                    .into_iter()
                    .find(|n| n.eq_ignore_ascii_case(name))
                    .ok_or_else(|| {
                        ToolError::new(format!("No animated character '{name}'. Use list_animation_characters."))
                    })?,
            )
        } else {
            None
        };
        Ok((selected(p)?, load))
    })?;
    let expected = match name {
        Some(name) => {
            c.progress(&format!("Loading {name}"), None);
            let request = Open { name, kind: None, discard: false, clip: None };
            bank::open_while(&capture.cx, &request, |p| {
                if c.is_cancelled() || c.project().ok() != Some(p.id) || capture.start.elapsed() >= TIMEOUT {
                    return Err(AppError::cancelled());
                }
                if selected(p)? != before {
                    return Err(AppError::conflict("The open character or animation changed."));
                }
                Ok(())
            })
            .map_err(|_| {
                ToolError::new(format!(
                    "Couldn't open {} in the Animation Editor. Check the current selection and log.",
                    request.name
                ))
            })?;
            capture.read(|p| {
                if bank::opened(p)?.character.name != request.name {
                    return Err(changed());
                }
                Ok(selected(p)?)
            })?
        }
        None => before,
    };
    c.navigate(|p| {
        current(p, capture.project)?;
        if selected(p)? != expected {
            return Err(changed());
        }
        let open = bank::opened(p)?;
        let clip = match c.value("animation").as_i64() {
            Some(id) => Some(
                open.clips()
                    .iter()
                    .find(|s| s.animation_id == id)
                    .ok_or_else(|| ToolError::new(format!("{} has no animation {id}.", open.character.name)))?,
            ),
            None => open.selected().or_else(|| open.clips().first()),
        };
        let clip = clip.map(|s| s.id);
        bank::select_clip(p, clip)?;
        Ok(selected(p)?)
    })
}
fn changed() -> ToolError {
    ToolError::new("The selected character or animation changed during capture.")
}

pub(in super::super) fn render_animation(c: &ToolCall) -> ToolResult<Reply> {
    let capture = Capture::new(c)?;
    let target = show(&capture)?;
    let check = |p: &Project| {
        if selected(p)? != target {
            return Err(changed());
        }
        Ok(())
    };
    let lease = capture.lease("animation", 0, |cx, _| viewport::open_capture(cx))?;
    let bounds = viewport::synchronize(&capture.cx).map_err(refused)?;
    if bounds.is_none() {
        return Err(ToolError::new("The character model could not be loaded in the Animation Editor."));
    }
    let previous = capture.read(|p| {
        lease.check(p)?;
        check(p)?;
        viewport::pause(p, c.given_integer("frame")).map_err(refused)
    })?;
    let previous = Restore::new(&capture.cx, previous, viewport::Previous::restore);
    capture.render(
        &lease,
        bounds,
        |p| {
            check(p)?;
            let open = bank::opened(p)?;
            Ok(json!({
                "character":open.character.name, "animation":open.selected().map(|s|&s.name),
                "animationId":open.selected().map(|s|s.animation_id),"frame":previous.frame,
                "frames":previous.frames
            }))
        },
        |p| {
            check(p)?;
            if !previous.current(p) {
                return Err(changed());
            }
            Ok(())
        },
    )
}
