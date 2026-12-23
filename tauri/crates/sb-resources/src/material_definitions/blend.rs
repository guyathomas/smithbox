//! Layers that are blended over each other, and the weights they are blended by.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use super::names::{self, ALBEDO, NORMAL};
use super::sampler::Sampler;
use super::values::parse_digits;
use super::{MaterialDefinition, Params, ShaderTable};

/// Where the blend weight of a layered material comes from.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum BlendWeight {
    /// The layer weights are not known for this shader.
    #[default]
    Unknown,
    /// The first component of TEXCOORD1.
    TexCoord1X,
    /// Worked out in the shader from a [`BlendRecipe`].
    Recipe,
}

/// The textures of one blended layer. Any of them can be missing.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct BlendLayer {
    pub albedo: Option<String>,
    pub normal: Option<String>,
    /// The metallic map in the UV group of the layer's albedo.
    pub metallic: Option<String>,
    /// The layer is the color of its tint, with no albedo texture.
    pub color_only: bool,
}

/// How a shader chains its layers. Each layer is mixed over the ones before it by
/// `saturate(1 - scale * sharpness * (2 * value - detail))`, where detail is the layer's detail amount * the detail
/// mask + `detail_bias`. The numbers of textures are their slots.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct BlendRecipe {
    /// The textures of the bottom layer.
    pub albedo: i32,
    pub normal: Option<i32>,
    /// The param that multiplies the bottom layer's albedo.
    pub albedo_color: Option<String>,
    pub mask: Option<i32>,
    pub detail_mask: Option<i32>,
    pub scale: f32,
    pub detail_bias: f32,
    /// As the layers' `color_adjust`, for the bottom one.
    pub albedo_color_adjust: Option<String>,
    pub albedo_color_adjust_if: Option<String>,
    pub layers: Vec<BlendRecipeLayer>,
}

/// One layer above the bottom one. It has up to four forms, see the groups of fields. Texts that aren't said to be
/// something else are expressions.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct BlendRecipeLayer {
    /// The slot, or -1 for a layer that is only `color`.
    pub albedo: i32,
    pub normal: Option<i32>,
    /// The param that multiplies the albedo.
    pub color: Option<String>,
    /// `Mask.r`, `.g` or `.b`, a vertex value such as `TEXCOORD1.x`, or `FACING`.
    pub source: String,
    /// The value is one minus the source.
    pub invert: bool,
    /// Uses the shader's other weight: `saturate(value - sharpness * (1 - value) * (detail + 0.01))`.
    pub soft: bool,
    /// 0 if there is none.
    pub sharpness: Option<String>,
    pub detail: Option<String>,

    // The extended form: AC6's [MS] blends. The layer has a detail mask of its own, and its detail is the sum of
    // detail_channels[c] * mask.c, plus detail_bias. A hard weight is then sat(1 - sharpness (2v - d)), with no scale,
    // and a soft one sat((v - sharpness (1 - v)(d + 0.01)) * soft_scale)
    /// The slot of the layer's own detail mask.
    pub detail_mask: Option<i32>,
    /// What multiplies the r, g, b and a of the detail mask. The layer has the extended form if this is there.
    pub detail_channels: Option<Vec<String>>,
    pub detail_bias: Option<String>,
    /// What multiplies a soft weight, 1 if there is none.
    pub soft_scale: Option<String>,

    // The [MbN_ColorAdjust] form. The value is sat(source + add_source), times scale_source where the scale_if bool is
    // set, and the weight is lerp(value, the hard weight of it, hard_mix): with 1 it is the recipe's own weight
    /// A vertex value (`TEXCOORD1.x`) added to the source before it is saturated.
    pub add_source: Option<String>,
    /// A vertex value that then multiplies the value, where the `scale_if` bool is set. Only `COLOR1.w` does something, as in
    /// C#: the table of NR says `COLOR0.w`, which nothing reads.
    pub scale_source: Option<String>,
    pub scale_if: Option<String>,
    /// Lerps from the value to the hard weight. The hard weight alone if there is none.
    pub hard_mix: Option<String>,
    /// Multiplies the finished weight (`M[Cave_001]`).
    pub weight_scale: Option<String>,
    /// The layer's detail bias where it isn't the recipe's.
    pub detail_bias_override: Option<f32>,

    // Snow ([Snow_VtxMask]), a source of FACING: the value is sat(facing_bias + dot(N, facing_direction)), with N the
    // world normal of the bottom layer's normal map, times facing_vertex if there is one
    /// The float3 param of the direction surfaces facing which are covered.
    pub facing_direction: Option<String>,
    pub facing_bias: Option<String>,
    /// A vertex value.
    pub facing_vertex: Option<String>,

    /// Where the `color_adjust_if` bool is set, the albedo is `lerp(texture, color, color_adjust)` in place of
    /// `texture * color`.
    pub color_adjust: Option<String>,
    pub color_adjust_if: Option<String>,
}

