//! Effects that are damaged or too large: they have to end soon, without a panic.

use crate::older::{appearance, basic, effect, particles, value};
use crate::play::Host;
use crate::{Effect, EFFECTS};
use sb_fx::fxr3::{Fxr, FxrAction, FxrNode, FxrProperty};
use sb_fxmodel::fx_runtime::*;
use sb_io::Vector3;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

const TICK: f32 = 1.0 / 30.0;

fn endless() -> FxStateLogic {
    FxStateLogic::Exits(Vec::new())
}

fn emitter(config: FxConfigDef, children: Vec<FxNodeDef>) -> FxNodeDef {
    let children = children.into_iter().map(Arc::new).collect();
    FxNodeDef { kind: FxNodeKind::NodeEmitter, children, ..basic(config) }
}

/// An effect in the middle of its run, with what it needs.
fn run(def: Arc<FxEffectDef>, steps: usize, context: &mut FxRuntimeContext) -> FxEffectInstance {
    let mut effect = FxEffectInstance::new(def, 1, context);
    for _ in 0..steps {
        effect.update(TICK, context, &mut ());
    }
    effect
}

#[test]
fn a_huge_number_of_emissions_stops_at_the_limits() {
    let start = Instant::now();
    let limits = FxRuntimeContext::default();
    assert_eq!((limits.max_particles, limits.max_nodes), (20_000, 4_000));
    assert_eq!((limits.max_proxy_depth, limits.max_emissions_per_update), (6, 256));

    let many = |config| FxConfigDef { per_emission: value(3e9), ..config };
    let mut context = FxRuntimeContext::default();
    run(effect(1, endless(), vec![basic(many(particles(0.0, -1.0)))]), 10, &mut context);
    assert_eq!(context.counts.particles, context.max_particles);
    assert_eq!(context.counts.particle_cap_hits, 10 * i32::MAX as u64 - context.max_particles as u64);

    let mut context = FxRuntimeContext::default();
    let emitted = basic(particles(1.0, 1.0));
    let nodes = vec![emitter(many(particles(0.0, -1.0)), vec![emitted])];
    run(effect(1, endless(), nodes), 10, &mut context);
    assert_eq!(context.counts.nodes, context.max_nodes);
    assert!(context.counts.node_cap_hits > i32::MAX as u64);

    // Nothing to emit, however often
    let mut context = FxRuntimeContext::default();
    run(effect(1, endless(), vec![emitter(many(particles(0.0, -1.0)), Vec::new())]), 10, &mut context);
    assert_eq!(context.counts.nodes, 2);
    assert!(start.elapsed() < Duration::from_secs(20));
}

#[test]
fn a_gpu_system_has_a_limit() {
    let def = FxGpuParticleDef { per_emission: i32::MAX, per_emission_max: 0, duration: 1e9, ..Default::default() };
    let mut config = particles(1.0, 1.0);
    config.appearances = vec![appearance("Gpu", FxAppearance::GpuParticles(Arc::new(def)))];
    let effect = run(effect(1, endless(), vec![basic(config)]), 5, &mut FxRuntimeContext::default());
    let systems: Vec<_> = effect.nodes().flat_map(|node| node.gpu_systems().collect::<Vec<_>>()).collect();
    assert_eq!(systems.len(), 1);
    assert_eq!(systems[0].1.particles().len(), FxGpuParticleDef::MAX_PARTICLES);
    // Two emissions in the first update
    assert_eq!(systems[0].1.dropped(), 6 * i32::MAX as u64 - FxGpuParticleDef::MAX_PARTICLES as u64);
}

#[test]
fn many_forces_stop_at_the_limit() {
    let force = |kind| appearance("Force", FxAppearance::Force(Arc::new(FxForceDef { kind, ..FxForceDef::default() })));
    let mut config = FxConfigDef {
        per_emission: value(1000.0),
        particle_force_move: FxMoveKind::Acceleration,
        particle_force_value: value(1.0),
        ..particles(0.0, -1.0)
    };
    config.appearances = vec![force(FxForceKind::Wind), force(FxForceKind::Turbulence)];
    let mut context = FxRuntimeContext::default();
    run(effect(1, endless(), vec![basic(config)]), 2, &mut context);
    // The first update has no particles yet
    assert_eq!((context.max_forces, context.forces.volumes.len()), (256, 256));
    assert_eq!(context.counts.force_cap_hits, 2 * 1000 - 256);
}

