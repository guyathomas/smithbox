//! Effects attached to the world can finish and start over independently.
//! Unlike timeline cues they remain live while another source moves in or
//! out of range. The host owns the clock and the stage.
use super::{Display, Library, Picture, Settings, Stats};
use sb_contract::Result;
use sb_fxmodel::fx_runtime::{FxEffectDef, FxEffectInstance, FxHost, FxRuntimeContext};
use sb_io::{Matrix4x4, Vector3};
use sb_render::scene_pipeline::SceneLight;
use sb_render::viewport_host::Stage;
use std::{collections::HashMap, sync::Arc};

const PREWARM: f32 = 1.5;
const SHORT_LIFE: f32 = 0.1;
const SHORT_RESTARTS: u8 = 8;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Emitter {
    pub object: u32,
    pub slot: u8,
    pub effect: i32,
    pub seed: u32,
    pub world: Matrix4x4,
}

pub struct Tick {
    pub elapsed: f32,
    pub playing: bool,
    pub eye: Vector3,
    pub forward: Vector3,
}

struct Motion<'a> {
    world: Matrix4x4,
    library: &'a Library,
}

impl FxHost for Motion<'_> {
    fn effect(&mut self, id: i32) -> Option<Arc<FxEffectDef>> {
        self.library.effect(id).cloned()
    }
    fn motion(&self, _time: f32) -> Option<Matrix4x4> {
        Some(self.world)
    }
}

struct Running {
    key: (u32, u8),
    effect: FxEffectInstance,
    context: FxRuntimeContext,
    short: u8,
}

impl Running {
    fn start(source: &Emitter, def: &Arc<FxEffectDef>, eye: Vector3) -> Self {
        let mut context = FxRuntimeContext::default();
        context.camera_position = eye;
        let effect = FxEffectInstance::new(def.clone(), source.seed, &mut context);
        Self { key: (source.object, source.slot), effect, context, short: 0 }
    }

    fn update(&mut self, def: &Arc<FxEffectDef>, source: &Emitter, tick: &Tick, first: bool, host: &mut dyn FxHost) {
        if self.short > SHORT_RESTARTS {
            return;
        }
        self.context.camera_position = tick.eye;
        if !tick.playing {
            return;
        }
        if first {
            self.effect.simulate_to(PREWARM, 1. / 15., &mut self.context, host);
        } else if tick.elapsed > 0. {
            let target = self.effect.time() + tick.elapsed;
            self.effect.simulate_to(target, 1. / 30., &mut self.context, host);
        }
        if self.effect.is_finished() {
            let short = if self.effect.time() < SHORT_LIFE { self.short + 1 } else { 0 };
            if short <= SHORT_RESTARTS {
                *self = Self::start(source, def, tick.eye);
            }
            self.short = short;
        }
    }
}

/// Keeps CPU state and GPU proxies for just one map viewport. It does not
/// retain a Stage, so the owning project and viewport can close at any time.
#[derive(Default)]
pub struct Ambient {
    display: Display,
    running: Vec<Running>,
}

impl Ambient {
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    pub fn lights(&self) -> &[SceneLight] {
        self.display.lights()
    }

    pub fn frame(&mut self, stage: &Stage, library: &Arc<Library>, sources: &[Emitter], tick: Tick) -> Result<Stats> {
        let mut stats = Stats::default();
        let mut prior: HashMap<_, _> = self.running.drain(..).map(|r| (r.key, r)).collect();
        for source in sources {
            let Some(def) = library.effect(source.effect) else {
                stats.missing += 1;
                continue;
            };
            let existing = prior
                .remove(&(source.object, source.slot))
                .filter(|old| Arc::ptr_eq(old.effect.def(), def) && old.effect.seed() == source.seed);
            let first = existing.is_none();
            let mut run = existing.unwrap_or_else(|| Running::start(source, def, tick.eye));
            let mut host = Motion { world: source.world, library };
            run.update(def, source, &tick, first, &mut host);
            if !run.effect.is_finished() {
                stats.active += 1;
                stats.particles += run.context.counts.particles;
            }
            self.running.push(run);
        }
        let settings = Settings::from(&stage.host.shared.get::<sb_settings::Settings>().fx_editor);
        let picture = Picture { stage, library, settings, host: &(), eye: tick.eye, forward: tick.forward };
        self.display.draw(
            picture,
            self.running.iter().map(|r| &r.effect).filter(|e| !e.is_finished()),
            &|_, _| false,
            &mut stats,
        )?;
        Ok(stats)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sb_fxmodel::fx_runtime::{FxNodeDef, FxNodeKind, FxStateLogic};

    #[test]
    fn pause_preserves_simulation_and_the_camera_follows() {
        let def = Arc::new(FxEffectDef {
            id: 3,
            states: FxStateLogic::Fxr(Vec::new()),
            root: Arc::new(FxNodeDef { kind: FxNodeKind::Root, ..Default::default() }),
            untyped_actions: 0,
            unmapped: Default::default(),
        });
        let source = Emitter { object: 22, slot: 3, effect: 3, seed: 31, world: Matrix4x4::IDENTITY };
        let mut run = Running::start(&source, &def, Vector3::ZERO);
        let mut tick = Tick { eye: Vector3::UNIT_X, forward: Vector3::UNIT_Z, playing: false, elapsed: 0.05 };
        run.update(&def, &source, &tick, true, &mut ());
        assert_eq!(run.context.camera_position, tick.eye);
        assert_eq!(run.effect.time(), 0.);
        tick.playing = true;
        run.update(&def, &source, &tick, true, &mut ());
        assert_eq!(run.effect.time(), PREWARM);
        run.update(&def, &source, &tick, false, &mut ());
        let after = run.effect.time();
        assert!(after > PREWARM);
        tick.playing = false;
        run.update(&def, &source, &tick, false, &mut ());
        assert_eq!(run.effect.time(), after);
    }
}
