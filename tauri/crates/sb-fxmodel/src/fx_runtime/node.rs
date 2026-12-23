use super::value::scalar;
use super::{
    FxAppearance, FxConfigDef, FxEffectInstance, FxEmitterKind, FxEvalContext, FxGpuSystem, FxHost, FxMoveKind,
    FxNodeDef, FxNodeKind, FxParticle, FxProxyTarget, FxRandom, FxRuntimeContext, FxTerminationKind,
};
use crate::numerics::{from_rotation_zxy, max, multiply, normalize_or_z, transform_normal, translate, RADIANS};
use sb_io::numerics::Matrix4x4;
use sb_io::Vector3;
use std::sync::Arc;

/// One of possibly many instances of a node of the definition.
#[derive(Debug, Clone)]
pub(super) struct Node {
    pub def: Arc<FxNodeDef>,
    pub seed: u32,
    pub random: FxRandom,
    /// The index of the config of the current state.
    pub config: Option<usize>,
    pub age: f32,
    /// Its duration is over: it only waits for what is left of it.
    pub is_expired: bool,
    /// It made all that its emitter can make.
    pub is_emitter_done: bool,
    pub is_dead: bool,
    /// Where it was emitted, in the parent's space.
    pub spawn_frame: Matrix4x4,
    pub world: Matrix4x4,
    /// Its opacity when it fades out.
    pub fade_alpha: f32,
    pub particles: Vec<FxParticle>,
    /// Indices into the effect's nodes.
    pub children: Vec<usize>,
    pub has_made_children: bool,
    pub proxy: Option<Box<FxEffectInstance>>,
    pub gpu_systems: Vec<GpuSystem>,
    /// Which child of a level of detail node is shown.
    pub shown_level: usize,

    pub(super) duration: f32,
    has_world: bool,
    base_transform: Matrix4x4,
    /// The config that the base transform and the duration are from.
    base_config: Option<usize>,
    /// What a detached node has as its parent's matrix.
    first_parent: Option<Matrix4x4>,
    displacement: Vector3,
    velocity_y: f32,
    velocity_z: f32,
    /// Whether it got its first speed, from which it accelerates.
    has_speed: bool,
    force_velocity: Vector3,
    /// Degrees.
    spin: Vector3,

    pub(super) next_emission: f32,
    pub(super) emissions: i32,
    pub(super) last_emit_position: Option<Vector3>,
}

/// A running GPU particle system, and the config and appearance that it is from.
#[derive(Debug, Clone)]
pub(super) struct GpuSystem {
    pub config: usize,
    pub appearance: usize,
    pub system: FxGpuSystem,
}

/// What an effect's nodes need to know in an update.
pub(super) struct Step<'a> {
    pub dt: f32,
    pub time: f32,
    pub state: i32,
    pub terminated_time: Option<f32>,
    pub depth: usize,
    pub context: &'a mut FxRuntimeContext,
    pub host: &'a mut dyn FxHost,
}

impl Step<'_> {
    pub fn is_terminated(&self) -> bool {
        self.terminated_time.is_some()
    }
}

/// What a node's parent has for it.
#[derive(Clone, Copy)]
pub(super) struct Parent {
    pub world: Matrix4x4,
    pub is_expired: bool,
}

impl Node {
    /// It counts towards the limit of nodes from now on.
    pub fn new(def: &Arc<FxNodeDef>, seed: u32, context: &mut FxRuntimeContext) -> Self {
        context.counts.nodes += 1;
        let seed = if seed == 0 { 1 } else { seed };
        Self {
            def: Arc::clone(def),
            seed,
            random: FxRandom::new(seed),
            config: None,
            age: 0.0,
            is_expired: false,
            is_emitter_done: false,
            is_dead: false,
            spawn_frame: Matrix4x4::IDENTITY,
            world: Matrix4x4::IDENTITY,
            fade_alpha: 1.0,
            particles: Vec::new(),
            children: Vec::new(),
            has_made_children: false,
            proxy: None,
            gpu_systems: Vec::new(),
            shown_level: 0,
            duration: -1.0,
            has_world: false,
            base_transform: Matrix4x4::IDENTITY,
            base_config: None,
            first_parent: None,
            displacement: Vector3::ZERO,
            velocity_y: 0.0,
            velocity_z: 0.0,
            has_speed: false,
            force_velocity: Vector3::ZERO,
            spin: Vector3::ZERO,
            next_emission: 0.0,
            emissions: 0,
            last_emit_position: None,
        }
    }