/// In C#, each emitted node with others below it counts as one that is still there, so its emitter stops for good.
#[test]
fn nodes_that_are_gone_make_room_for_others() {
    let mut context = FxRuntimeContext::default();
    context.max_nodes = 100;
    let inner = FxNodeDef { children: vec![Arc::new(basic(particles(0.1, 0.1)))], ..basic(particles(0.1, 0.1)) };
    let emitted = FxNodeDef {
        kind: FxNodeKind::Proxy,
        proxy: Some(FxProxyTarget::Inline(effect(
            2,
            FxStateLogic::UntilChildrenEnd,
            vec![basic(FxConfigDef { duration: value(0.2), ..particles(0.1, 0.1) })],
        ))),
        ..basic(FxConfigDef { duration: value(0.3), ..FxConfigDef::default() })
    };
    let short = FxNodeDef {
        children: vec![Arc::new(inner)],
        ..basic(FxConfigDef { duration: value(0.2), ..particles(0.1, 0.1) })
    };
    let def = effect(1, endless(), vec![emitter(particles(0.1, 1.0), vec![emitted, short])]);
    let mut effect = FxEffectInstance::new(def, 1, &mut context);
    for _ in 0..3000 {
        effect.update(TICK, &mut context, &mut ());
        assert_eq!(context.counts.nodes, effect.nodes().count());
    }
    assert_eq!(context.counts.node_cap_hits, 0);
    assert!(context.counts.nodes > 10 && context.counts.nodes < 60, "{:?}", context.counts);
    // Their places in the list are used again, too
    assert!(format!("{effect:?}").matches("Node {").count() < 100);

    effect.terminate();
    effect.simulate_to(effect.time() + 2.0, TICK, &mut context, &mut ());
    assert!(effect.is_finished());
    assert_eq!(context.counts.particles, 0);
}

#[test]
fn times_that_make_no_sense_do_nothing() {
    let def = effect(1, endless(), vec![basic(particles(0.1, 0.5))]);
    let mut context = FxRuntimeContext::default();
    let mut effect = run(def, 30, &mut context);
    let (time, count) = (effect.time(), context.counts);
    for dt in [0.0, -0.0, -1.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        effect.update(dt, &mut context, &mut ());
        effect.simulate_to(dt, TICK, &mut context, &mut ());
    }
    assert_eq!((effect.time(), context.counts), (time, count));

    // One step to the end, as these don't get there
    for (i, step) in [0.0, -1.0, 1e-20, f32::NAN, f32::INFINITY].into_iter().enumerate() {
        let to = time + 0.1 * (i + 1) as f32;
        effect.simulate_to(to, step, &mut context, &mut ());
        assert!((effect.time() - to).abs() < 1e-5, "{step}: {}", effect.time());
    }
}

#[test]
fn an_effect_simulates_to_the_very_time() {
    let def = effect(1, endless(), vec![basic(particles(0.1, 0.5))]);
    let mut context = FxRuntimeContext::default();
    let mut effect = FxEffectInstance::new(def, 1, &mut context);
    for (to, expected) in [(1.0, 1.0), (1.000_1, 1.000_1), (0.5, 1.000_1), (1.625, 1.625)] {
        effect.simulate_to(to, 0.25, &mut context, &mut ());
        assert_eq!(effect.time(), expected);
    }
}