/// What `<game>_ColorAdjust.json` adds to a blend recipe, by albedo slot. Of these layers only the `[MbN_ColorAdjust]`
/// fields count, and for the bottom one only the color adjust.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct ColorAdjustRecipe {
    pub layers: HashMap<i32, BlendRecipeLayer>,
}

/// A [`BlendRecipe`] with the values of one material. Lists of three are the layers above the bottom one, lists of four
/// begin with the bottom one.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct ResolvedBlend {
    pub mask_type: Option<String>,
    pub detail_type: Option<String>,
    pub scale: f32,
    pub detail_bias: f32,
    pub sharpness: [f32; 3],
    pub detail: [f32; 3],
    /// Bits for the shader: the `SOURCE_...` constants.
    pub sources: [u32; 3],
    /// What multiplies each layer's albedo.
    pub tints: [[f32; 3]; 4],

    /// Whether any layer has the extended form, which needs two further entries of the material's record.
    pub extended: bool,
    /// What multiplies the r, g, b and a of the layer's own detail mask.
    pub layer_channels: [[f32; 4]; 3],
    pub layer_bias: [f32; 3],
    pub layer_soft_scale: [f32; 3],
    pub layer_detail_types: [Option<String>; 3],

    /// Whether any layer uses the form with color adjust, which needs the two further entries as well.
    pub adjusted: bool,
    /// What lerps each layer from its value to its hard weight.
    pub layer_hard_mix: [f32; 3],
    /// What multiplies each layer's finished weight.
    pub layer_weight_scale: [f32; 3],
    /// Each layer's own detail bias, used where its source has `SOURCE_BIAS`.
    pub layer_bias_override: [f32; 3],
    /// Snow: the direction of the facing layers, one for the material.
    pub facing_direction: [f32; 3],
    pub layer_facing_bias: [f32; 3],
    /// The color adjust of each layer, or -1 where the albedo is multiplied by its tint.
    pub color_adjust: [f32; 4],
}

impl ResolvedBlend {
    /// The layers above the bottom one that can have a weight.
    pub const MAX_WEIGHTED: usize = 3;

    /// Where the value comes from: 0 to 2 the mask's r, g and b, 3 to 5 the vertex's x, y and z, 6 the vertex color's x,
    /// 7 the x of the second vertex attribute.
    pub const CHANNEL_MASK: u32 = 7;
    pub const SOURCE_INVERT: u32 = 8;
    pub const SOURCE_SOFT: u32 = 16;
    /// The extended form. The texture index of the layer's detail mask then goes in from bit 16.
    pub const SOURCE_EXTENDED: u32 = 32;
    /// The layer's detail mask is sampled with the second UV set.
    ///
    /// Never set, as in C#: it means to where the mask's [`Sampler::uv_set`] is 1, but works the blend out before it
    /// fills those in.
    pub const SOURCE_DETAIL_SECOND_UV: u32 = 64;

    // The form with color adjust, below the bits the extended form's detail mask takes
    /// A vertex value is added to the source, its channel (3 to 5) above `SOURCE_ADD_SHIFT`.
    pub const SOURCE_ADD: u32 = 128;
    pub const SOURCE_ADD_SHIFT: u32 = 8;
    /// The value is multiplied by the vertex color's alpha.
    pub const SOURCE_SCALE_ALPHA: u32 = 2048;
    /// The value is lerped to the hard weight by `layer_hard_mix`.
    pub const SOURCE_MIXED: u32 = 4096;
    /// The finished weight is multiplied by `layer_weight_scale`.
    pub const SOURCE_SCALED: u32 = 8192;
    /// On the first source: the material has the form's entries. The renderer sets it.
    pub const SOURCE_ADJUSTED: u32 = 16384;
    /// The layer's detail bias is `layer_bias_override`, not the recipe's.
    pub const SOURCE_BIAS: u32 = 32768;