    /// Drops everything it made, and gives back its children.
    pub fn clear(&mut self, context: &mut FxRuntimeContext) -> Vec<usize> {
        context.counts.particles = context.counts.particles.saturating_sub(self.particles.len());
        self.particles = Vec::new();
        self.gpu_systems = Vec::new();
        if let Some(mut proxy) = self.proxy.take() {
            proxy.release_all(context);
        }
        std::mem::take(&mut self.children)
    }

    pub fn config(&self) -> Option<&FxConfigDef> {
        self.def.configs.get(self.config?)
    }

    /// The seconds since its delay ended.
    pub fn active_time(&self) -> f32 {
        self.age - self.config().map_or(0.0, |config| config.delay)
    }

    pub fn context<'h>(&self, host: &'h dyn FxHost) -> FxEvalContext<'h> {
        FxEvalContext {
            active_time: max(self.active_time(), 0.0),
            particle_age: 0.0,
            emission_time: 0.0,
            seed: self.seed,
            host: Some(host),
        }
    }

    pub fn particle_context<'h>(&self, p: &FxParticle, host: &'h dyn FxHost) -> FxEvalContext<'h> {
        FxEvalContext { particle_age: p.age, emission_time: p.emission_time, seed: p.seed, ..self.context(host) }
    }

    /// Everything but its children, of which it adds new ones to a list. False if it ends at once.
    pub fn update(&mut self, parent: &Parent, step: &mut Step, new_children: &mut Vec<Node>) -> bool {
        self.age += step.dt;
        let def = Arc::clone(&self.def);
        self.config = def.config_for(step.state);
        let config = self.config.and_then(|index| def.configs.get(index));
        if let Some(config) = config.filter(|_| self.config != self.base_config) {
            self.base_config = self.config;
            self.set_up(config, &*step.host);
        }
        if step.is_terminated() && self.fades_out(config, step) {
            return false;
        }

        // Without a duration of its own, it ends with its parent
        self.is_expired |= parent.is_expired && self.duration < 0.0;
        // Proxies and the root don't need a config, but a node whose configs aren't for this state does nothing
        let has_config = config.is_some() || def.configs.is_empty();
        let is_active = has_config && self.active_time() >= 0.0 && !self.is_expired;

        if let Some(config) = config.filter(|_| is_active) {
            self.accelerate(config, step);
        }
        let previous = self.world;
        let parent = self.parent_transform(config, &parent.world);
        self.world = multiply(&self.local_transform(config, &*step.host), &parent);
        let had_world = std::mem::replace(&mut self.has_world, true);
        if let Some(config) = config.filter(|_| had_world) {
            self.carry_particles(config, &previous, &*step.host);
        }

        self.update_proxy(is_active, step);
        let can_emit = is_active && !step.is_terminated() && !self.is_emitter_done;
        if let Some(config) = config.filter(|config| can_emit && config.emitter != FxEmitterKind::None) {
            if def.kind == FxNodeKind::NodeEmitter || def.kind == FxNodeKind::Basic && !config.appearances.is_empty() {
                self.emit(config, step, new_children);
            }
        }
        // After the emissions, so that a node with a duration of one frame emits something
        self.is_expired |= is_active && self.duration >= 0.0 && self.active_time() > self.duration;

        self.update_particles(config, step);
        self.update_gpu_systems(is_active && !step.is_terminated(), step);
        if !self.has_made_children {
            self.has_made_children = true;
            self.make_children(step, new_children);
        }
        true
    }

    /// What a config decides once for each node. The order in which the random numbers are drawn matters.
    fn set_up(&mut self, config: &FxConfigDef, host: &dyn FxHost) {
        let offset = config.offset + config.offset_variance * super::gpu_def::random_vector(&mut self.random);
        let rotation = config.rotation + config.rotation_variance * super::gpu_def::random_vector(&mut self.random);
        self.base_transform = translate(&from_rotation_zxy(rotation * RADIANS), offset);
        self.duration = scalar(&config.duration, &self.context(host), -1.0);
    }

    /// Whether a terminated effect's node is gone.
    fn fades_out(&mut self, config: Option<&FxConfigDef>, step: &Step) -> bool {
        let Some(config) = config else { return false };
        match config.termination {
            FxTerminationKind::Simulate => false,
            FxTerminationKind::Instant => true,
            FxTerminationKind::Fade => {
                let duration = scalar(&config.fade_duration, &self.context(&*step.host), 1.0);
                self.fade_alpha = if duration > 0.0 {
                    (1.0 - step.terminated_time.unwrap_or(0.0) / duration).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                self.fade_alpha <= 0.0
            }
        }
    }

    /// Its own movement along Z and Y, its spin and what the forces do to it.
    fn accelerate(&mut self, config: &FxConfigDef, step: &Step) {
        let dt = step.dt;
        let context = &self.context(&*step.host);
        let speed_z = || scalar(&config.node_speed_z, context, 0.0);
        match config.node_move {
            FxMoveKind::None => {}
            FxMoveKind::Speed => {
                self.velocity_z = speed_z() * scalar(&config.node_speed_multiplier_z, context, 1.0);
            }
            FxMoveKind::Acceleration => {
                if !std::mem::replace(&mut self.has_speed, true) {
                    self.velocity_z = speed_z();
                }
                let acceleration = scalar(&config.node_acceleration_z, context, 0.0)
                    * scalar(&config.node_acceleration_multiplier_z, context, 1.0);
                self.velocity_z += acceleration * dt;
            }
        }
        if config.node_move != FxMoveKind::None {
            self.velocity_y += scalar(&config.node_acceleration_y, context, 0.0) * dt;
            self.displacement += Vector3::new(0.0, self.velocity_y, self.velocity_z) * dt;
        }

        let [x, y, z] = [0, 1, 2].map(|i| {
            let axis = &config.node_spin[i];
            scalar(&axis.speed, context, 0.0) * scalar(&axis.multiplier, context, 1.0)
        });
        self.spin += Vector3::new(x, y, z) * dt;

        if config.node_force_move != FxMoveKind::None && !step.context.forces.is_empty() {
            let force = transform_normal(step.context.forces.at(self.world.translation()), &self.inverse());
            let factor =
                scalar(&config.node_force_value, context, 0.0) * scalar(&config.node_force_multiplier, context, 1.0);
            if config.node_force_move == FxMoveKind::Speed {
                self.displacement += force * factor * dt;
            } else {
                self.force_velocity += force * factor * dt;
                self.displacement += self.force_velocity * dt;
            }
        }
    }

    fn local_transform(&self, config: Option<&FxConfigDef>, host: &dyn FxHost) -> Matrix4x4 {
        let translation = config.and_then(|config| config.node_translation.as_ref());
        let translation = translation.map_or(Vector3::ZERO, |value| value.vector3(&self.context(host)));
        let local = translate(&from_rotation_zxy(self.spin * RADIANS), self.displacement + translation);
        multiply(&multiply(&local, &self.base_transform), &self.spawn_frame)
    }

    fn parent_transform(&mut self, config: Option<&FxConfigDef>, parent: &Matrix4x4) -> Matrix4x4 {
        match config.map_or(1, |config| config.attachment) {
            0 => *self.first_parent.get_or_insert(*parent),
            3 | 4 => Matrix4x4::from_translation(parent.translation()),
            _ => *parent,
        }
    }

    fn update_proxy(&mut self, is_active: bool, step: &mut Step) {
        if self.def.kind == FxNodeKind::Proxy && is_active && self.proxy.is_none() && !self.start_proxy(step) {
            return;
        }
        let Some(proxy) = &mut self.proxy else { return };
        proxy.set_world(self.world);
        if step.is_terminated() || self.is_expired {
            proxy.terminate();
        }
        proxy.update(step.dt, step.context, step.host);
    }

    /// False if there is nothing to start now.
    fn start_proxy(&mut self, step: &mut Step) -> bool {
        if step.is_terminated() {
            self.is_expired = true;
            return false;
        }
        if step.depth >= step.context.max_proxy_depth {
            step.context.counts.proxy_depth_hits += 1;
            return false;
        }
        let def = match &self.def.proxy {
            Some(FxProxyTarget::Inline(def)) => Some(Arc::clone(def)),
            Some(FxProxyTarget::Effect(id)) if *id >= 0 => step.host.effect(*id),
            _ => None,
        };
        let Some(def) = def else {
            step.context.counts.missing_proxies += 1;
            self.is_expired = true;
            return false;
        };
        let seed = self.random.next_u32();
        self.proxy = Some(Box::new(FxEffectInstance::start(def, seed, step.depth + 1, step.context)));
        true
    }

    /// Those of the current config emit. The particles of others live on.
    fn update_gpu_systems(&mut self, emits: bool, step: &Step) {
        let def = Arc::clone(&self.def);
        if let Some((config, def)) = self.config.and_then(|index| Some((index, def.configs.get(index)?))) {
            for (appearance, content) in def.appearances.iter().enumerate() {
                let FxAppearance::GpuParticles(def) = &content.content else { continue };
                if !self.gpu_systems.iter().any(|s| s.config == config && s.appearance == appearance) {
                    let count = self.gpu_systems.len() as u32;
                    let seed = self.seed ^ count.wrapping_mul(0x9E37_79B1).wrapping_add(0x7F4A_7C15);
                    let system = FxGpuSystem::new(Arc::clone(def), seed);
                    self.gpu_systems.push(GpuSystem { config, appearance, system });
                }
            }
        }

        let context = self.context(&*step.host);
        let emits = emits && !self.is_expired;
        for GpuSystem { config, system, .. } in &mut self.gpu_systems {
            system.update(step.dt, &self.world, emits && self.config == Some(*config), &context);
        }
    }

    /// Nodes other than emitters have one of each child.
    fn make_children(&mut self, step: &mut Step, new_children: &mut Vec<Node>) {
        if self.def.kind == FxNodeKind::NodeEmitter {
            return;
        }
        for def in &self.def.children {
            if step.context.counts.nodes >= step.context.max_nodes {
                step.context.counts.node_cap_hits += 1;
                break;
            }
            new_children.push(Self::new(def, self.random.next_u32(), step.context));
        }
    }

    /// The child for the distance from the camera. Each starts to be shown at its threshold, but the first is also
    /// shown when nearer.
    pub fn level_at(&self, camera: Vector3) -> usize {
        let Some(thresholds) = self.config().and_then(|config| config.lod_thresholds) else { return 0 };
        let distance = camera.distance(self.world.translation());
        let count = thresholds.len().min(self.children.len());
        let next = thresholds.iter().take(count).skip(1).position(|&threshold| distance < threshold as f32);
        next.unwrap_or(count.saturating_sub(1))
    }

    /// Whether it does nothing more once what it made is gone.
    pub fn has_ended(&self, is_terminated: bool) -> bool {
        // An emitter that emits once doesn't end its node
        let emitter = self.config().map(|config| config.emitter);
        let ends = matches!(emitter, Some(FxEmitterKind::Periodic | FxEmitterKind::EqualDistance));
        self.is_expired || is_terminated || self.is_emitter_done && ends
    }

    /// Whether it has particles or an effect that is running.
    pub fn is_busy(&self) -> bool {
        !self.particles.is_empty()
            || self.gpu_systems.iter().any(|gpu| !gpu.system.particles().is_empty())
            || self.proxy.as_ref().is_some_and(|proxy| !proxy.is_finished())
    }

    /// What takes the world to the node's space. Vectors keep their length, as nodes aren't scaled.
    pub fn inverse(&self) -> Matrix4x4 {
        self.world.invert().unwrap_or(Matrix4x4::IDENTITY)
    }

    pub fn direction_to_local(&self, direction: Vector3) -> Vector3 {
        normalize_or_z(transform_normal(direction, &self.inverse()))
    }
}
