use super::*;
use ed_facegen::facegen_core::{FaceParams, FaceView};
use ed_projectile::projectile_sim::{ProjectileParams, Simulator, Still};
use sb_edit::Edit;

pub(in super::super) fn render_facegen(c: &ToolCall) -> ToolResult<Reply> {
    let mut capture = Capture::new(c)?;
    let shot = c.trimmed("shot").unwrap_or("face").to_ascii_lowercase();
    let body = match shot.as_str() {
        "face" => false,
        "body" => true,
        _ => return Err(ToolError::new(format!("Unknown shot '{shot}': use 'face' or 'body'."))),
    };
    let (face, outfit, doc, version) = capture.read(|p| {
        let view = p
            .parts
            .get::<FaceView>()
            .map_err(|_| ToolError::new("The FaceGen Editor is not enabled for this project."))?;
        let params = FaceParams::of(p).map_err(refused)?;
        if let Some(id) = c.given_integer("id") {
            let doc = match c.trimmed("param") {
                Some(name) => params.named(name),
                None => view.param(&params),
            };
            let (doc, index) = doc.and_then(|d| Some((d, d.rows_with_id(id).next()?))).ok_or_else(|| {
                let names = params.docs().map(|d| d.name.as_str()).collect::<Vec<_>>().join(", ");
                ToolError::new(format!("No row {id} in the requested face param. Face params: {names}."))
            })?;
            if view.shown(&params).is_none_or(|old| old.row != doc.row_uid(index)) {
                view.show(p, Some(doc.row_uid(index))).map_err(refused)?;
            }
        }
        let face = view
            .shown(&params)
            .ok_or_else(|| ToolError::new("No row is open in the FaceGen Editor: give 'param' and 'id'."))?;
        let doc = params.find(face.row)?.0.id;
        Ok((face, view.outfit(), doc, p.documents().version(doc)))
    })?;
    let lease = capture.lease("facegen", 0, ed_facegen::viewport::capture::open_capture)?;
    let camera = ed_facegen::viewport::capture::camera(&capture.cx, lease.id, face.row, body).map_err(refused)?;
    if !capture.orbit.specified() {
        capture.preset = Some(camera)
    }
    let info = json!({"param":face.param,"id":face.id,"shot":shot});
    capture.render(
        &lease,
        None,
        |_| Ok(info),
        |p| {
            let view = p.parts.get::<FaceView>()?;
            if view.shown(&FaceParams::of(p)?).as_ref() != Some(&face)
                || view.outfit() != outfit
                || p.documents().version(doc) != version
            {
                return Err(ToolError::new("The face changed during capture."));
            }
            Ok(())
        },
    )
}

pub(in super::super) fn render_projectile(c: &ToolCall) -> ToolResult<Reply> {
    let mut capture = Capture::new(c)?;
    let seconds = number(c, "time")?;
    let selection = capture.read(|p| {
        let sim = p
            .parts
            .get::<Simulator>()
            .map_err(|_| ToolError::new("The Projectile Editor is not enabled for this project."))?;
        let params = ProjectileParams::of(p).map_err(refused)?;
        let shown = sim.shown(p)?;
        if let Some(id) = c.given_integer("id") {
            let param = c
                .trimmed("param")
                .or_else(|| shown.selected.as_ref().map(|r| r.param.as_str()))
                .ok_or_else(|| ToolError::new("Give 'param' with 'id'."))?;
            let row = params
                .shown()
                .into_iter()
                .find(|d| d.name.eq_ignore_ascii_case(param))
                .and_then(|doc| Some(doc.row_uid(doc.rows_with_id(id).next()?)));
            let row = row.ok_or_else(|| {
                ToolError::new(format!("No row {id} in '{param}' that the Projectile Editor can simulate."))
            })?;
            if shown.selected.is_none_or(|s| s.row != row) {
                sim.select(p, row).map_err(refused)?
            }
        }
        sim.shown(p)?
            .selected
            .ok_or_else(|| ToolError::new("No row is open in the Projectile Editor: give 'param' and 'id'."))
    })?;
    let lease = capture.lease("projectile", 0, ed_projectile::viewport::capture::open_capture)?;
    let still = capture.read(|p| Still::pause(p, selection.row, seconds).map_err(refused))?;
    let still = Restore::new(&capture.cx, still, Still::restore);
    let camera = ed_projectile::viewport::capture::camera(&capture.cx, lease.id, still.shown.simulation, capture.size)
        .map_err(refused)?;
    let result = still.shown.result.as_ref().ok_or_else(|| ToolError::new("The projectile has no trajectory."))?;
    let bounds = if capture.orbit.specified() {
        Some(BoundingBox { min: result.bounds_min, max: result.bounds_max })
    } else {
        capture.preset = Some(camera);
        None
    };
    let info = json!({"param":selection.param,"id":selection.id,"time":still.shown.time,"duration":result.duration});
    capture.render(&lease, bounds, |_| Ok(info), |p| still.check(p).map_err(refused))
}
