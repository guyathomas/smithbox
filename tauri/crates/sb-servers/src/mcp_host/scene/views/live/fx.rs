use super::*;
use ed_fx::{
    core::FxBank,
    ui_list::{self, FxViews},
    viewport,
};

pub(in super::super) fn render_fx(c: &ToolCall) -> ToolResult<Reply> {
    let capture = Capture::new(c)?;
    let second = number(c, "time")?;
    let id = c.given_integer("id");
    let indexed = capture.read(|p| {
        Ok(p.parts
            .get::<FxBank>()
            .map_err(|_| ToolError::new("The FX Editor has no effects for this project."))?
            .is_indexed())
    })?;
    if !indexed {
        c.progress("Indexing effects", None);
        ui_list::index(&capture.cx)?;
    }
    let (view, id) = c.navigate(|p| {
        current(p, capture.project)?;
        let view = p.parts.get::<FxViews>()?.active().map_err(refused)?;
        if let Some(wanted) = id {
            let bank = p.parts.get::<FxBank>()?;
            if bank.get(wanted).is_none() {
                let mut nearby = bank.all().map(|entry| entry.effect_id()).collect::<Vec<_>>();
                nearby.sort_unstable_by_key(|id| id.abs_diff(wanted));
                nearby.truncate(8);
                nearby.sort_unstable();
                let names = nearby.iter().map(i32::to_string).collect::<Vec<_>>().join(", ");
                let hint = if names.is_empty() { String::new() } else { format!(" Nearby IDs: {names}.") };
                return Err(ToolError::new(format!("No effect {wanted}.{hint}")));
            }
            if !FxViews::shown(p, view)?.is_some_and(|entry| entry.effect_id() == wanted) {
                FxViews::jump(p, view, wanted).map_err(refused)?;
            }
        }
        let shown =
            FxViews::shown(p, view)?.ok_or_else(|| ToolError::new("No effect is open in the FX Editor: give 'id'."))?;
        Ok((view, shown.effect_id()))
    })?;
    let lease = capture.lease("fx", view, viewport::open_capture)?;
    let still = viewport::capture::Still::prepare(&capture.cx, lease.id, id, second).map_err(refused)?;
    let still = Restore::new(&capture.cx, still, viewport::capture::Still::restore);
    let bounds = if capture.orbit.specified() { still.selection.unwrap_or(still.bounds) } else { still.bounds };
    capture.render(
        &lease,
        Some(bounds),
        |p| {
            let (particles, error) = still.report(p).map_err(refused)?;
            Ok(json!({"id":id,"time":still.time,"particles":particles,"previewError":error}))
        },
        |p| still.report(p).map(|_| ()).map_err(refused),
    )
}
