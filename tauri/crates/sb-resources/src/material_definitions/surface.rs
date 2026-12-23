//! What kind of surface a material is, by the name of its shader.

use serde::Serialize;

use super::names::{self, ALBEDO};
use super::{blend_mode, MaterialDefinition, Sampler, Source};

/// Shaders that can't be translated, as they rely on the game's scene: the depth buffer, a water simulation and the time
/// of day. These stand in for them. The numbers are what the shader takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Surface {
    Standard = 0,
    /// Sky, clouds and flames: the texture as it is, with no lighting.
    Unlit = 1,
    /// A smooth surface with moving ripples, see [`ResolvedWater`](super::ResolvedWater).
    Water = 2,
    /// Cards of strands, cut out by a texture on top of the color of the character, see [`ResolvedFur`](super::ResolvedFur).
    Fur = 3,
    /// A surface covered by snow (or tar, mud, ash) where its vertex alpha says, see [`ResolvedSnow`](super::ResolvedSnow).
    Snow = 4,
    /// DS1R's see-through water, waved by a height, see [`ResolvedReflectWater`](super::ResolvedReflectWater).
    ReflectWater = 5,
    /// AC6's laser blades and energy effects, unlit and additive, see [`ResolvedLaser`](super::ResolvedLaser).
    Laser = 6,
}

/// Sekiro's fog cards, whose only textures are density masks (`m99_CloudFog_3m`, a sheet of cloud banks the cards' UVs pick
/// from, and `m99_LowCloud_3m`): the slot of the mask that gives their shape. `M[LandScape]_Fog` has an albedo of its own
/// and isn't one.
fn fog_card_mask(shader: &str) -> Option<i32> {
    match shader {
        "M[LandScape]_CloudFog" => Some(7),
        "M[LandScape]_GroundFog" => Some(0),
        _ => None,
    }
}

impl MaterialDefinition {
    /// Whether a sampler has a texture. An MTD's have no paths, as the FLVER gives them, so each of its is taken to have
    /// one.
    pub(super) fn has_texture(&self, sampler: &Sampler) -> bool {
        !sampler.path.is_empty() || self.source == Source::Mtd
    }

    pub(super) fn resolve_surface(&mut self) {
        if self.resolve_fog_card() {
            return;
        }
        let flame = names::is_flame(&self.shader_name);
        let water = !flame && !names::is_sky(&self.shader_name);
        if water && !names::is_water(&self.shader_name) {
            return;
        }
        self.surface = if water { Surface::Water } else { Surface::Unlit };
        if flame {
            self.blend_mode = blend_mode::ADD;
            self.disable_depth_write = true;
        }

        // The texture that moves is the one that matters. These shaders don't name their textures reliably
        let used = |s: &&Sampler| if water { self.has_texture(s) } else { !s.path.is_empty() };
        let named = |s: &&Sampler| if water { names::is_normal_role(&s.role) } else { s.role == ALBEDO };
        let textures = || self.samplers.iter().filter(used);
        let sampler = textures()
            .find(named)
            .or_else(|| textures().find(|sampler| sampler.scroll != [0.0; 2]))
            .or_else(|| textures().next());
        self.surface_type = sampler.map(|sampler| sampler.r#type.clone());
    }

    /// A fog card is drawn unlit with the mask in the albedo slot, tinted by the material's first color (the pale pink of
    /// CloudFog, the pale cyan of GroundFog) on top of `g_DiffuseMapColor`.
    fn resolve_fog_card(&mut self) -> bool {
        let Some(slot) = fog_card_mask(&self.shader_name) else {
            return false;
        };
        let Some(mask) = self.samplers.iter().find(|s| s.slot == slot && self.has_texture(s)) else {
            return false;
        };
        self.surface = Surface::Unlit;
        self.surface_type = Some(mask.r#type.clone());
        self.mask_alpha = true;
        if let Some([r, g, b, ..]) = self.params.get("snp_0_color_0") {
            let [red, green, blue] = self.diffuse_color;
            self.diffuse_color = [red * r, green * g, blue * b];
        }
        true
    }
}