#[test]
fn a_proxy_without_an_effect_ends() {
    struct Any(Arc<FxEffectDef>);
    impl FxHost for Any {
        fn effect(&mut self, _: i32) -> Option<Arc<FxEffectDef>> {
            Some(Arc::clone(&self.0))
        }
    }
    let proxy = |proxy| FxNodeDef { kind: FxNodeKind::Proxy, proxy, ..Default::default() };
    let ids = [None, Some(-1), Some(0), Some(1)].map(|id| proxy(id.map(FxProxyTarget::Effect)));
    let mut context = FxRuntimeContext::default();
    let mut instance = FxEffectInstance::new(effect(1, endless(), ids.to_vec()), 1, &mut context);
    instance.update(TICK, &mut context, &mut Any(effect(2, endless(), Vec::new())));
    let states = instance.root().children().map(|node| (node.proxy().is_some(), node.is_expired()));
    assert_eq!(states.collect::<Vec<_>>(), [(false, true), (false, true), (true, false), (true, false)]);
    assert_eq!(context.counts.missing_proxies, 2);
}

#[test]
fn an_effect_that_starts_itself_stops_at_the_depth() {
    struct Itself(Option<Arc<FxEffectDef>>);
    impl FxHost for Itself {
        fn effect(&mut self, _: i32) -> Option<Arc<FxEffectDef>> {
            self.0.clone()
        }
    }
    let proxy = || FxNodeDef { kind: FxNodeKind::Proxy, proxy: Some(FxProxyTarget::Effect(1)), ..Default::default() };
    let def = effect(1, endless(), vec![proxy(), proxy()]);
    let mut context = FxRuntimeContext::default();
    let mut effect = FxEffectInstance::new(Arc::clone(&def), 1, &mut context);
    let mut host = Itself(Some(def));
    for _ in 0..20 {
        effect.update(TICK, &mut context, &mut host);
    }
    // Two in each: 1 + 2 + 4 and so on, with a root for each effect
    assert_eq!(effect.nodes().map(|node| node.effect().depth()).max(), Some(6));
    assert_eq!(context.counts.nodes, 3 * 127);
    assert!(context.counts.proxy_depth_hits >= 128);
    effect.terminate();
    effect.update(TICK, &mut context, &mut host);
    assert!(effect.is_finished());
}

#[test]
fn deep_effects_run() {
    let mut node = basic(particles(0.1, 0.5));
    for i in 0..500 {
        let children = vec![Arc::new(node)];
        node = if i % 3 == 0 { emitter(particles(0.1, 0.5), Vec::new()) } else { basic(particles(0.5, 0.5)) };
        node.children = children;
    }
    let mut context = FxRuntimeContext::default();
    let mut effect = run(effect(1, endless(), vec![node]), 60, &mut context);
    assert_eq!(context.counts.nodes, effect.nodes().count());
    assert!(context.counts.nodes > 500);
    let config = effect.nodes().find_map(|node| node.config()?.source);
    assert!(config.is_none());
    effect.terminate();
    effect.simulate_to(effect.time() + 1.0, TICK, &mut context, &mut ());
    assert!(effect.is_finished());
}

/// Changes a file at random, in ways that a schema doesn't expect.
struct Damage(FxRandom);

impl Damage {
    fn chance(&mut self, chance: f32) -> bool {
        self.0.unit() < chance
    }

    fn list<T: Clone>(&mut self, list: &mut Vec<T>, chance: f32) {
        if list.is_empty() || !self.chance(chance) {
            return;
        }
        let place = self.0.next_u32() as usize % list.len();
        match self.0.next_u32() % 3 {
            0 => drop(list.remove(place)),
            1 => list.insert(place, list[place].clone()),
            _ => list.truncate(place),
        }
    }

    fn words(&mut self, words: &mut Vec<u32>, chance: f32) {
        self.list(words, chance);
        if !words.is_empty() && self.chance(chance) {
            let place = self.0.next_u32() as usize % words.len();
            words[place] = match self.0.next_u32() % 4 {
                0 => self.0.next_u32(),
                1 => f32::NAN.to_bits(),
                2 => (self.0.signed() * 1e10).to_bits(),
                _ => self.0.next_u32() % 5,
            };
        }
    }

