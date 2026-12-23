//! Fur: cards of strands over the color of the character.

use serde::{Deserialize, Serialize};

use super::names::{ALBEDO, NORMAL};
use super::values::at_most_one;
use super::{BlendWeight, MaterialDefinition, Sampler, ShaderTable, Surface};

/// Which textures a fur shader reads through which UV set. A pixel is cut out by
/// `cut.a * vertex alpha + (dither - 0.5) * the second alpha reference < the first alpha reference`, and the strands
/// multiply the color underneath them by `cut.rgb * 4.55`. The numbers are slots.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct FurRecipe {
    /// The strands.
    pub cut: i32,
    /// The strands use the third UV set, which most meshes don't have, rather than the first.
    pub third_uv: bool,
    pub first_uv_slots: Vec<i32>,
    pub third_uv_slots: Vec<i32>,
    /// The base is read through the second UV set, from `second_uv_slots`, and the strands through the first, whose normal
    /// is then in `first_uv_slots`. DS3's `Fur_FDP`: the strands (slot 1) and their normal (3) on TEXCOORD0.xy, the body's
    /// albedo (2) on TEXCOORD0.zw.
    pub base_second_uv: bool,
    pub second_uv_slots: Vec<i32>,
    /// From [`FurMask`].
    pub masked: Option<i32>,
    pub mask: Option<i32>,
}

/// A further layer of fur, shown where a mask's red says: the color is multiplied by
/// `4.55 * lerp(0.2196, strands.r, mask.r)`, which is 1 where the mask is 0. These aren't the strands of
/// [`FurRecipe::cut`]. The numbers are slots.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct FurMask {
    /// The masked texture, of which the red is used.
    pub strands: i32,
    pub mask: i32,
}

/// A [`FurRecipe`] with the textures of one material.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct ResolvedFur {
    /// The color underneath the strands. Without one the strands are the color.
    pub base_type: Option<String>,
    pub strand_type: String,
    pub base_normal_type: Option<String>,
    pub strand_normal_type: Option<String>,
    /// The masked layer's texture, and the mask of where it shows.
    pub masked_type: Option<String>,
    pub mask_type: Option<String>,
    pub third_uv: bool,
    pub base_second_uv: bool,
    /// How far the dither can move a pixel past the alpha reference, from 0 to 1.
    pub dither_width: f32,
    /// What multiplies the strands.
    pub color: [f32; 3],
}

impl MaterialDefinition {
    /// A material stays as it was if it doesn't give the strands a texture. Fur has no overlay or blended layers: these
    /// shaders only look like they do from their textures.
    pub(super) fn resolve_fur(&mut self, table: &ShaderTable) {
        if self.surface != Surface::Standard {
            return;
        }
        let Some(recipe) = table.fur.get(&self.shader_name) else {
            return;
        };
        // A MATBIN gives the paths, so an empty one is a slot the material doesn't use. An MTD gives none, as its paths are
        // all in the FLVER (DS3's C[Fur]), so all its slots are taken as used
        let all_in_flver = self.samplers.iter().all(|sampler| sampler.path.is_empty());
        let used = |sampler: &Sampler| all_in_flver || !sampler.path.is_empty();
        let Some(strand) = self.samplers.iter().position(|s| s.slot == recipe.cut && used(s)) else {
            return;
        };
        let in_slots = |slots: &[i32], role: &str| {
            slots.iter().find_map(|slot| {
                let mut samplers = self.samplers.iter().enumerate();
                samplers.find(|(i, s)| s.slot == *slot && s.role == role && used(s) && *i != strand).map(|(_, s)| s)
            })
        };
        let base_slots = if recipe.base_second_uv { &recipe.second_uv_slots } else { &recipe.first_uv_slots };
        let base = in_slots(base_slots, ALBEDO);
        // On the third UV set, or on the first where the base has moved to the second
        let strand_normal = if recipe.third_uv {
            in_slots(&recipe.third_uv_slots, NORMAL)
        } else if recipe.base_second_uv {
            in_slots(&recipe.first_uv_slots, NORMAL)
        } else {
            None
        };
        let type_of = |sampler: Option<&Sampler>| sampler.map(|sampler| sampler.r#type.clone());
        let strand = &self.samplers[strand];
        let color = strand.color.or_else(|| base?.color).unwrap_or([1.0; 3]);
        let [_, dither] = self.params.vector(Some("g_AlphaRef")).unwrap_or([0.0; 2]);

        self.fur = Some(ResolvedFur {
            base_type: type_of(base),
            strand_type: strand.r#type.clone(),
            base_normal_type: type_of(in_slots(base_slots, NORMAL)),
            strand_normal_type: type_of(strand_normal),
            masked_type: self.type_in(recipe.masked),
            mask_type: self.type_in(recipe.mask),
            third_uv: recipe.third_uv,
            base_second_uv: recipe.base_second_uv,
            dither_width: dither / 255.0,
            color: color.map(at_most_one),
        });
        self.surface = Surface::Fur;
        self.detail = None;
        self.blend = None;
        self.blend_layers.clear();
        self.blend_layer_count = 1;
        self.blend_weight = BlendWeight::Unknown;
    }
}
