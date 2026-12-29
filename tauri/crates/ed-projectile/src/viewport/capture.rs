//! Settle the viewport on the current simulation, including effect
//! resources. The default camera fits the same sphere as the Frame tool.
use super::*;
use sb_viewport::{ViewportCamera, ViewportRect};

pub fn open_capture(cx: &TaskContext, _view: u32) -> Result<ViewportId> {
    open(cx.clone(), ())
}

pub fn camera(cx: &TaskContext, id: ViewportId, simulation: u32, size: [u32; 2]) -> Result<ViewportCamera> {
    let picture = sync(cx.clone(), SyncProjectiles { viewport: id, reload: false })?;
    if picture.simulation != simulation {
        return Err(AppError::conflict("The projectile changed while loading its effects."));
    }
    let (scene, result) = cx.read(|p| {
        let scene = editor::state::<Scene>(p, id)?;
        let shown = scene.simulator.shown(p)?;
        let result = shown
            .result
            .filter(|_| shown.simulation == simulation)
            .ok_or_else(|| AppError::conflict("The projectile changed while preparing its camera."))?;
        Ok((scene, result))
    })?;
    let mut camera = scene.stage.viewport.camera();
    camera.rect = ViewportRect::new(0, 0, size[0] as i32, size[1] as i32);
    let settings = cx.shared().get::<Settings>();
    let fov = camera.fov_override.unwrap_or(settings.viewport.Viewport_Camera_FOV);
    let center = (result.bounds_min + result.bounds_max) * 0.5;
    let radius = ((result.bounds_max - result.bounds_min).length() * 0.5).max(2.);
    let distance = fit_distance(radius, fov, camera.rect.width, camera.rect.height);
    camera.frame_position(center, distance, &settings.viewport);
    Ok(camera)
}
