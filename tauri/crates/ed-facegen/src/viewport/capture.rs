//! Framing for a still is independent of the live turntable. The
//! viewport host renders a private copy of this camera.
use super::*;

pub fn open_capture(cx: &TaskContext, _view: u32) -> Result<ViewportId> {
    open(cx.clone(), ())
}

pub fn camera(cx: &TaskContext, id: ViewportId, row: u32, body: bool) -> Result<ViewportCamera> {
    let picture = sync(cx.clone(), SyncFace { viewport: id, reload: false })?;
    if picture.selected != Some(row) || picture.loaded == 0 {
        return Err(AppError::refused(
            "The face model could not be loaded. Check the selected row and character files.",
        ));
    }
    let scene = cx.read(|p| editor::state::<Scene>(p, id))?;
    let mut camera = scene.stage.viewport.camera();
    let settings = cx.shared().get::<sb_settings::Settings>();
    let mut framing = Framing::default();
    framing.control(if body { FaceCameraAction::FrameBody } else { FaceCameraAction::FrameFace })?;
    framing.advance(Instant::now(), &mut camera, &settings.viewport, scene.data.lock().bounds);
    Ok(camera)
}