    /// The value is the facing one (snow), with its vertex value's channel above `SOURCE_FACING_SHIFT`, 0 for none.
    /// These bits are the extended form's detail mask otherwise, which never comes with this form.
    pub const SOURCE_FACING: u32 = 1 << 16;
    pub const SOURCE_FACING_SHIFT: u32 = 17;
}

/// The TEXCOORD a vertex source reads and the channel it has in the shader: `TEXCOORD5.y` is 5 and 4. The renderer puts
/// that attribute where TEXCOORD1 is, so the channel is the same for all of them.
fn vertex_source(source: &str) -> Option<(i32, u32)> {
    let (attribute, component) = source.strip_prefix("TEXCOORD")?.split_once('.')?;
    let channel = match component {
        "x" => 3,
        "y" => 4,
        "z" => 5,
        _ => return None,
    };
    Some((parse_digits(attribute)?, channel))
}

fn vertex_attribute(source: &str) -> Option<i32> {
    vertex_source(source).map(|(attribute, _)| attribute)
}

impl BlendRecipeLayer {
    /// The channel the layer's value comes from with the flags on top, as the shader takes it. `None` for a source this
    /// doesn't know.
    fn source_bits(&self) -> Option<u32> {
        let channel = match self.source.as_str() {
            // Snow has the facing value in place of a channel
            "Mask.r" | "FACING" => 0,
            "Mask.g" => 1,
            "Mask.b" => 2,
            "COLOR1.x" => 6,
            source => vertex_source(source)?.1,
        };
        let invert = if self.invert { ResolvedBlend::SOURCE_INVERT } else { 0 };
        let soft = if self.soft { ResolvedBlend::SOURCE_SOFT } else { 0 };
        Some(channel | invert | soft)
    }

    /// A layer with no albedo is the color of its param, as some of AC6's `[MS]` layers are.
    fn is_color_only(&self) -> bool {
        self.albedo < 0 && self.color.is_some()
    }
}