    fn property(&mut self, property: &mut FxrProperty) {
        self.words(&mut property.fields, 0.05);
        self.list(&mut property.modifiers, 0.05);
        for modifier in &mut property.modifiers {
            let modifier = Arc::make_mut(modifier);
            self.words(&mut modifier.fields, 0.1);
            self.list(&mut modifier.properties, 0.1);
            modifier.properties.iter_mut().for_each(|p| self.property(p));
        }
    }

    fn action(&mut self, action: &mut FxrAction) {
        self.words(&mut action.fields1, 0.05);
        self.words(&mut action.fields2, 0.05);
        self.list(&mut action.properties1, 0.05);
        self.list(&mut action.properties2, 0.05);
        action.properties1.iter_mut().chain(&mut action.properties2).for_each(|p| self.property(p));
    }

    fn node(&mut self, node: &mut FxrNode) {
        self.list(&mut node.children, 0.1);
        self.list(&mut node.configs, 0.1);
        self.list(&mut node.actions, 0.1);
        node.actions.iter_mut().for_each(|action| self.action(action));
        for config in &mut node.configs {
            self.list(&mut config.actions, 0.1);
            config.actions.iter_mut().for_each(|action| self.action(action));
        }
        node.children.iter_mut().for_each(|child| self.node(child));
    }

    fn file(&mut self, file: &mut Fxr) {
        self.list(&mut file.states, 0.3);
        file.states.iter_mut().for_each(|state| self.list(&mut state.conditions, 0.3));
        self.node(&mut file.root);
    }
}

/// Uses all that a renderer asks of an effect.
fn look_at(effect: &FxEffectInstance, host: &dyn FxHost) {
    let eye = Vector3::new(0.0, 1.0, -5.0);
    for at in effect.visible_particles(|_, _| false) {
        for appearance in &at.node.config().unwrap().appearances {
            match &appearance.content {
                FxAppearance::Billboard(def) => drop(def.evaluate(&at, host)),
                FxAppearance::Tracer(def) => def.segments(&at, eye, host, &mut Vec::new()),
                FxAppearance::Line(def) => drop(def.evaluate(&at, eye, host)),
                FxAppearance::Model(def) => drop(def.evaluate(&at, eye, Vector3::UNIT_Z, host)),
                FxAppearance::Light(def) => drop(def.evaluate(&at, host)),
                FxAppearance::LensFlare(def) => drop(def.evaluate(&at, 0, 0, host)),
                FxAppearance::LightShaft(def) => drop(def.evaluate(&at, 0, host)),
                FxAppearance::None | FxAppearance::Force(_) | FxAppearance::GpuParticles(_) => {}
            }
        }
    }
    for node in effect.visible_nodes(|_, _| false) {
        for (_, system) in node.gpu_systems() {
            for particle in system.particles() {
                system.color_of(particle, &node, host);
                system.frame_of(particle);
            }
        }
    }
}

#[test]
fn damaged_files_run() {
    let mut names: Vec<_> = EFFECTS.keys().collect();
    names.sort();
    let mut particles = 0;
    for (i, name) in names.into_iter().enumerate() {
        let whole = &EFFECTS[name];
        for seed in 1..=6 {
            let mut file = whole.file.clone();
            Damage(FxRandom::new(i as u32 * 100 + seed)).file(&mut file);
            let effect = Effect::new(whole.game, file);

            let mut context = FxRuntimeContext::default();
            (context.max_particles, context.max_nodes) = (300, 200);
            let external = HashMap::from([(1, 0.5), (2, f32::NAN)]);
            let mut host = Host { game: Some(whole.game), external, motion: 1 };
            let mut instance = FxEffectInstance::new(effect.def, seed, &mut context);
            for _ in 0..15 {
                instance.update(TICK, &mut context, &mut host);
                assert_eq!(context.counts.nodes, instance.nodes().count(), "{name}, {seed}");
            }
            look_at(&instance, &host);
            particles += context.counts.particles;
            instance.terminate();
            instance.update(TICK, &mut context, &mut host);
        }
    }
    assert!(particles > 1000);
}
