//! One independent simulation for each cue. Sampling motion at simulation time
//! keeps a trail attached to the same places during a seek and normal playback.
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::sync::Arc;

use sb_fxmodel::fx_runtime::{FxEffectDef, FxEffectInstance, FxHost, FxRuntimeContext};
use sb_io::{Matrix4x4, Vector3};

use super::{Cue, Stats};

#[derive(PartialEq, Eq, Hash, Clone, Copy)]
struct Key {
    effect: i32,
    seed: u32,
    start: u32,
    end: Option<u32>,
}

pub(super) type Definitions = BTreeMap<i32, Arc<FxEffectDef>>;

struct Host<'a> {
    defs: &'a Definitions,
    cue: &'a Cue<'a>,
}

impl FxHost for Host<'_> {
    fn effect(&mut self, id: i32) -> Option<Arc<FxEffectDef>> {
        self.defs.get(&id).cloned()
    }
    fn motion(&self, time: f32) -> Option<Matrix4x4> {
        Some((self.cue.world_at)(self.cue.start + time))
    }
}

struct Running {
    key: Key,
    instance: FxEffectInstance,
    context: FxRuntimeContext,
}

impl Running {
    fn start(key: Key, def: &Arc<FxEffectDef>) -> Self {
        let mut context = FxRuntimeContext::default();
        let instance = FxEffectInstance::new(def.clone(), key.seed, &mut context);
        Self { key, instance, context }
    }

    fn simulate(&mut self, target: f32, host: &mut Host) {
        let behind = target - self.instance.time();
        if behind > 0. {
            // The source player bounds the cost of a long timeline seek to 900 steps.
            self.instance.simulate_to(target, (1f32 / 30.).max(behind / 900.), &mut self.context, host);
        }
    }
}

#[derive(Default)]
pub(super) struct Timeline {
    running: Vec<Running>,
}

impl Timeline {
    pub fn clear(&mut self) {
        self.running.clear();
    }

    pub fn instances(&self) -> impl Iterator<Item = &FxEffectInstance> {
        self.running.iter().map(|r| &r.instance).filter(|i| !i.is_finished())
    }

    pub fn update(
        &mut self,
        defs: &Definitions,
        cues: &[Cue],
        time: f32,
        eye: Vector3,
        linger: f32,
        stats: &mut Stats,
    ) {
        let mut previous = HashMap::<Key, VecDeque<Running>>::new();
        for run in self.running.drain(..) {
            previous.entry(run.key).or_default().push_back(run);
        }
        for cue in cues {
            let local = time - cue.start;
            if !local.is_finite() || local < 0. || cue.end.is_some_and(|end| time > end + linger) {
                continue;
            }
            let Some(def) = defs.get(&cue.id) else {
                stats.missing += 1;
                continue;
            };
            let seed = if cue.seed == 0 { (cue.id as u32) | 1 } else { cue.seed };
            let key = Key { effect: cue.id, seed, start: cue.start.to_bits(), end: cue.end.map(f32::to_bits) };
            let mut running = previous
                .get_mut(&key)
                .and_then(VecDeque::pop_front)
                .filter(|r| Arc::ptr_eq(def, r.instance.def()) && local >= r.instance.time() - 1e-4)
                .unwrap_or_else(|| Running::start(key, def));
            running.context.camera_position = eye;
            let mut host = Host { defs, cue };
            if let Some(stop) = cue.end.map(|end| (end - cue.start).max(0.)) {
                if !running.instance.is_terminated() && local >= stop {
                    running.simulate(stop, &mut host);
                    running.instance.terminate();
                }
            }
            running.simulate(local, &mut host);
            if !running.instance.is_finished() {
                stats.active += 1;
                stats.particles += running.context.counts.particles;
            }
            self.running.push(running);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sb_fxmodel::fx_runtime::{FxNodeDef, FxNodeKind, FxStateLogic};

    fn definition() -> Arc<FxEffectDef> {
        Arc::new(FxEffectDef {
            id: 6,
            states: FxStateLogic::Fxr(Vec::new()),
            root: Arc::new(FxNodeDef { kind: FxNodeKind::Root, ..Default::default() }),
            untyped_actions: 0,
            unmapped: Default::default(),
        })
    }

    #[test]
    fn moving_cues_rewind_restart_on_replacement_and_release_after_linger() {
        let mut timeline = Timeline::default();
        let mut defs = Definitions::from([(6, definition())]);
        let motion = |t| Matrix4x4::from_translation(Vector3::new(t, 1., 2.));
        let cues = [
            Cue { id: 6, start: 3., end: Some(4.), seed: 0, world_at: &motion },
            Cue { id: 7, start: 3., end: None, seed: 1, world_at: &motion },
        ];
        let advance = |line: &mut Timeline, defs: &Definitions, time: f32| {
            let mut stats = Stats::default();
            line.update(defs, &cues, time, Vector3::ZERO, 2., &mut stats);
            stats
        };
        advance(&mut timeline, &defs, 1.);
        assert!(timeline.running.is_empty());
        assert_eq!(advance(&mut timeline, &defs, 3.5).missing, 1);
        let first = &timeline.running[0].instance;
        assert_eq!(first.seed(), 7);
        assert!((first.time() - 0.5).abs() < 1e-4);
        assert!((first.world().m41 - 3.5).abs() < 1e-4);
        advance(&mut timeline, &defs, 4.2);
        assert!(timeline.running[0].instance.is_terminated());
        advance(&mut timeline, &defs, 3.2);
        assert!(!timeline.running[0].instance.is_terminated());
        assert!((timeline.running[0].instance.world().m41 - 3.2).abs() < 1e-4);
        defs.insert(6, definition());
        advance(&mut timeline, &defs, 3.4);
        assert!(Arc::ptr_eq(timeline.running[0].instance.def(), &defs[&6]));
        advance(&mut timeline, &defs, 6.1);
        assert!(timeline.running.is_empty());
    }
}
