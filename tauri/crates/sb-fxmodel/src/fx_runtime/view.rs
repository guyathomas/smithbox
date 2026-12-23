//! What a running effect shows of itself.

use super::node::Node;
use super::value::{scalar, vector4};
use super::{
    FxAppearanceDef, FxConfigDef, FxEffectDef, FxEffectInstance, FxEvalContext, FxGpuSystem, FxHost, FxNodeDef,
    FxParticle, FxValue,
};
use crate::fx_model::ItemId;
use crate::numerics::{clamp01, normalize_or_z, transform_normal};
use sb_io::numerics::Matrix4x4;
use sb_io::{Vector3, Vector4};
use std::sync::Arc;

/// A node of a running effect.
#[derive(Clone, Copy)]
pub struct FxNodeRef<'a> {
    effect: &'a FxEffectInstance,
    index: usize,
    node: &'a Node,
}

/// A particle of a node, and where it is in the world. What the appearances evaluate.
#[derive(Clone, Copy)]
pub struct FxParticleOutput<'a> {
    pub node: FxNodeRef<'a>,
    pub particle: &'a FxParticle,
    pub position: Vector3,
}

/// Whether they are the same node of the same effect.
impl PartialEq for FxNodeRef<'_> {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self.node, other.node)
    }
}

impl Eq for FxNodeRef<'_> {}

impl std::hash::Hash for FxNodeRef<'_> {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        std::ptr::hash(self.node, state);
    }
}

impl<'a> FxNodeRef<'a> {
    pub(super) fn new(effect: &'a FxEffectInstance, index: usize) -> Self {
        Self { effect, index, node: effect.node(index) }
    }

    /// The effect that it is a node of, which for those below a proxy is the one that the proxy started.
    pub fn effect(&self) -> &'a FxEffectInstance {
        self.effect
    }

    pub fn def(&self) -> &'a Arc<FxNodeDef> {
        &self.node.def
    }

    /// What its random values depend on.
    pub fn seed(&self) -> u32 {
        self.node.seed
    }

    /// The config of the current state.
    pub fn config(&self) -> Option<&'a FxConfigDef> {
        self.node.config()
    }

    pub fn world(&self) -> &'a Matrix4x4 {
        &self.node.world
    }

    /// The seconds since it was made.
    pub fn age(&self) -> f32 {
        self.node.age
    }

    /// The seconds since its delay ended. Negative before that.
    pub fn active_time(&self) -> f32 {
        self.node.active_time()
    }

    /// Whether its duration is over, so that it only waits for what is left of it.
    pub fn is_expired(&self) -> bool {
        self.node.is_expired
    }

    /// Whether nothing is left of it. Nodes that weren't emitted stay when they are dead.
    pub fn is_dead(&self) -> bool {
        self.node.is_dead
    }

    /// Its opacity, which falls when it fades out.
    pub fn fade_alpha(&self) -> f32 {
        self.node.fade_alpha
    }

    pub fn particles(&self) -> &'a [FxParticle] {
        &self.node.particles
    }

    /// Its particles with their positions in the world.
    pub fn particle_outputs(self) -> impl Iterator<Item = FxParticleOutput<'a>> {
        let node = self.node;
        node.particles.iter().map(move |particle| FxParticleOutput {
            node: self,
            particle,
            position: node.world_position(particle),
        })
    }

    /// Its GPU particle systems, with the appearances they are from.
    pub fn gpu_systems(&self) -> impl Iterator<Item = (&'a FxAppearanceDef, &'a FxGpuSystem)> {
        let node = self.node;
        node.gpu_systems.iter().filter_map(move |gpu| {
            let config = node.def.configs.get(gpu.config)?;
            Some((config.appearances.get(gpu.appearance)?, &gpu.system))
        })
    }

    /// Whether the children that it always has were made, which its first update does.
    pub fn has_made_children(&self) -> bool {
        self.node.has_made_children
    }

    pub fn children(&self) -> impl DoubleEndedIterator<Item = FxNodeRef<'a>> {
        let effect = self.effect;
        self.node.children.iter().map(move |&index| FxNodeRef::new(effect, index))
    }

    /// The effect that it started, if it is a proxy.
    pub fn proxy(&self) -> Option<&'a FxEffectInstance> {
        self.node.proxy.as_deref()
    }

    /// It and all nodes below it, with those of the effects that proxies started. A node comes before those below it.
    pub fn descendants(self) -> impl Iterator<Item = FxNodeRef<'a>> {
        let mut open = vec![self];
        std::iter::from_fn(move || {
            let node = open.pop()?;
            open.extend(node.proxy().map(FxEffectInstance::root));
            open.extend(node.children().rev());
            Some(node)
        })
    }

    /// Like [`Self::descendants`], without hidden nodes and levels of detail that aren't shown, and all below them.
    pub fn visible_descendants(
        self,
        is_hidden: impl Fn(&FxEffectDef, ItemId) -> bool + 'a,
    ) -> impl Iterator<Item = FxNodeRef<'a>> {
        let mut open = vec![self];
        std::iter::from_fn(move || loop {
            let node = open.pop()?;
            if node.def().source.is_some_and(|source| is_hidden(node.effect.def(), source)) {
                continue;
            }
            open.extend(node.proxy().map(FxEffectInstance::root));
            let children = node.children().enumerate();
            let shown = children.filter(|(place, _)| node.effect.is_shown(node.index, *place));
            let first = open.len();
            open.extend(shown.map(|(_, child)| child));
            open[first..].reverse();
            return Some(node);
        })
    }
}

impl<'a> FxParticleOutput<'a> {
    /// What the values of its config and appearances depend on.
    pub fn context<'h>(&self, host: &'h dyn FxHost) -> FxEvalContext<'h> {
        self.node.node.particle_context(self.particle, host)
    }

    /// The direction it moves in, or was emitted in if it doesn't move.
    pub(super) fn travel(&self) -> Vector3 {
        let p = self.particle;
        let mut direction = p.velocity + p.gravity_velocity;
        if direction.length_squared() < 1e-10 {
            direction = p.direction;
        }
        if p.is_attached {
            direction = transform_normal(direction, self.node.world());
        }
        normalize_or_z(direction)
    }

    /// The colours of an appearance and the particle multiplied, and those of RGB and alpha.
    pub(super) fn color(
        &self,
        context: &FxEvalContext,
        [first, second]: [&Option<FxValue>; 2],
        third: Vector4,
        (rgb, alpha): (&Option<FxValue>, &Option<FxValue>),
    ) -> Vector4 {
        let own = self.node.config().map_or(Vector4::ONE, |config| vector4(&config.particle_color, context));
        let color = clamp01(vector4(first, context)) * clamp01(vector4(second, context)) * third * own;
        let rgb = scalar(rgb, context, 1.0);
        let alpha = scalar(alpha, context, 1.0);
        Vector4::new(color.x * rgb, color.y * rgb, color.z * rgb, color.w * alpha * self.node.fade_alpha())
    }
}