impl MaterialDefinition {
    /// Works out which albedo and normal belong to each layer of a `[MbN]` shader.
    ///
    /// The numbers in the names can't be used as layer indices: depending on the shader they start at 0 or 1, and can even
    /// repeat (`M[Flag][Mb2]` has `AlbedoMap_0` twice). A shader can also have normals that aren't layers, such as the
    /// overlay normal of `[Ov_N]`. So the number of layers comes from the shader's name, and only numbered normals count.
    pub(super) fn resolve_blend_layers(&mut self) {
        let Some(count) = self.shader_tokens.iter().find_map(|token| names::layers_of(token)) else {
            return;
        };
        self.blend_layer_count = count;

        let mut albedos = self.numbered(ALBEDO);
        albedos.truncate(count.unsigned_abs() as usize);
        let normals = self.numbered(NORMAL);

        // Prefer the normal with the same number as its albedo. If none line up, go by position
        let normal_of = |albedo: &Sampler| normals.iter().find(|normal| normal.suffix == albedo.suffix);
        let distinct = albedos.is_sorted_by(|a, b| a.suffix < b.suffix);
        let by_number = distinct && albedos.iter().all(|albedo| normal_of(albedo).is_some());

        let layers = albedos.iter().enumerate().map(|(i, albedo)| {
            let normal = if by_number { normal_of(albedo) } else { normals.get(i) };
            BlendLayer {
                albedo: Some(albedo.r#type.clone()),
                normal: normal.map(|normal| normal.r#type.clone()),
                ..BlendLayer::default()
            }
        });
        self.blend_layers = layers.collect();
    }

    /// The samplers of a role that end in a number, by that number and then by slot.
    fn numbered(&self, role: &str) -> Vec<&Sampler> {
        let mut samplers: Vec<_> = self.samplers.iter().filter(|s| s.role == role && s.suffix >= 0).collect();
        samplers.sort_by_key(|sampler| (sampler.suffix, sampler.slot));
        samplers
    }

    /// Replaces the layers worked out from the names of the textures with the ones the shader really uses. A material
    /// stays as it was if the recipe asks for a layer it can't provide.
    pub(super) fn resolve_blend_recipe(&mut self, table: &ShaderTable, keys: &[String; 3]) {
        let Some(recipe) = ShaderTable::by_permutation(&table.blends, keys) else {
            return;
        };
        let layers = &recipe.layers[..recipe.layers.len().min(ResolvedBlend::MAX_WEIGHTED)];
        let sources: Option<Vec<u32>> = layers.iter().map(BlendRecipeLayer::source_bits).collect();
        let Some(sources) = sources.filter(|sources| !sources.is_empty()) else {
            return;
        };
        let Some((attribute, attribute2)) = vertex_attributes(layers) else {
            return;
        };

        let type_of = |slot: Option<i32>| self.type_in(slot.filter(|slot| *slot >= 0));
        let Some(bottom) = type_of(Some(recipe.albedo)) else {
            return;
        };
        let has_albedo = |layer: &BlendRecipeLayer| type_of(Some(layer.albedo)).is_some() || layer.is_color_only();
        if !layers.iter().all(has_albedo) {
            return;
        }

        let mut blend = ResolvedBlend {
            mask_type: type_of(recipe.mask),
            detail_type: type_of(recipe.detail_mask),
            scale: recipe.scale,
            detail_bias: recipe.detail_bias,
            sharpness: [0.0; 3],
            detail: [0.0; 3],
            sources: [0; 3],
            tints: [[1.0; 3]; 4],
            extended: false,
            layer_channels: [[0.0; 4]; 3],
            layer_bias: [0.0; 3],
            layer_soft_scale: [1.0; 3],
            layer_detail_types: [None, None, None],
            adjusted: false,
            layer_hard_mix: [1.0; 3],
            layer_weight_scale: [1.0; 3],
            layer_bias_override: [0.0; 3],
            facing_direction: [0.0, 1.0, 0.0],
            layer_facing_bias: [0.0; 3],
            color_adjust: [-1.0; 4],
        };
        let params = &self.params;
        let product = |expression: &Option<String>| expression.as_ref().map(|expression| params.product(expression));
        let sum = |expression: &Option<String>| expression.as_ref().map(|expression| params.sum(expression));

        blend.tints[0] = params.tint(recipe.albedo_color.as_deref());
        let normal = type_of(recipe.normal);
        let mut blend_layers = vec![BlendLayer { albedo: Some(bottom), normal, ..BlendLayer::default() }];

        for (i, (layer, source)) in layers.iter().zip(sources).enumerate() {
            blend_layers.push(BlendLayer {
                albedo: type_of(Some(layer.albedo)),
                normal: type_of(layer.normal),
                metallic: None,
                color_only: layer.is_color_only(),
            });
            blend.sharpness[i] = product(&layer.sharpness).unwrap_or(0.0);
            blend.detail[i] = product(&layer.detail).unwrap_or(0.0);
            blend.sources[i] = source;
            blend.tints[i + 1] = params.tint(layer.color.as_deref());

            // The second attribute's x is channel 7
            if attribute2 != 0 && vertex_attribute(&layer.source) == Some(attribute2) {
                blend.sources[i] |= ResolvedBlend::CHANNEL_MASK;
            }
            if let Some(channels) = &layer.detail_channels {
                blend.extended = true;
                blend.sources[i] |= ResolvedBlend::SOURCE_EXTENDED;
                for (value, channel) in blend.layer_channels[i].iter_mut().zip(channels) {
                    *value = params.sum(channel);
                }
                blend.layer_bias[i] = sum(&layer.detail_bias).unwrap_or(0.0);
                blend.layer_soft_scale[i] = sum(&layer.soft_scale).unwrap_or(1.0);
                blend.layer_detail_types[i] = type_of(layer.detail_mask);
            }
        }

        // Its values go in the entries the extended form uses, so a recipe with an extended layer goes without
        if !blend.extended {
            adjust_colors(&mut blend, recipe, layers, params, attribute);
        }

        self.blend_vertex_attribute = attribute;
        self.blend_vertex_attribute2 = attribute2;
        self.blend_layer_count = blend_layers.len() as i32;
        self.blend_layers = blend_layers;
        self.blend_weight = BlendWeight::Recipe;
        self.blend = Some(blend);
    }
}

/// The one or two TEXCOORDs the layers read, 0 for no second one. The first goes where TEXCOORD1 is and the second where
/// TEXCOORD2 is, of which only x is passed on (AC6's `[MS]` blends read `TEXCOORD1.xy` and `TEXCOORD5.x`). TEXCOORD1 is
/// the first if the recipe reads it. `None` for a recipe that reads more than that.
fn vertex_attributes(layers: &[BlendRecipeLayer]) -> Option<(i32, i32)> {
    let mut attributes: Vec<_> = layers.iter().filter_map(|layer| vertex_attribute(&layer.source)).collect();
    attributes.sort_by_key(|attribute| (*attribute != 1, *attribute));
    attributes.dedup();
    match attributes[..] {
        [] => Some((1, 0)),
        [first] => Some((first, 0)),
        [first, second] => {
            let only_x = |layer: &BlendRecipeLayer| match vertex_source(&layer.source) {
                Some((attribute, channel)) => attribute != second || channel == 3,
                None => true,
            };
            layers.iter().all(only_x).then_some((first, second))
        }
        _ => None,
    }
}

/// The `[MbN_ColorAdjust]` form, and what else goes in its entries: the weight scale, the own detail bias and snow.
fn adjust_colors(
    blend: &mut ResolvedBlend,
    recipe: &BlendRecipe,
    layers: &[BlendRecipeLayer],
    params: &Params,
    attribute: i32,
) {
    let is_set = |flag: &Option<String>| flag.as_ref().is_some_and(|flag| params.product(flag) != 0.0);
    let adjust = |strength: &Option<String>, flag: &Option<String>| match strength {
        Some(strength) if is_set(flag) => params.product(strength).clamp(0.0, 1.0),
        _ => -1.0,
    };
    // Only of the attribute the vertex blend values already come from
    let channel_of = |source: &Option<String>| {
        let (from, channel) = vertex_source(source.as_ref()?)?;
        (from == attribute).then_some(channel)
    };

    blend.color_adjust[0] = adjust(&recipe.albedo_color_adjust, &recipe.albedo_color_adjust_if);
    for (i, layer) in layers.iter().enumerate() {
        let source = &mut blend.sources[i];
        blend.color_adjust[i + 1] = adjust(&layer.color_adjust, &layer.color_adjust_if);

        if let Some(hard_mix) = &layer.hard_mix {
            blend.layer_hard_mix[i] = params.product(hard_mix);
            *source |= ResolvedBlend::SOURCE_MIXED;
        }
        if let Some(scale) = &layer.weight_scale {
            blend.layer_weight_scale[i] = params.product(scale);
            *source |= ResolvedBlend::SOURCE_SCALED;
        }
        if let Some(bias) = layer.detail_bias_override {
            blend.layer_bias_override[i] = bias;
            *source |= ResolvedBlend::SOURCE_BIAS;
        }
        if layer.source == FACING {
            *source |= ResolvedBlend::SOURCE_FACING;
            blend.layer_facing_bias[i] = layer.facing_bias.as_ref().map_or(0.0, |bias| params.product(bias));
            if let Some(direction) = params.vector(layer.facing_direction.as_deref()) {
                blend.facing_direction = direction;
            }
            if let Some(channel) = channel_of(&layer.facing_vertex) {
                *source |= channel << ResolvedBlend::SOURCE_FACING_SHIFT;
            }
        }
        if let Some(channel) = channel_of(&layer.add_source) {
            *source |= ResolvedBlend::SOURCE_ADD | (channel << ResolvedBlend::SOURCE_ADD_SHIFT);
        }
        if layer.scale_source.as_deref() == Some("COLOR1.w") && is_set(&layer.scale_if) {
            *source |= ResolvedBlend::SOURCE_SCALE_ALPHA;
        }
    }

    let has_extras = |layer: &BlendRecipeLayer| {
        layer.hard_mix.is_some()
            || layer.add_source.is_some()
            || layer.weight_scale.is_some()
            || layer.detail_bias_override.is_some()
            || layer.source == FACING
    };
    blend.adjusted = layers.iter().any(has_extras) || blend.color_adjust.iter().any(|adjust| *adjust >= 0.0);
}

const FACING: &str = "FACING";
