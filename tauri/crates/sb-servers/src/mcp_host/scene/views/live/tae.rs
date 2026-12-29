use super::*;
use ed_tae::{tae_data::TimeActBanks, tae_edit::TimeActViews, viewport};

#[derive(PartialEq)]
struct Selected {
    view: u32,
    source: String,
    animation: String,
    id: u32,
    events: Vec<u32>,
}
fn selected(p: &Project) -> ToolResult<Selected> {
    let views = p
        .parts
        .get::<TimeActViews>()
        .map_err(|_| ToolError::new("The Time Act Editor is not enabled for this project."))?;
    let view = views.active();
    let current = views.get(view).map_err(refused)?;
    let missing =
        || ToolError::new("No animation is selected in the Time Act Editor: use select_time_act_animation first.");
    let id = current.animation().ok_or_else(missing)?;
    let source = p.parts.get::<TimeActBanks>()?.source(current.source().ok_or_else(missing)?)?;
    let entry = source.entry(current.entry().ok_or_else(missing)?).ok_or_else(missing)?;
    let animation = entry.time_act.as_ref().and_then(|tae| tae.animation(id)).ok_or_else(missing)?;
    Ok(Selected {
        view,
        source: source.name.clone(),
        animation: source.animation_name(entry, animation),
        id,
        events: current.events().to_vec(),
    })
}
pub(in super::super) fn render_time_act(c: &ToolCall) -> ToolResult<Reply> {
    let capture = Capture::new(c)?;
    let seconds = number(c, "time")?.map(|time| time.max(0.));
    let target = capture.read(selected)?;
    let check = |p: &Project| {
        if selected(p)? != target {
            return Err(ToolError::new("The selected animation changed during capture."));
        }
        Ok(())
    };
    let lease = capture.lease("tae", target.view, viewport::open_capture)?;
    let bounds = viewport::synchronize(&capture.cx, target.view).map_err(refused)?;
    let previous = capture.read(|p| {
        lease.check(p)?;
        check(p)?;
        viewport::pause(p, target.view, seconds).map_err(refused)
    })?;
    let previous = Restore::new(&capture.cx, previous, viewport::Previous::restore);
    capture.render(
        &lease,
        bounds,
        |_| Ok(json!({"source":target.source,"animation":target.animation,"time":previous.time})),
        |p| {
            check(p)?;
            if !previous.current(p) {
                return Err(ToolError::new("Time Act playback changed during capture."));
            }
            Ok(())
        },
    )
}
