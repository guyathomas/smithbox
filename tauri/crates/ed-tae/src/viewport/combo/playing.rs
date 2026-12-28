//! Selection changes have to go through the editor on the project
//! thread. The renderer holds the cut pose until the matching ticket is
//! consumed. A delayed status poll cannot advance a new combo.
use super::super::{state::State, Key, Scene};
use super::{changed, scene, timing::Timing, ComboCut, ComboId, Step};
use crate::{
    playback::{Clock, Take},
    tae_data::TimeActBanks,
    tae_edit::{info, words, TimeActViews},
};
use sb_contract::{AppError, Project, Result};
use sb_io::Matrix4x4;
use sb_render::{editor, presenter::ViewportId};
use sb_settings::settings::TimeActEditorSettings as Options;
use serde::Deserialize;
use ts_rs::TS;

pub(in crate::viewport) struct Running {
    pub source: u32,
    pub step: Step,
    pub index: usize,
    pub early: bool,
    pub saved_loop: bool,
    animation: u32,
    ticket: u32,
    carried: Option<Matrix4x4>,
}

impl Running {
    pub fn selecting(&self) -> bool {
        self.carried.is_some()
    }
    pub fn matches(&self, key: &Key) -> bool {
        key.source == Some(self.source) && key.animation == Some(self.animation)
    }
    fn timing(&self, take: &Take, clock: &Clock, options: &Options) -> Timing {
        let disabled = options.TimeActEditor_Sim_State_Info.then_some(&clock.disabled);
        self.step.timing(&take.events, take.frame_duration(), take.duration(), disabled, self.early)
    }
    pub fn incoming(&mut self, take: &Take, clock: &Clock, options: &Options) -> Option<(f32, Matrix4x4)> {
        let carried = self.carried.take()?;
        Some((self.timing(take, clock, options).span.0, carried))
    }
}

pub(in crate::viewport) struct Progress {
    pub end: f32,
    pub next: Option<u32>,
    pub cut: Option<ComboCut>,
}

impl State {
    pub(in crate::viewport) fn combo_status(&self, options: &Options) -> Option<Progress> {
        if self.capturing {
            return None;
        }
        let active = self.combo.as_ref()?;
        let take = self.take()?;
        if active.selecting() || take.uid != active.animation {
            return None;
        }
        let timing = active.timing(take, &self.clock, options);
        let end = timing.span.1;
        let next = (self.clock.time >= end - 0.0001).then_some(active.ticket);
        Some(Progress { end, next, cut: timing.cut })
    }
    pub(in crate::viewport) fn end_combo(&mut self) {
        if let Some(active) = self.combo.take() {
            self.clock.looping = active.saved_loop;
            self.refresh();
        }
    }
}

#[derive(Deserialize, TS)]
pub(super) struct ComboStart {
    id: ComboId,
    index: usize,
}
#[derive(Deserialize, TS)]
pub(super) struct ComboAdvance {
    viewport: ViewportId,
    ticket: u32,
}

pub(super) fn start(p: &mut Project, args: ComboStart) -> Result<()> {
    let (view, _) = args.id.get(p)?;
    if args.index >= view.combos.steps(args.id.source).len() {
        return Err(changed());
    }
    let scene = scene(p, args.id.view)?;
    let mut state = scene.state.lock();
    let result = begin(p, &scene, &mut state, args.id.source, args.index, Matrix4x4::IDENTITY);
    drop(state);
    scene.stage.viewport.changed();
    result
}

pub(super) fn stop(p: &mut Project, id: ComboId) -> Result<()> {
    id.get(p)?;
    let scene = scene(p, id.view)?;
    let mut state = scene.state.lock();
    if state.combo.as_ref().is_some_and(|r| r.source != id.source) {
        return Err(changed());
    }
    if state.combo.is_some() {
        state.end_combo();
        let time = state.clock.time;
        state.clock.seek(time);
        state.changed();
    }
    drop(state);
    scene.stage.viewport.changed();
    TimeActViews::playback_changed(p, id.view);
    Ok(())
}

pub(super) fn advance(p: &mut Project, args: ComboAdvance) -> Result<()> {
    let scene = editor::state::<Scene>(p, args.viewport)?;
    let mut state = scene.state.lock();
    let step = state.combo_status(&p.shared.get::<sb_settings::Settings>().time_act_editor);
    if step.and_then(|current| current.next) != Some(args.ticket) {
        return Ok(());
    }
    let Some(active) = state.combo.as_ref() else { return Ok(()) };
    let view = p.parts.get::<TimeActViews>()?.get(scene.view)?;
    let source = active.source;
    let index = active.index + 1;
    let result = if view.source() != Some(source) || view.animation() != Some(active.animation) {
        state.end_combo();
        Ok(())
    } else {
        let carry = if index >= view.combos.steps(source).len() {
            Matrix4x4::IDENTITY
        } else {
            state.drive.as_ref().map_or(Matrix4x4::IDENTITY, |d| d.animator.root_motion())
        };
        begin(p, &scene, &mut state, source, index, carry)
    };
    drop(state);
    scene.stage.viewport.changed();
    result
}

fn begin(
    p: &mut Project,
    scene: &Scene,
    state: &mut State,
    source: u32,
    index: usize,
    carried: Matrix4x4,
) -> Result<()> {
    let slot = p.parts.get::<TimeActViews>()?.get(scene.view)?;
    let plan = &slot.combos;
    let steps = plan.steps(source);
    let container = p.parts.get::<TimeActBanks>()?.source(source)?;
    for n in index..index + steps.len() {
        if !plan.looping && n >= steps.len() {
            break;
        }
        let target = n % steps.len();
        let step = &steps[target];
        let Some((_, animation)) = container.find_animation(step.animation) else {
            info(p, "TAE_ComboBuilder_Animation_Not_Found", &[&container.rules.animation_name(step.animation)]);
            continue;
        };
        let (step, early, uid) = (step.clone(), plan.early, animation.uid);
        let saved_loop = state.combo.as_ref().map_or(state.clock.looping, |c| c.saved_loop);
        TimeActViews::select_animation(p, scene.view, Some(uid))?;
        state.combo = Some(Running {
            source,
            index: target,
            step,
            early,
            saved_loop,
            animation: uid,
            ticket: p.new_id(),
            carried: Some(carried),
        });
        state.clock.looping = false;
        state.clock.seek(state.clock.time);
        state.changed();
        TimeActViews::playback_changed(p, scene.view);
        return Ok(());
    }
    let exhausted = plan.looping || index == 0;
    if state.combo.is_some() {
        // A zero-length final step can finish before its first clock tick.
        // Keep the final pose even when normal playback loops.
        state.clock.seek(state.clock.time);
    }
    state.end_combo();
    TimeActViews::playback_changed(p, scene.view);
    if exhausted {
        return Err(AppError::not_found(words(p, "TAE_ComboBuilder_No_Animations_Found", &[])));
    }
    Ok(())
}
