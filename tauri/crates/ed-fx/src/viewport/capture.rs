//! Hold the chosen effect still for readback. The revision guard lets
//! later manual playback commands take precedence over restoration.
use super::*;

pub struct Still {
    pub time: f32,
    pub bounds: BoundingBox,
    pub selection: Option<BoundingBox>,
    viewport: ViewportId,
    key: Key,
    playing: bool,
    revision: u64,
}

impl Still {
    pub fn prepare(cx: &TaskContext, viewport: ViewportId, wanted: i32, time: Option<f32>) -> Result<Self> {
        let picture = sync(cx.clone(), DrawFx { viewport, reload: false })?;
        if picture.effect != Some(wanted) {
            return Err(AppError::refused("The selected effect is not ready to preview."));
        }
        cx.read(|p| {
            let scene = editor::state::<Scene>(p, viewport)?;
            let current = scene.current.read().clone().ok_or_else(changed)?;
            if current.effect != wanted || !Snapshot::of(p, scene.view)?.is_some_and(|s| s.key == current.key) {
                return Err(changed());
            }
            let selection = scene.report.read().1;
            let mut playback = scene.playback.lock();
            let playing = playback.playing;
            playback.change(FxControl::Seek { time: time.unwrap_or(1.) }, &p.shared.get::<Settings>().fx_editor)?;
            let still = Self {
                time: playback.time,
                bounds: current.full_bounds,
                selection,
                viewport,
                key: current.key.clone(),
                playing,
                revision: playback.revision,
            };
            scene.stage.viewport.changed();
            Ok(still)
        })
    }
    pub fn report(&self, p: &Project) -> Result<(usize, Option<String>)> {
        let scene = editor::state::<Scene>(p, self.viewport)?;
        if !Snapshot::of(p, scene.view)?.is_some_and(|s| s.key == self.key)
            || scene.playback.lock().revision != self.revision
        {
            return Err(changed());
        }
        let report = scene.report.read();
        Ok((report.0.particles, report.0.error.clone()))
    }
    pub fn restore(self, p: &Project) -> Result<()> {
        let scene = editor::state::<Scene>(p, self.viewport)?;
        let mut playback = scene.playback.lock();
        if playback.revision == self.revision {
            playback.change(FxControl::Playing { value: self.playing }, &p.shared.get::<Settings>().fx_editor)?;
            scene.stage.viewport.changed();
        }
        Ok(())
    }
}
fn changed() -> AppError {
    AppError::conflict("The selected effect or its playback changed during capture.")
}
