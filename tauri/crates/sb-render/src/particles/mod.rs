//! The particles of an effect. Each batch is one draw of any number of them that look the same.
//!
//! ```ignore
//! let quad = Quad::new(&resources)?;
//! let sparks = Billboards::new(&meshes, quad, BillboardMaterial { texture, ..Default::default() });
//! // For each frame, the farthest first
//! sparks.set(sprites.iter().map(Billboard::from).collect(), bounds);
//! ```
//!
//! - [`Billboards`]: flat ones, made of [`Sprite`]s, the [`Segment`]s of trails and lines, or the [`Flare`]s of a lens. The [`Facing`] of
//!   the material says which.
//! - [`ModelParticles`]: a mesh of a model at many places.
//!
//! The simulation is somewhere else, in `sb-fxmodel`. None of these can be clicked, so a click goes through them.
//!
//! See `docs/formats/renderer-fx.md`.

mod batch;
mod billboards;
mod models;
#[cfg(test)]
mod parity_tests;

use wgpu::{BlendComponent, BlendFactor, BlendOperation, BlendState};

use crate::gpu_core::ShaderFile;

pub use batch::{ParticleShape, Particles};
pub use billboards::{
    Billboard, BillboardEffect, BillboardMaterial, Billboards, Distortion, EffectStrength, Facing, Flare, LayerOpacity,
    Quad, Reflection, Segment, SegmentEnd, Sprite, TextureLayer,
};
pub use models::{ModelMaterial, ModelParticle, ModelParticles, ModelShape};

/// The shader files of this package, for [`SceneResources::new`](crate::scene_core::SceneResources::new). They need those of
/// [`scene_pipeline`](crate::scene_pipeline) and [`basic_shaders`](crate::basic_shaders).
pub const SHADERS: &[ShaderFile] = &[
    ("ParticleSheet.wgsl", include_str!("shaders/ParticleSheet.wgsl")),
    ("FxBillboard.wgsl", include_str!("shaders/FxBillboard.wgsl")),
    ("FxModel.wgsl", include_str!("shaders/FxModel.wgsl")),
];

/// How a particle goes over what is behind it
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ParticleBlend {
    /// Covers it, whatever its opacity
    Replace,
    #[default]
    Alpha,
    Multiply,
    Add,
    Subtract,
}

impl ParticleBlend {
    /// Of a number of the files. 0 and 7 look like added ones, and 6 as 2 does, as for all others.
    pub fn from_file(mode: i32) -> Self {
        match mode {
            1 => Self::Replace,
            3 => Self::Multiply,
            5 => Self::Subtract,
            0 | 4 | 7 => Self::Add,
            _ => Self::Alpha,
        }
    }

    /// What the target has in its alpha stays
    fn state(self) -> Option<BlendState> {
        use BlendFactor::{Dst, One, OneMinusSrcAlpha, SrcAlpha, Zero};
        let (src_factor, dst_factor, operation) = match self {
            Self::Replace => return None,
            Self::Alpha => (SrcAlpha, OneMinusSrcAlpha, BlendOperation::Add),
            Self::Multiply => (Dst, Zero, BlendOperation::Add),
            Self::Add => (SrcAlpha, One, BlendOperation::Add),
            Self::Subtract => (SrcAlpha, One, BlendOperation::ReverseSubtract),
        };
        Some(BlendState {
            color: BlendComponent { src_factor, dst_factor, operation },
            alpha: BlendComponent { src_factor: Zero, dst_factor: One, operation: BlendOperation::Add },
        })
    }
}
