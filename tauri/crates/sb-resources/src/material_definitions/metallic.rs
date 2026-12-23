//! What a shader adds to its metallic maps, which layer each belongs to, and the glow of a texture that isn't named as one.

use serde::{Deserialize, Serialize};

use super::names::contains_ignore_case;
use super::{MaterialDefinition, Sampler, ShaderTable};

/// A glow that is one texture's red, tinted: `Mask1Map.r * color_0 * f3` in `M[Crystal]`. The texture is drawn as the
/// emissive, its red for all three channels.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct EmissiveMask {
    pub slot: i32,
    /// A param.
    pub color: Option<String>,
    /// An expression, 1 if there is none.
    pub factor: Option<String>,
}

impl MaterialDefinition {
    /// Which metallic map goes with each blend layer: the one in the UV group of the layer's albedo, as the shaders lerp the
    /// albedo and the metallic of a layer by the same weight and sample them with the same UVs. Failing that, the one with
    /// the albedo's number.
    pub(super) fn resolve_metallic(&mut self, table: &ShaderTable) {
        if let Some(offsets) = table.metallic.get(&self.shader_name) {
            let offsets = self.metallic_maps().filter_map(|map| {
                let entry = offsets.get(&map.slot).filter(|entry| !entry.is_empty())?;
                Some((map.r#type.clone(), self.params.colon_component(entry)?))
            });
            self.metallic_offsets = offsets.collect();
        }
        if self.blend_layers.len() < 2 {
            return;
        }
        let groups = table.texture_groups.get(&self.shader_name);
        let group_of = |sampler: &Sampler| groups?.get(&sampler.slot);
        let metallic_of = |albedo: &Sampler| {
            let same_number = |map: &&Sampler| map.suffix == albedo.suffix;
            let numbered = || self.metallic_maps().filter(same_number);
            if let Some(group) = group_of(albedo) {
                let grouped = || self.metallic_maps().filter(|map| group_of(map) == Some(group));
                if let Some(first) = grouped().next() {
                    return Some(grouped().find(same_number).unwrap_or(first));
                }
            }
            numbered().next().filter(|_| numbered().count() == 1)
        };
        let metallics: Vec<_> = self
            .blend_layers
            .iter()
            .map(|layer| Some(metallic_of(self.sampler(layer.albedo.as_ref()?)?)?.r#type.clone()))
            .collect();
        for (layer, metallic) in self.blend_layers.iter_mut().zip(metallics) {
            layer.metallic = metallic;
        }
    }

    /// A material that has its own emissive map in the slot is left as it is, as the name already routes it.
    pub(super) fn resolve_emissive_mask(&mut self, table: &ShaderTable, keys: &[String; 3]) {
        let Some(mask) = ShaderTable::by_permutation(&table.emissive_masks, keys) else {
            return;
        };
        let Some(sampler) = self.samplers.iter_mut().find(|sampler| sampler.slot == mask.slot) else {
            return;
        };
        if contains_ignore_case(&sampler.role, "Emissive") {
            return;
        }
        let color = self.params.vector(mask.color.as_deref()).unwrap_or([1.0; 3]);
        let factor = mask.factor.as_ref().map_or(1.0, |factor| self.params.product(factor));
        sampler.color = Some(color.map(|x| x * factor));
        self.emissive_mask_type = Some(sampler.r#type.clone());
    }
}
