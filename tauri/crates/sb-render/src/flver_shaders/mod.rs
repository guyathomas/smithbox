//! The shader that draws models with their materials: `FlverShader.wgsl`.
//!
//! [`FlverShader::key`] gives the variant for a [`FlverMaterial`](crate::flver_materials::FlverMaterial), with
//! [`SELECTED`](crate::basic_shaders::SELECTED) and the other looks of [`basic_shaders`](crate::basic_shaders) added as for
//! those. The rest comes from the constants of the material, [`NORMAL_W_BONE`](crate::basic_shaders::NORMAL_W_BONE) and
//! [`LINEAR_OUTPUT`](crate::scene_pipeline::LINEAR_OUTPUT).
//!
//! | Entry points | For |
//! |---|---|
//! | `vs_main`, `fs_main` | the scene. It gives all five of the [`SCENE_FORMATS`](crate::scene_pipeline::SCENE_FORMATS). |
//! | `vs_main`, `fs_pick` | clicks |
//! | `vs_main`, `fs_depth` | passes that only take the depth. Without a limit for the opacity they need no fragment shader. |
//! | `vs_outline`, `fs_outline` | the outline of a mesh whose material moves its vertices, with the front faces culled. Others have that of `SimpleFlver`. |
//!
//! | File | |
//! |---|---|
//! | `FlverVertex`, `FlverDeform`, `FlverVaryings` | the vertices, and how a material moves them |
//! | `FlverRecord`, `FlverMaterial` | the record of a material, its constants and textures |
//! | `FlverLayers` | how much each layer shows |
//! | `FlverDetail`, `FlverCustomize`, `FlverPaint`, `FlverWater`, `FlverLaser` | what only some materials have |
//! | `FlverLight`, `FlverAmbient`, `FlverShadow`, `FlverFog` | the light |
//!
//! See `docs/formats/renderer-shaders-flver.md`.

use crate::flver_materials::FlverShader;
use crate::gpu_core::{ShaderFile, ShaderKey};

impl FlverShader {
    /// The shader and the defines that belong to it
    pub fn key(self) -> ShaderKey {
        let defines: &[&'static str] = match self {
            Self::Simple => return ShaderKey::new("SimpleFlver"),
            Self::Standard => &[],
            Self::Blend => &["LAYERS"],
            Self::BlendMask => &["LAYERS", "BLEND_MASK"],
            Self::BlendUv3 => &["LAYERS", "UV3"],
            Self::BlendMaskUv3 => &["LAYERS", "BLEND_MASK", "UV3"],
            Self::Deform => &["DEFORM"],
            Self::DeformBlend => &["LAYERS", "DEFORM"],
        };
        defines.iter().fold(ShaderKey::new("FlverShader"), |key, define| key.with(define))
    }
}

/// The shader files of this package, for [`SceneResources::new`](crate::scene_core::SceneResources::new). They need those of
/// [`scene_pipeline`](crate::scene_pipeline::SHADERS), [`basic_shaders`](crate::basic_shaders::SHADERS) and
/// [`lighting`](crate::lighting::SHADERS).
pub const SHADERS: &[ShaderFile] = &[
    ("FlverShader.wgsl", include_str!("shaders/FlverShader.wgsl")),
    ("FlverVaryings.wgsl", include_str!("shaders/FlverVaryings.wgsl")),
    ("FlverVertex.wgsl", include_str!("shaders/FlverVertex.wgsl")),
    ("FlverDeform.wgsl", include_str!("shaders/FlverDeform.wgsl")),
    ("FlverRecord.wgsl", include_str!("shaders/FlverRecord.wgsl")),
    ("FlverMaterial.wgsl", include_str!("shaders/FlverMaterial.wgsl")),
    ("FlverLayers.wgsl", include_str!("shaders/FlverLayers.wgsl")),
    ("FlverDetail.wgsl", include_str!("shaders/FlverDetail.wgsl")),
    ("FlverCustomize.wgsl", include_str!("shaders/FlverCustomize.wgsl")),
    ("FlverPaint.wgsl", include_str!("shaders/FlverPaint.wgsl")),
    ("FlverWater.wgsl", include_str!("shaders/FlverWater.wgsl")),
    ("FlverLaser.wgsl", include_str!("shaders/FlverLaser.wgsl")),
    ("FlverLight.wgsl", include_str!("shaders/FlverLight.wgsl")),
    ("FlverAmbient.wgsl", include_str!("shaders/FlverAmbient.wgsl")),
    ("FlverShadow.wgsl", include_str!("shaders/FlverShadow.wgsl")),
    ("FlverFog.wgsl", include_str!("shaders/FlverFog.wgsl")),
];
