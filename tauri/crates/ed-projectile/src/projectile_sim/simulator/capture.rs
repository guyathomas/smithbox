//! Keep the projectile at a specific frame until GPU readback finishes.
//! A later manual transport command supersedes the capture.
use super::*;

pub struct Still {
    pub shown: Playback,
    token: Arc<()>,
    resume: bool,
}
impl Still {
    pub fn pause(project: &Project, row: u32, time: Option<f32>) -> Result<Self> {
        let simulator = project.parts.get::<Simulator>()?;
        let mut state = simulator.state.lock();
        state.refresh(project)?;
        if state.shown.selected.as_ref().is_none_or(|active| active.row != row) {
            return Err(changed());
        }
        let duration = state
            .shown
            .result
            .as_ref()
            .ok_or_else(|| AppError::refused("No trajectory to render for the selected row."))?
            .duration;
        if let Some(time) = time {
            if !time.is_finite() {
                return Err(AppError::invalid("Invalid playback time."));
            }
            state.shown.time = time.max(0.).min(duration);
        }
        let resume = std::mem::take(&mut state.shown.playing);
        let token = Arc::new(());
        state.capture = Some(token.clone());
        let shown = state.shown.clone();
        drop(state);
        announce(project, ViewChange::Active);
        Ok(Self { shown, token, resume })
    }
    pub fn check(&self, project: &Project) -> Result<()> {
        let mut state = project.parts.get::<Simulator>()?.state.lock();
        state.refresh(project)?;
        if state.shown.simulation != self.shown.simulation
            || !state.capture.as_ref().is_some_and(|key| Arc::ptr_eq(key, &self.token))
        {
            return Err(changed());
        }
        Ok(())
    }
    pub fn restore(self, project: &Project) -> Result<()> {
        let mut state = project.parts.get::<Simulator>()?.state.lock();
        if state.capture.as_ref().is_some_and(|key| Arc::ptr_eq(key, &self.token)) {
            state.capture = None;
            state.shown.playing = self.resume;
            drop(state);
            announce(project, ViewChange::Active);
        }
        Ok(())
    }
}
fn changed() -> AppError {
    AppError::conflict("The selected projectile or its playback changed during capture.")
}
