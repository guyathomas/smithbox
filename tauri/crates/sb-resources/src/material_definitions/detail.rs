//! Overlays on top of a material: fine albedos and normals that repeat more often than its own.

use serde::{Deserialize, Serialize};

use super::{MaterialDefinition, ShaderTable};

/// The albedo is multiplied by `overlay * 4.55 * color`, as those textures average about 0.22, and the normal's offset
/// from flat is added, scaled by `normal_strength`. The numbers of textures are their slots.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct DetailRecipe {
    pub albedo: Option<i32>,
    /// A param.
    pub color: Option<String>,
    pub normal: Option<i32>,
    /// An expression.
    pub normal_strength: Option<String>,
    /// The color param that is the albedo of a shader with no albedo texture.
    pub base_color: Option<String>,
    /// `Overlay` for the `[Ov_AN]` form, where the overlay O is laid over the albedo A in gamma space by a strength s:
    /// `x = A + s(g - 0.5)(O - A)`, then `sat(x + s(0.5 - g)(O - x))`, with `g = O^0.454`. Otherwise A is multiplied.
    pub albedo_blend: Option<String>,
    /// The expression of that s.
    pub albedo_strength: Option<String>,
    /// The detail stack of `C[DetailBlend]`: further details lerped over this one, bottom first, before the result
    /// multiplies the albedo. The normals are lerped by the same weights.
    pub stack: Option<Vec<DetailStackLayer>>,
    /// The texture the stack's weights are read from (the blue and alpha of the base normal map).
    pub stack_weight_map: Option<i32>,
    /// What back faces are drawn with instead (`C[DetailBlend]` permutations from 15 on): the albedo is
    /// `color * back_albedo` alone, and the base normal gets the offset of `back_normal` at a strength of 1.
    pub back_albedo: Option<i32>,
    pub back_color: Option<String>,
    pub back_normal: Option<i32>,
}

/// One layer of a detail stack: lerped over the details below it by `sat(pow(scale * x + bias, power))`, with x the
/// `channel` of the stack's weight map. The weights of `C[DetailBlend]` are `sat((b * 22)^260)`, a step at a blue of 1/22,
/// and `sat((0.5 ± f(a - 0.5)) * 2.05 - 1.05)`, a ramp on the alpha.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct DetailStackLayer {
    pub albedo: Option<i32>,
    pub color: Option<String>,
    pub normal: Option<i32>,
    /// `r`, `g`, `b` or `a`.
    pub channel: String,
    /// Expressions.
    pub scale: String,
    pub bias: String,
    pub power: f32,
    /// The layer takes one minus the weight: it was the bottom of its lerp.
    pub invert: Option<bool>,
    /// Lerped over the finished albedo (base * details * 4.55) rather than among the details, so it replaces the color.
    /// These come after the detail layers. The normal is still lerped among those of the details.
    pub replace: Option<bool>,
    /// Weighed by its own albedo's alpha, not by the weight map.
    pub own_alpha: Option<bool>,
}

/// A [`DetailStackLayer`] with the values of one material.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct ResolvedDetailLayer {
    pub albedo_type: Option<String>,
    pub normal_type: Option<String>,
    pub color: [f32; 3],
    /// 0 to 3 for r, g, b, a.
    pub channel: usize,
    pub scale: f32,
    pub bias: f32,
    pub power: f32,
    pub invert: bool,
    pub replace: bool,
    pub own_alpha: bool,
}

/// A [`DetailRecipe`] with the values of one material.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct ResolvedDetail {
    pub albedo_type: Option<String>,
    pub color: [f32; 3],
    /// Laid over rather than multiplied, see [`DetailRecipe::albedo_blend`].
    pub overlay: bool,
    pub overlay_strength: f32,
    pub normal_type: Option<String>,
    pub normal_strength: f32,
    pub base_color: Option<[f32; 3]>,
    /// Empty for a single detail.
    pub stack: Vec<ResolvedDetailLayer>,
    pub stack_weight_type: Option<String>,
    pub back_albedo_type: Option<String>,
    pub back_normal_type: Option<String>,
    pub back_color: [f32; 3],
}

