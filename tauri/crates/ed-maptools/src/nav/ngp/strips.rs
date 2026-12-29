use super::{stale, targets::Ladder};
use sb_contract::{AppError, Result, TaskContext};
use sb_nav::Ngp;
use sb_navmesh::{
    nav_model::EditError,
    nav_ngp::strips::{self, DropParameters},
};
use sb_settings::Localization;

fn problem(loc: &Localization, target: &str, error: EditError) -> String {
    let key = match error {
        EditError::Refused(key) => key,
        EditError::Failed(e) => {
            tracing::warn!("{}: {e}", target);
            "Failed"
        }
    };
    loc.format(&format!("MAP_Navigation_Ngp_Strip_Problem_{key}"), &[&target])
}
fn done(loc: &Localization, before: &Ngp, after: &Ngp, message: &str) -> String {
    loc.format("MAP_Navigation_Ngp_Strip_Done", &[&message, &before.gates.len(), &after.gates.len()])
}

pub fn ladders(cx: &TaskContext, file: &Ngp, ladders: Vec<Ladder>, fallback: Option<usize>) -> Result<(Ngp, String)> {
    let loc = &cx.shared().get::<Localization>();
    if ladders.is_empty() {
        return Err(AppError::invalid(loc.get("MAP_Navigation_Ngp_Ladder_Select")));
    }
    let mut after = None;
    let mut lines = Vec::new();
    let joined = |connected: bool, mesh: Option<usize>| match mesh.filter(|_| connected) {
        Some(i) => loc.format("MAP_Navigation_Ngp_Ladder_Joined", &[&i]),
        None => loc.get("MAP_Navigation_Ngp_Ladder_Unjoined").to_owned(),
    };
    for source in ladders {
        cx.check()?;
        let name = source.info.name;
        match strips::with_ladder(after.as_ref().unwrap_or(file), source.foot, source.forward, source.top, fallback) {
            Ok((next, strip)) => {
                let height = format!("{:.2}", strip.top - strip.bottom);
                lines.push(loc.format(
                    "MAP_Navigation_Ngp_Ladder_Added",
                    &[
                        &name,
                        &strip.mesh,
                        &height,
                        &joined(strip.bottom_joined, strip.bottom_mesh),
                        &joined(strip.top_joined, strip.top_mesh),
                    ],
                ));
                if strip.min_slope < 80. {
                    lines.push(
                        loc.format("MAP_Navigation_Ngp_Ladder_Leans", &[&name, &format!("{:.0}", strip.min_slope)]),
                    );
                }
                for note in strip.notes {
                    tracing::info!("Ladder {name}: {note}");
                }
                after = Some(next);
            }
            Err(e) => lines.push(problem(loc, &name, e)),
        }
    }
    let text = lines.join("\n");
    let Some(after) = after else { return Err(AppError::invalid(text)) };
    let message = done(loc, file, &after, &text);
    Ok((after, message))
}

pub fn drop(
    loc: &Localization,
    file: &Ngp,
    mesh: usize,
    a: usize,
    b: usize,
    run: f32,
    highest: f32,
) -> Result<(Ngp, String)> {
    let params = DropParameters { run, max_drop: highest, ..Default::default() };
    let (after, strip) = strips::with_drop(file, mesh, a, b, params)
        .map_err(|e| AppError::invalid(problem(loc, &mesh.to_string(), e)))?;
    let bottom = strip.bottom_mesh.ok_or_else(stale)?;
    let height = format!("{:.2}", strip.top - strip.bottom);
    let mut text = loc.format("MAP_Navigation_Ngp_Drop_Added", &[&mesh, &height, &bottom, &strip.strip_faces]);
    if bottom != mesh {
        text.push(' ');
        text.push_str(&loc.format("MAP_Navigation_Ngp_Drop_Gate", &[&bottom]));
    }
    let message = done(loc, file, &after, &text);
    Ok((after, message))
}
