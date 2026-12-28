//! Like render_gparam, keep the selected file and loaded map. Only the
//! capture's temporary mode and hour disappear when it is released.
use super::*;
use sb_viewport::BoundingBox;

pub struct Previous {
    pub file: String,
    pub map: String,
    pub hours: f32,
    pub bounds: Option<BoundingBox>,
    pub lit: bool,
    viewport: ViewportId,
    serial: u64,
    normal: Arc<Frame>,
    selection: Selection,
    params: Arc<ed_map::scene::lighting::Parameters>,
}

impl Previous {
    pub fn current(&self, p: &Project) -> bool {
        let Ok(scene) = editor::state::<Scene>(p, self.viewport) else { return false };
        if scene.verify(p, self.viewport).is_err() {
            return false;
        }
        let state = scene.state.lock();
        state.capture == Some(self.serial)
            && state.serial == self.serial
            && Selection::of(p, scene.view, &p.shared.get::<Settings>()).is_ok_and(|s| s == self.selection)
            && gparam::params_current(&self.params, p)
    }
    pub fn restore(self, p: &Project) -> Result<()> {
        let scene = editor::state::<Scene>(p, self.viewport)?;
        let mut state = scene.state.lock();
        if state.capture == Some(self.serial) {
            state.capture = None;
            scene.renderer.install(self.normal, false);
            drop(state);
            scene.notify(p);
        }
        Ok(())
    }
}

pub fn pause(
    cx: &TaskContext,
    view: u32,
    map: Option<String>,
    hours: Option<f32>,
    game_mode: bool,
) -> Result<Previous> {
    let (viewport, scene) = cx.read(|p| {
        let id = editor::lookup(p, EDITOR, view)?;
        Ok((id, editor::state::<Scene>(p, id)?))
    })?;
    let mut cache = scene.cache.lock();
    cx.check()?;
    let input = cx.read(|p| {
        scene.verify(p, viewport)?;
        Input::of(p, view, &mut cache)
    })?;
    let serial = {
        let state = scene.state.lock();
        if state.capture.is_some() || state.pending.is_some() {
            return Err(AppError::conflict("A map load or capture is already pending"));
        }
        state.serial
    };
    let file = input.selection.file.clone().ok_or_else(|| AppError::refused("Select a graphics param to render"))?;
    let map = map
        .as_deref()
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .or(input.file_map.as_deref())
        .ok_or_else(|| AppError::refused("No map is known for this file"))?;
    let map = input
        .maps
        .iter()
        .find(|(entry, _)| entry.eq_ignore_ascii_case(map))
        .map(|(name, _)| name.to_owned())
        .ok_or_else(|| AppError::not_found("The requested map isn't available"))?;
    let hours = hours.unwrap_or(input.selection.hours);
    if !hours.is_finite() {
        return Err(AppError::invalid("Invalid time of day"));
    }
    let hours = hours.clamp(0., 24.);
    let normal = scene.renderer.prepare(cx, input.request(Some(map.clone()), false, None, input.selection.hours))?;
    cx.check()?;
    let publish = |p: &Project| {
        scene.verify(p, viewport)?;
        let state = scene.state.lock();
        if state.serial != serial || !input.current(p, view)? {
            return Err(AppError::conflict("The graphics param selection changed while preparing the map"));
        }
        Ok(())
    };
    cx.read(|p| {
        publish(p)?;
        let mut state = scene.state.lock();
        state.last = Some(LightingPicture::of(&input, &normal, scene.supported));
        scene.renderer.install(normal.clone(), true);
        Ok(())
    })?;
    let frame = scene.renderer.prepare(cx, input.request(Some(map.clone()), false, Some(game_mode), hours))?;
    cx.check()?;
    let ticket = serial.wrapping_add(1);
    cx.read(|p| {
        publish(p)?;
        let mut state = scene.state.lock();
        state.serial = ticket;
        state.capture = Some(ticket);
        scene.renderer.install(frame.clone(), false);
        Ok(())
    })?;
    Ok(Previous {
        file,
        map,
        hours,
        lit: frame.lit(),
        bounds: frame.bounds(),
        serial: ticket,
        viewport,
        normal,
        selection: input.selection,
        params: input.params,
    })
}
