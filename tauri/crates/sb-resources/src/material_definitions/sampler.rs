//! The textures of a material: what their names say, and the tiling, tint and movement of each.

use serde::{Deserialize, Serialize};

use super::names::{self, EMISSIVE, METALLIC};
use super::values::{parse_int, split_number};
use super::{MaterialDefinition, ShaderKeys, ShaderTable};

/// A texture a material has a place for.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct Sampler {
    /// The full name, which is what the materials of a FLVER refer to it by.
    pub r#type: String,
    /// What the texture is for: `AlbedoMap`, `NormalMap`, `BlendEdge`.
    pub role: String,
    /// The N of `Texture2D_N`, or -1 if the name has none.
    pub slot: i32,
    /// The number that ends the name, or -1.
    pub suffix: i32,
    /// Empty in most MTDs, as the FLVER gives the path.
    pub path: String,
    /// The scale stored with the sampler. 0, 0 leaves it to the UV group.
    pub scale: [f32; 2],
    /// The UV set the shader samples this texture with, or -1 if that isn't known.
    pub uv_set: i32,
    /// An MTD texture's UV number, from 1, or -1. A FLVER stores one UV set for each distinct number the textures of its
    /// MTD use, in ascending order, so a texture's set is the rank of its number.
    pub uv_number: i32,
    /// What UVs are multiplied by to sample this texture.
    pub tiling: [f32; 2],
    /// What multiplies the texture, if the shader tints it.
    pub color: Option<[f32; 3]>,
    /// How far the UVs move each second, before tiling.
    pub scroll: [f32; 2],
}

/// What a shader does to one of its textures. The scrolls are expressions.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct TextureInput {
    /// The color param that multiplies the texture.
    pub color: Option<String>,
    /// An expression that multiplies the color.
    pub factor: Option<String>,
    pub scroll_u: Option<String>,
    pub scroll_v: Option<String>,
}

impl Sampler {
    pub(super) fn new(r#type: &str, path: &str, scale: [f32; 2]) -> Self {
        let (slot, role) = names::texture_slot(r#type).unwrap_or((-1, r#type));
        let role = role.strip_prefix("GSBlendMap").unwrap_or(role).trim_start_matches('_');
        let (role, suffix) = split_number(role).unwrap_or((role, -1));
        Self {
            r#type: r#type.to_owned(),
            role: role.to_owned(),
            slot,
            suffix,
            path: path.to_owned(),
            scale,
            uv_set: -1,
            uv_number: -1,
            tiling: [1.0; 2],
            color: None,
            scroll: [0.0; 2],
        }
    }
}

impl MaterialDefinition {
    /// The sampler of a type, which is what a FLVER's texture names.
    pub fn sampler(&self, r#type: &str) -> Option<&Sampler> {
        self.samplers.iter().find(|sampler| sampler.r#type == r#type)
    }

    /// The type of the sampler in a slot, whether it has a file or not.
    pub(super) fn type_in(&self, slot: Option<i32>) -> Option<String> {
        self.samplers.iter().find(|sampler| Some(sampler.slot) == slot).map(|sampler| sampler.r#type.clone())
    }

    /// The type of the sampler in a slot that names a file.
    pub(super) fn type_with_file(&self, slot: Option<i32>) -> Option<String> {
        let mut samplers = self.samplers.iter();
        let sampler = samplers.find(|sampler| Some(sampler.slot) == slot && !sampler.path.is_empty());
        sampler.map(|sampler| sampler.r#type.clone())
    }

    /// A sampler's own scale wins if it has one. Otherwise it takes the scale of its UV group, as materials give the
    /// tiling of a group and not of a texture.
    pub(super) fn resolve_tiling(&mut self, table: &ShaderTable) {
        let groups = table.texture_groups.get(&self.shader_name);
        for sampler in &mut self.samplers {
            if sampler.scale != [0.0; 2] {
                sampler.tiling = sampler.scale;
            } else if let Some(group) = groups.and_then(|groups| groups.get(&sampler.slot)) {
                let scale = self.params.vector(Some(&format!("{group}_CommonUV-UVParam")));
                if let Some(scale @ [u, v]) = scale {
                    if u != 0.0 && v != 0.0 {
                        sampler.tiling = scale;
                    }
                }
            }
        }
    }

    /// The tint and movement of each texture. Permutations change which textures a shader tints, and only the common
    /// ones are in the table: on any other the first is used, where the main textures are treated the same.
    pub(super) fn resolve_texture_inputs(&mut self, table: &ShaderTable, keys: &ShaderKeys) {
        let candidates: Vec<_> = keys.0.iter().filter_map(|key| table.texture_inputs.get(key)).collect();
        // MTD shaders scroll a whole UV set, and always the first here
        let set_scroll = self.params.get("g_TexScroll_0").and_then(|scroll| scroll.first_chunk().copied());

        for sampler in &mut self.samplers {
            if let Some(scroll) = set_scroll {
                sampler.scroll = scroll;
            }
            let Some(input) = candidates.iter().find_map(|inputs| inputs.get(&sampler.slot)) else {
                continue;
            };
            let color = input.color.as_ref().and_then(|name| self.params.get(name));
            if let Some((color, rgb)) = color.and_then(|color| Some((color, *color.first_chunk::<3>()?))) {
                let factor = input.factor.as_ref().map_or(1.0, |factor| self.params.product(factor));
                // A color param is RGB, alpha and intensity. The intensity is for light given off
                let intensity = if sampler.role == EMISSIVE { color.get(4).copied().unwrap_or(1.0) } else { 1.0 };
                sampler.color = Some(rgb.map(|x| x * factor * intensity));
            }
            if let (Some(u), Some(v)) = (&input.scroll_u, &input.scroll_v) {
                sampler.scroll = [self.params.product(u), self.params.product(v)];
            }
        }
    }

    /// The UV set of each texture, for the shaders whose sets are known.
    pub(super) fn resolve_uv_sets(&mut self, table: &ShaderTable) {
        let Some(sets) = table.uv_sets.get(&self.shader_name) else {
            return;
        };
        for sampler in self.samplers.iter_mut().filter(|sampler| sampler.slot >= 0) {
            if let Some(set) = sets.get(&sampler.slot).and_then(|set| parse_int(set)) {
                sampler.uv_set = set;
            }
        }
    }

    pub(super) fn metallic_maps(&self) -> impl Iterator<Item = &Sampler> {
        self.samplers.iter().filter(|sampler| sampler.role == METALLIC)
    }
}