impl Default for DetailStackLayer {
    fn default() -> Self {
        Self {
            albedo: None,
            color: None,
            normal: None,
            channel: "a".to_owned(),
            scale: "1".to_owned(),
            bias: "0".to_owned(),
            power: 1.0,
            invert: None,
            replace: None,
            own_alpha: None,
        }
    }
}

impl ResolvedDetail {
    /// The most stack layers the viewport draws above the bottom detail.
    pub const MAX_STACK_LAYERS: usize = 4;

    /// Whether the material's record needs the stack's entries: for stack layers or a back face.
    pub fn has_stack_entries(&self) -> bool {
        !self.stack.is_empty() || self.back_albedo_type.is_some() || self.back_normal_type.is_some()
    }
}

impl MaterialDefinition {
    /// An overlay only counts if the material has a texture for it, and if not it is left out altogether.
    ///
    /// The file can be the material's or the model's, which isn't known here. The renderer looks for both, and the shader
    /// leaves out an overlay whose texture isn't there.
    pub(super) fn resolve_detail(&mut self, table: &ShaderTable, keys: &[String; 3]) {
        let Some(recipe) = ShaderTable::by_permutation(&table.details, keys) else {
            return;
        };
        let params = &self.params;
        let product = |expression: &Option<String>| expression.as_ref().map_or(0.0, |text| params.product(text));

        let (stack, stack_weight_type) = self.resolve_stack(recipe);
        let detail = ResolvedDetail {
            albedo_type: self.type_in(recipe.albedo),
            color: params.tint(recipe.color.as_deref()),
            overlay: recipe.albedo_blend.as_deref() == Some("Overlay"),
            overlay_strength: product(&recipe.albedo_strength),
            normal_type: self.type_in(recipe.normal),
            normal_strength: product(&recipe.normal_strength),
            base_color: params.vector(recipe.base_color.as_deref()),
            stack,
            stack_weight_type,
            back_albedo_type: self.type_in(recipe.back_albedo),
            back_normal_type: self.type_in(recipe.back_normal),
            back_color: params.tint(recipe.back_color.as_deref()),
        };
        if detail.albedo_type.is_some() || detail.normal_type.is_some() || detail.has_stack_entries() {
            self.detail = Some(detail);
        }
    }

    /// The layers of a stack and the type of its weight map. A stack needs that map, unless every layer weighs itself by
    /// its own alpha. Without it, or if the material has none of the stack's textures, the bottom detail is drawn alone.
    fn resolve_stack(&self, recipe: &DetailRecipe) -> (Vec<ResolvedDetailLayer>, Option<String>) {
        let layers = recipe.stack.as_deref().unwrap_or_default();
        let weight_type = self.type_in(recipe.stack_weight_map);
        if weight_type.is_none() && !layers.iter().all(|layer| layer.own_alpha == Some(true)) {
            return (Vec::new(), None);
        }
        let layers = layers.iter().take(ResolvedDetail::MAX_STACK_LAYERS).map(|layer| ResolvedDetailLayer {
            albedo_type: self.type_in(layer.albedo),
            normal_type: self.type_in(layer.normal),
            color: self.params.tint(layer.color.as_deref()),
            channel: "rgba".find(&layer.channel).unwrap_or(0),
            scale: self.params.sum(&layer.scale),
            bias: self.params.sum(&layer.bias),
            power: layer.power,
            invert: layer.invert == Some(true),
            replace: layer.replace == Some(true),
            own_alpha: layer.own_alpha == Some(true),
        });
        let stack: Vec<_> = layers.collect();
        if stack.iter().all(|layer| layer.albedo_type.is_none() && layer.normal_type.is_none()) {
            return (Vec::new(), None);
        }
        (stack, weight_type)
    }
}
