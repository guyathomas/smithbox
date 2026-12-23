//! What is known about the shaders of a game.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use super::blend::{BlendRecipe, BlendWeight, ColorAdjustRecipe};
use super::detail::DetailRecipe;
use super::fur::{FurMask, FurRecipe};
use super::laser::LaserRecipe;
use super::magma::MagmaRecipe;
use super::metallic::EmissiveMask;
use super::paint::PaintRecipe;
use super::sampler::TextureInput;
use super::slots::SlotRecipe;
use super::water::WaterRecipe;

/// The tables of one game, by the shader's name. Those that say "by permutation" are looked up with [`ShaderKeys`].
#[derive(Debug, Clone, Default)]
pub struct ShaderTable {
    pub shaders: HashMap<String, ShaderEntry>,
    /// Texture slot to UV group. Materials give the tiling of a group, not of a texture.
    pub texture_groups: HashMap<String, HashMap<i32, String>>,
    /// Texture slot to what the shader does to that texture. By permutation.
    pub texture_inputs: HashMap<String, HashMap<i32, TextureInput>>,
    /// By permutation.
    pub blends: HashMap<String, BlendRecipe>,
    /// By permutation.
    pub details: HashMap<String, DetailRecipe>,
    /// By permutation.
    pub magma: HashMap<String, MagmaRecipe>,
    pub water: HashMap<String, WaterRecipe>,
    pub fur: HashMap<String, FurRecipe>,
    /// By shader, or by the name of a material whose shader others share. From `<game>_ChrCustomize.json`.
    pub slots: HashMap<String, SlotRecipe>,
    /// Texture slot of a metallic map to the param added to its red before that is saturated, as `param:component`.
    /// Empty for none.
    pub metallic: HashMap<String, HashMap<i32, String>>,
    /// Texture slot to the UV set (`0` or `1`) the shader samples it with. Slots sampled with both are left out.
    pub uv_sets: HashMap<String, HashMap<i32, String>>,
    /// By permutation.
    pub emissive_masks: HashMap<String, EmissiveMask>,
    /// By the material's own permutation, or by the name alone.
    pub paint: HashMap<String, PaintRecipe>,
    pub laser: HashMap<String, LaserRecipe>,
}

/// The keys of one material in a table that is by permutation, in the order they are looked up in:
/// `<shader>@<permutation>`, `<shader>@0` and the shader's name alone.
pub struct ShaderKeys(pub(super) [String; 3]);

impl ShaderKeys {
    /// `permutation` is the material's static switch, its `GXFT_SATStaticSwitch`, or 0.
    pub fn new(shader: &str, permutation: i32) -> Self {
        Self([format!("{shader}@{permutation}"), format!("{shader}@0"), shader.to_owned()])
    }

    /// The entry of the first key that has one.
    pub fn find<'a, T>(&self, table: &'a HashMap<String, T>) -> Option<&'a T> {
        self.0.iter().find_map(|key| table.get(key))
    }
}

/// How a shader moves its vertices, and where its blend weight comes from.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct ShaderEntry {
    pub deformer: Deformer,
    pub blend_weight: BlendWeight,
    /// Role (`Amplitude`) to param.
    pub params: HashMap<String, String>,
    /// Role (`VatPosition`) to texture slot.
    pub textures: HashMap<String, i32>,
}

/// How a material moves its vertices. The numbers are what the shader takes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Deformer {
    #[default]
    None = 0,
    /// Plays a baked vertex animation texture, one column per vertex and one row per frame.
    Vat = 1,
    /// Offsets vertices along a direction by a smoothed triangle wave.
    Sway = 2,
    /// Bends vertices over in the direction of the wind, by a strength stored per vertex.
    WindBend = 3,
    /// Rotates vertices around a pivot stored per vertex, towards the wind.
    WindPivot = 4,
    /// As `Vat`, with the column one TEXCOORD earlier and no strength per vertex.
    VatLoop = 5,
    /// Rotates vertices back and forth around a pivot stored per vertex.
    Swing = 6,
    /// Flaps by a vertex animation while flying around an ellipse.
    Birds = 7,
    /// Leans around a pivot stored per vertex, and moves by a wave with its phase from a noise texture.
    DirectionalWave = 8,
    /// A cutscene's baked vertex animation (the `[VA_Frame]` shaders). The cutscene sets the textures and the frame;
    /// without them the model keeps its bind pose.
    VatFrame = 9,
    /// The swell of AC6's laser blades: out along the normal by TEXCOORD4, more where a scrolling noise texture is bright.
    Laser = 10,
}

impl ShaderTable {
    /// Adds generated recipes for the shaders that have none. The checked-in ones win: the generator reproduces most of
    /// them, not all.
    pub(super) fn merge_blends(&mut self, generated: HashMap<String, BlendRecipe>) {
        for (key, recipe) in generated {
            self.blends.entry(key).or_insert(recipe);
        }
    }

    /// Adds overlays where [`details`](Self::details) has none, or has no albedo or normal for one.
    pub(super) fn merge_overlays(&mut self, overlays: HashMap<String, DetailRecipe>) {
        for (key, overlay) in overlays {
            let Some(detail) = self.details.get_mut(&key) else {
                self.details.insert(key, overlay);
                continue;
            };
            if detail.albedo.is_none() && overlay.albedo.is_some() {
                detail.albedo = overlay.albedo;
                detail.albedo_blend = overlay.albedo_blend;
                detail.albedo_strength = overlay.albedo_strength;
            }
            if detail.normal.is_none() && overlay.normal.is_some() {
                detail.normal = overlay.normal;
                detail.normal_strength = overlay.normal_strength;
            }
        }
    }

    /// Adds the color adjust to the blend recipes of the same key, by albedo slot. They keep their own weights.
    pub(super) fn merge_color_adjust(&mut self, adjusts: HashMap<String, ColorAdjustRecipe>) {
        for (key, adjust) in adjusts {
            let Some(recipe) = self.blends.get_mut(&key) else {
                continue;
            };
            if let Some(bottom) = adjust.layers.get(&recipe.albedo) {
                recipe.albedo_color_adjust.clone_from(&bottom.color_adjust);
                recipe.albedo_color_adjust_if.clone_from(&bottom.color_adjust_if);
            }
            for layer in &mut recipe.layers {
                let Some(extra) = adjust.layers.get(&layer.albedo) else {
                    continue;
                };
                layer.add_source.clone_from(&extra.add_source);
                layer.scale_source.clone_from(&extra.scale_source);
                layer.scale_if.clone_from(&extra.scale_if);
                layer.hard_mix.clone_from(&extra.hard_mix);
                layer.color_adjust.clone_from(&extra.color_adjust);
                layer.color_adjust_if.clone_from(&extra.color_adjust_if);
            }
        }
    }

    /// Puts in the detail stacks. These replace the checked-in entry of their permutation: the bottom detail of a stack is
    /// not always the one that entry names, and the generator carries the normal strength over.
    pub(super) fn merge_detail_stacks(&mut self, stacks: HashMap<String, DetailRecipe>) {
        self.details.extend(stacks);
    }

    /// Adds the masked layers to the fur recipes.
    pub(super) fn merge_fur_masks(&mut self, masks: HashMap<String, FurMask>) {
        for (key, mask) in masks {
            if let Some(fur) = self.fur.get_mut(&key) {
                fur.masked = Some(mask.strands);
                fur.mask = Some(mask.mask);
            }
        }
    }
}
