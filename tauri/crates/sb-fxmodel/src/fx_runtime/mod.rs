//! The simulation that previews effects.
//!
//! [`FxEffectDef`] is what an effect does, reduced from its file. [`FxEffectInstance`] is one that runs: it makes nodes
//! and particles in steps, always the same ones for the same seed. The appearances of a config say what each of its
//! particles looks like at the moment.

mod billboard;
mod context;
mod definition;
mod effect;
mod emit;
mod flare;
mod forces;
mod from_fxr;
mod gpu_def;
mod gpu_system;
mod light;
mod model;
mod node;
mod particle;
mod random;
mod read;
mod states;
mod trail;
mod value;
mod view;

pub use crate::numerics::{Matrix4x4, Vector2, Vector3, Vector4};
pub use billboard::{FxBillboardDef, FxBillboardInstance, FxBillboardKind, FxBillboardLayer, FxViewDistances};
pub use context::{FxCounts, FxHost, FxRuntimeContext};
pub use definition::*;
pub use effect::FxEffectInstance;
pub use flare::{FxLensFlareDef, FxLensFlareInstance, FxLensFlareLayer, FxLightShaftDef};
pub use forces::{noise, wander, FxForceDef, FxForceField, FxForceKind, FxForceShape, FxForceVolume};
pub use from_fxr::state_config_map;
pub use gpu_def::{FxGpuParticleDef, FxGpuRotation, FxGpuSize};
pub use gpu_system::{FxGpuParticle, FxGpuSystem};
pub use light::{FxLightDef, FxLightInstance, FxSpotCone};
pub use model::{FxModelDef, FxModelInstance, FxModelKind};
pub use particle::{FxParticle, FxTrailPoint};
pub use random::{hash, hash_signed, hash_unit, FxRandom};
pub use states::{FxComparison, FxCondition, FxStateExit, FxStateExits, FxStateLogic};
pub use trail::{across, FxLineDef, FxSegment, FxTracerDef};
pub use value::{FxArgument, FxEvalContext, FxValue, FxValueModifier};
pub use view::{FxNodeRef, FxParticleOutput};
