use super::{FxEffectDef, FxForceField};
use sb_io::numerics::Matrix4x4;
use sb_io::Vector3;
use std::sync::Arc;

/// What a running effect asks of the application. `()` has nothing to offer.
///
/// An update can be repeated from the start to go back in time, so the answers should only depend on the arguments.
pub trait FxHost {
    /// The definition of another effect, which a proxy starts. None if there is no such effect.
    fn effect(&mut self, id: i32) -> Option<Arc<FxEffectDef>> {
        let _ = id;
        None
    }

    /// An external value: 0 is Terminate, 1 the precipitation, 2 the time of day and so on.
    fn external(&self, id: i32) -> f32 {
        let _ = id;
        0.0
    }

    /// Where the whole effect is at a time, as it moves with what it is attached to. None leaves it where it is.
    fn motion(&self, time: f32) -> Option<Matrix4x4> {
        let _ = time;
        None
    }
}

impl FxHost for () {}

/// What an effect shares with those that its proxies start: limits, what counts towards them, and the surroundings.
///
/// Each effect that is played needs its own.
#[derive(Debug, Clone)]
pub struct FxRuntimeContext {
    /// Decides which level of detail is shown.
    pub camera_position: Vector3,
    pub forces: FxForceField,

    pub max_particles: usize,
    pub max_nodes: usize,
    /// How many effects can be inside each other. An update needs some stack for each.
    pub max_proxy_depth: usize,
    /// How often an emitter can emit in one update.
    pub max_emissions_per_update: u32,
    /// How many forces act at a time. Each particle that has a force makes one, and each can reach all others.
    pub max_forces: usize,

    pub counts: FxCounts,

    /// How many more nodes can be tried in this update while there are too many.
    pub(super) node_tries: u32,
}

/// Over the whole effect, with those that its proxies started.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FxCounts {
    /// Without those of GPU particle systems.
    pub particles: usize,
    pub nodes: usize,
    /// How many particles and nodes weren't made because of a limit.
    pub particle_cap_hits: u64,
    pub node_cap_hits: u64,
    /// How many forces were left out because of the limit, added up over the updates.
    pub force_cap_hits: u64,
    /// How many proxies didn't find their effect.
    pub missing_proxies: u64,
    /// How often a proxy was too deep to start its effect. It tries again in each update.
    pub proxy_depth_hits: u64,
}

/// Each try draws random numbers, which C# does without an end for a node with a damaged number of emissions.
pub(super) const MAX_NODE_TRIES: u32 = 100_000;

impl Default for FxRuntimeContext {
    fn default() -> Self {
        Self {
            camera_position: Vector3::ZERO,
            forces: FxForceField::default(),
            max_particles: 20_000,
            max_nodes: 4_000,
            max_proxy_depth: 6,
            max_emissions_per_update: 256,
            max_forces: 256,
            counts: FxCounts::default(),
            node_tries: MAX_NODE_TRIES,
        }
    }
}
