use super::*;
use sb_edit::Edit;

pub(super) fn render_map(c: &ToolCall) -> ToolResult<Reply> {
    let capture = Capture::new(c)?;
    let (view, doc, changes, map, entity) = capture.read(|p| {
        let map = maps::loaded(p, c.text("map"))?;
        let entity = c.trimmed("entity").map(|name| maps::frame_entity(map, name)).transpose()?;
        Ok((map.view(), map.id(), map.changes(), map.name().to_owned(), entity))
    })?;
    let check = |p: &Project| {
        let now = maps::loaded(p, &map)?;
        if now.id() != doc || now.changes() != changes || now.view() != view {
            return Err(ToolError::new("The map changed during capture."));
        }
        Ok(())
    };
    let lease = capture.lease("map", view, ed_map::scene::open_capture)?;
    c.progress("Loading map geometry", None);
    let world = ed_map::scene::synchronize(&capture.cx, view)?;
    let bounds = if let Some((id, _)) = &entity {
        let start = Instant::now();
        loop {
            let object = capture.read(|p| {
                lease.check(p)?;
                check(p)?;
                Ok(ed_map::scene::object_models(p, view, &[*id])?.into_iter().next())
            })?;
            let Some(object) = object else { break None };
            if object.bounds.is_some_and(|b| b.min.distance(b.max) > 0.001)
                || !object.model_requested
                || start.elapsed() >= Duration::from_secs(20)
            {
                break object.bounds;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    } else {
        // A disconnected viewport has no user camera to preserve.
        lease.owned.then_some(world).flatten()
    };
    let info = json!({"map":map,"entity":entity.as_ref().map(|(_,name)|name)});
    capture.render(&lease, bounds, |_| Ok(info), check)
}

pub(super) fn render_model(c: &ToolCall) -> ToolResult<Reply> {
    let capture = Capture::new(c)?;
    let model = models::Target::read(c)?;
    let view = model.at(capture.project)?;
    let lease = capture.lease("model", view, ed_model::scene::open_capture)?;
    let doc = model.show(c)?;
    let version = capture.read(|p| Ok(p.documents().version(doc)))?;
    let bounds = ed_model::scene::synchronize(&capture.cx, view)?
        .ok_or_else(|| ToolError::new("The model has no mesh to frame."))?;
    let info = json!({"file":model.file_name,"model":model.name});
    capture.render(
        &lease,
        Some(bounds),
        |_| Ok(info),
        |p| {
            model.check(p, doc)?;
            if p.documents().version(doc) != version {
                return Err(ToolError::new("The model changed during capture."));
            }
            Ok(())
        },
    )
}
