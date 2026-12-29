//! What an MTD or MATBIN means to the renderer. Package `renderer-material-definitions`
//! (tauri/docs/formats/renderer-material-definitions.md).
//!
//! A shader's params have numbers instead of names (`snp_0_float_3`), so what they do is in tables made from the
//! games' compiled shaders: [`shader_table`]. [`MaterialDefinition`] is one material with its table looked up, and
//! [`route`] says where each of its textures goes.
//!
//! The C# names begin with `Material`: `BlendRecipe` is `MaterialBlendRecipe`, `ResolvedBlend` is
//! `MaterialResolvedBlend`. A `...Recipe` is about a shader and comes from a table, a `Resolved...` has the values of one
//! material filled in. Each file has both, with the rule that makes one into the other.

mod binding;
mod blend;
mod clock;
mod definition;
mod detail;
mod fur;
mod laser;
mod loading;
mod magma;
mod mask_blend;
mod metallic;
mod metaparam;
mod names;
mod paint;
mod preview;
mod sampler;
mod slots;
mod snow;
mod surface;
mod table;
mod values;
mod water;

pub use binding::{choose_metallic, has_known_blend, route, TextureRoute, TextureUse, MAX_LAYERS};
pub use blend::{BlendLayer, BlendRecipe, BlendRecipeLayer, BlendWeight, ColorAdjustRecipe, ResolvedBlend};
pub use clock::{MaterialClock, MaterialFeatures};
pub use definition::{blend_mode, Blending, MaterialDefinition, Source};
pub use detail::{DetailRecipe, DetailStackLayer, ResolvedDetail, ResolvedDetailLayer};
pub use fur::{FurMask, FurRecipe, ResolvedFur};
pub use laser::{LaserRecipe, ResolvedLaser};
pub use loading::shader_table;
pub use magma::{MagmaRecipe, ResolvedMagma};
pub use mask_blend::ResolvedMaskBlend;
pub use metallic::EmissiveMask;
pub use metaparam::read_texture_groups;
pub use names::{file_stem as shader_name, short_param, texture_slot};
pub use paint::{PaintCamo, PaintLayer, PaintRecipe, PaintWeight, ResolvedPaint};
pub use preview::MaterialPreview;
pub use sampler::{Sampler, TextureInput};
pub use slots::{
    BurnRecipe, Customize, DecalRecipe, MakeupLayerRecipe, MakeupRecipe, ResolvedBurn, ResolvedDecal, ResolvedMakeup,
    ResolvedSlots, SlotRecipe,
};
pub use snow::{ResolvedReflectWater, ResolvedSnow};
pub use surface::Surface;
pub use table::{Deformer, ShaderEntry, ShaderKeys, ShaderTable};
pub use values::Params;
pub use water::{ResolvedWater, WaterLayer, WaterRecipe};

/// The definitions of an open project, provided by the Material Editor. A resource worker can ask for
/// a short name without knowing how the editor stores unsaved changes.
pub trait Definitions: Send + Sync {
    fn find(&self, project: &sb_contract::Project, name: &str) -> Option<MaterialDefinition>;

    /// Parts can hide meshes whose materials are undefined once the game binders are available.
    fn available(&self, _project: &sb_contract::Project) -> bool {
        false
    }
}
