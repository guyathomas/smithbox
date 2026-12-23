//! AC6's painted parts: the ColorMaterial shaders, from `AC6_Paint.json`.

use std::collections::HashMap;

use sb_io::{Vector3, Vector4};
use serde::{Deserialize, Serialize};

use super::values::{parse_float, parse_int};
use super::{BlendWeight, MaterialDefinition, Params, ShaderKeys, ShaderTable};

/// How a paint shader builds its surface.
///
/// A paint slot is picked per pixel by the mask's red and mixed in by its green over a base texture. Then layers (wear,
/// dirt, damage and a top one) are lerped over it by weights worked out from the own normal and albedo. The own albedo then
/// multiplies the whole by `scale`.
///
/// Textures are sampler slots: `7` is `Texture2D_7`, `A0` is `Texture2DArray_0`. Values are params, with `:N` for a
/// component, or numbers. A color param is its rgb times its intensity.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct PaintRecipe {
    pub albedo: String,
    pub normal: String,
    pub mask: String,
    pub base: Option<String>,
    pub base_normal: Option<String>,
    /// What the own albedo multiplies the composed color by.
    pub scale: f32,
    /// The color where the mask's green has no paint.
    pub unpainted: String,
    /// The six paint slots, by the mask's red.
    pub paint: Vec<String>,
    /// The permutations that paint. The others are `unpainted` throughout. All if this isn't there.
    pub paint_permutations: Option<Vec<i32>>,
    pub camo: Option<PaintCamo>,
    /// What each paint slot adds to the albedo where the mask's green is.
    pub glow: Option<Vec<String>>,
    /// The metallic and gloss offset of each base layer (5), picked by the mask's red as well.
    pub base_metallic: Vec<String>,
    pub base_gloss: Vec<String>,
    pub normal_strength: String,
    /// After the second layer the gloss is lerped to twice itself times the own normal's blue, by this.
    pub gloss_from_normal: String,
    /// The wear curve `u = 1 - scale * a^power`, a the own normal's alpha.
    pub wear_curve_scale: String,
    pub wear_curve_power: String,
    /// Up to four layers, in the shader's order.
    pub layers: Vec<PaintLayer>,
    /// The shader's own values for params a material can leave out.
    pub defaults: HashMap<String, f32>,
}

/// The camo pattern crossed with the paint slots: an index map, tiled by U, V and scale, and its colors 1 to 5.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct PaintCamo {
    pub texture: String,
    pub amount: String,
    pub tiling_u: String,
    pub tiling_v: String,
    pub tiling_scale: String,
    pub colors: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct PaintLayer {
    pub albedo: Option<String>,
    pub normal: Option<String>,
    pub color: String,
    pub metallic: String,
    /// Added to the blue of the layer's normal.
    pub gloss: String,
    pub weight: Option<PaintWeight>,
    /// The permutations that have this layer. All if this isn't there.
    pub permutations: Option<Vec<i32>>,
}

/// A layer's weight: x from `kind`, shaped as `sat(pow(scale * x, power))` or `sat(pow(x, power) * scale)`, then `post`.
/// The pow of an x of 0 or less is 0.
///
/// With a the own normal's alpha, b its blue, A the own albedo's alpha, u the wear curve, c `factor` and e `exponent`, the
/// kinds are Dirt `1 - c·u·b`, Wear `1 - c·u²·b`, Repair `1 - c·b·(1 - A)^e`, AlbedoAlpha `c·A`, NormalBlue `c·b`,
/// NormalBlueInverse `c·(1 - b)` and NormalAlpha `c·a`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct PaintWeight {
    /// One of [`KINDS`](Self::KINDS). A layer with another has no weight.
    pub kind: String,
    pub factor: String,
    pub exponent: String,
    /// One of [`SHAPES`](Self::SHAPES), the first if it isn't.
    pub shape: String,
    pub scale: String,
    pub power: String,
    /// One of [`POSTS`](Self::POSTS), the first if it isn't: MaskLerp lerps from a by the mask's green, MaskScale
    /// multiplies by it.
    pub post: String,
}

/// A [`PaintRecipe`] with the values of one material.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct ResolvedPaint {
    pub albedo_type: Option<String>,
    pub normal_type: Option<String>,
    pub mask_type: Option<String>,
    pub base_type: Option<String>,
    pub base_normal_type: Option<String>,
    pub camo_type: Option<String>,
    pub layer_albedo_types: [Option<String>; 4],
    pub layer_normal_types: [Option<String>; 4],
    pub scale: f32,
    pub normal_strength: f32,
    pub gloss_from_normal: f32,
    pub wear_curve_scale: f32,
    pub wear_curve_power: f32,
    pub unpainted: Vector3,
    /// In w the w of the camo color of the same number.
    pub paint: [Vector4; 6],
    /// Color 0 is white. In w the share of the camo that the paint slot of that number takes.
    pub camo: [Vector4; 6],
    pub camo_amount: f32,
    pub camo_tiling: Vector3,
    pub glow: [Vector3; 6],
    pub base_metallic: [f32; 5],
    pub base_gloss: [f32; 5],
    /// In w the metallic.
    pub layer_color: [Vector4; 4],
    pub layer_gloss: [f32; 4],
    /// Factor, exponent, scale, power.
    pub layer_weight: [Vector4; 4],
    /// The indices in the lists of [`PaintWeight`]: `kind | shape << 8 | post << 16`. 0 for no layer.
    pub layer_kind: [u32; 4],
}

impl Default for PaintRecipe {
    fn default() -> Self {
        Self {
            albedo: "7".to_owned(),
            normal: "0".to_owned(),
            mask: "14".to_owned(),
            base: None,
            base_normal: None,
            scale: 4.5,
            unpainted: String::new(),
            paint: Vec::new(),
            paint_permutations: None,
            camo: None,
            glow: None,
            base_metallic: Vec::new(),
            base_gloss: Vec::new(),
            normal_strength: "1".to_owned(),
            gloss_from_normal: "0".to_owned(),
            wear_curve_scale: "1".to_owned(),
            wear_curve_power: "1".to_owned(),
            layers: Vec::new(),
            defaults: HashMap::new(),
        }
    }
}

impl Default for PaintCamo {
    fn default() -> Self {
        Self {
            texture: "15".to_owned(),
            amount: "0".to_owned(),
            tiling_u: "1".to_owned(),
            tiling_v: "1".to_owned(),
            tiling_scale: "1".to_owned(),
            colors: Vec::new(),
        }
    }
}

impl Default for PaintLayer {
    fn default() -> Self {
        Self {
            albedo: None,
            normal: None,
            color: "1".to_owned(),
            metallic: "0".to_owned(),
            gloss: "0".to_owned(),
            weight: None,
            permutations: None,
        }
    }
}

impl Default for PaintWeight {
    fn default() -> Self {
        Self {
            kind: String::new(),
            factor: "1".to_owned(),
            exponent: "1".to_owned(),
            shape: "ScaleThenPow".to_owned(),
            scale: "1".to_owned(),
            power: "1".to_owned(),
            post: "None".to_owned(),
        }
    }
}

impl PaintWeight {
    pub const KINDS: [&'static str; 8] =
        ["", "Dirt", "Wear", "Repair", "AlbedoAlpha", "NormalBlue", "NormalBlueInverse", "NormalAlpha"];
    pub const SHAPES: [&'static str; 2] = ["ScaleThenPow", "PowThenScale"];
    pub const POSTS: [&'static str; 4] = ["None", "MaskLerp", "MaskScale", "Invert"];

    /// 0 for a kind that isn't known.
    fn bits(&self) -> u32 {
        let index = |names: &[&str], name: &str| names.iter().position(|other| *other == name).unwrap_or(0) as u32;
        match index(&Self::KINDS, &self.kind) {
            0 => 0,
            kind => kind | (index(&Self::SHAPES, &self.shape) << 8) | (index(&Self::POSTS, &self.post) << 16),
        }
    }
}

/// The values a recipe names.
struct Values<'a> {
    params: &'a Params,
    defaults: &'a HashMap<String, f32>,
}

impl Values<'_> {
    /// A param the material leaves out has the shader's value from the recipe, else 0.
    fn value(&self, expression: &str) -> f32 {
        if let Some(number) = parse_float(expression, false) {
            return number;
        }
        let own = self.params.colon_component(expression);
        own.or_else(|| self.defaults.get(expression).copied()).unwrap_or(0.0)
    }

    /// The rgb of a color param times its intensity, and its alpha, which is what the shader's constants hold.
    fn color(&self, expression: &str) -> Vector4 {
        if let Some(number) = parse_float(expression, false) {
            return Vector4::new(number, number, number, 1.0);
        }
        self.params.get(expression).and_then(color_times_intensity).unwrap_or(WHITE)
    }
}

const WHITE: Vector4 = Vector4::new(1.0, 1.0, 1.0, 1.0);

/// A color param has rgb, alpha and intensity. The last two may be missing.
pub(super) fn color_times_intensity(color: &[f32]) -> Option<Vector4> {
    let [r, g, b, rest @ ..] = color else {
        return None;
    };
    let alpha = rest.first().copied().unwrap_or(1.0);
    let intensity = rest.get(1).copied().unwrap_or(1.0);
    Some(Vector4::new(r * intensity, g * intensity, b * intensity, alpha))
}

fn rgb(color: Vector4) -> Vector3 {
    Vector3::new(color.x, color.y, color.z)
}

impl MaterialDefinition {
    /// A paint shader's surface replaces what the other recipes made of the shader: its many albedos and normals aren't
    /// layers or overlays.
    pub(super) fn resolve_paint(&mut self, table: &ShaderTable, keys: &ShaderKeys, permutation: i32) {
        let ShaderKeys([own, _, shader]) = keys;
        let Some(recipe) = table.paint.get(own).or_else(|| table.paint.get(shader)) else {
            return;
        };
        self.paint = Some(self.paint_of(recipe, permutation));
        self.leave_layers();
    }

    /// For shaders that are drawn by a path of their own.
    pub(super) fn leave_layers(&mut self) {
        self.blend = None;
        self.detail = None;
        self.mask_blend = None;
        if self.blend_weight == BlendWeight::Recipe {
            self.blend_weight = BlendWeight::Unknown;
        }
    }

    fn paint_of(&self, recipe: &PaintRecipe, permutation: i32) -> ResolvedPaint {
        let values = Values { params: &self.params, defaults: &recipe.defaults };
        let type_of = |slot: Option<&String>| self.type_of_paint_slot(slot?);
        let has_permutation = |list: &Option<Vec<i32>>| list.as_ref().is_none_or(|list| list.contains(&permutation));

        let unpainted = values.color(&recipe.unpainted);
        let mut paint = ResolvedPaint {
            albedo_type: type_of(Some(&recipe.albedo)),
            normal_type: type_of(Some(&recipe.normal)),
            mask_type: type_of(Some(&recipe.mask)),
            base_type: type_of(recipe.base.as_ref()),
            base_normal_type: type_of(recipe.base_normal.as_ref()),
            camo_type: None,
            layer_albedo_types: Default::default(),
            layer_normal_types: Default::default(),
            scale: recipe.scale,
            normal_strength: values.value(&recipe.normal_strength),
            gloss_from_normal: values.value(&recipe.gloss_from_normal),
            wear_curve_scale: values.value(&recipe.wear_curve_scale),
            wear_curve_power: values.value(&recipe.wear_curve_power),
            unpainted: rgb(unpainted),
            paint: Default::default(),
            camo: Default::default(),
            camo_amount: 0.0,
            camo_tiling: Vector3::new(1.0, 1.0, 1.0),
            glow: Default::default(),
            base_metallic: [0.0; 5],
            base_gloss: [0.0; 5],
            layer_color: Default::default(),
            layer_gloss: [0.0; 4],
            layer_weight: Default::default(),
            layer_kind: [0; 4],
        };

        paint.camo[0] = WHITE;
        if let Some(camo) = &recipe.camo {
            paint.camo_type = type_of(Some(&camo.texture));
            paint.camo_amount = if paint.camo_type.is_some() { values.value(&camo.amount) } else { 0.0 };
            let tiling = [&camo.tiling_u, &camo.tiling_v, &camo.tiling_scale].map(|tiling| values.value(tiling));
            paint.camo_tiling = Vector3::new(tiling[0], tiling[1], tiling[2]);
            for (color, expression) in paint.camo[1..].iter_mut().zip(&camo.colors) {
                *color = values.color(expression);
            }
        }

        let paints = has_permutation(&recipe.paint_permutations);
        for (i, slot) in paint.paint.iter_mut().enumerate() {
            let own = recipe.paint.get(i).filter(|_| paints).map(|color| values.color(color));
            *slot = Vector4 { w: paint.camo[i].w, ..own.unwrap_or(unpainted) };
        }
        for (glow, expression) in paint.glow.iter_mut().zip(recipe.glow.iter().flatten()) {
            *glow = rgb(values.color(expression));
        }
        for (metallic, expression) in paint.base_metallic.iter_mut().zip(&recipe.base_metallic) {
            *metallic = values.value(expression);
        }
        for (gloss, expression) in paint.base_gloss.iter_mut().zip(&recipe.base_gloss) {
            *gloss = values.value(expression);
        }

        for (i, layer) in recipe.layers.iter().take(4).enumerate() {
            if !has_permutation(&layer.permutations) {
                continue;
            }
            paint.layer_albedo_types[i] = type_of(layer.albedo.as_ref());
            paint.layer_normal_types[i] = type_of(layer.normal.as_ref());
            paint.layer_color[i] = Vector4 { w: values.value(&layer.metallic), ..values.color(&layer.color) };
            paint.layer_gloss[i] = values.value(&layer.gloss);

            let weight = layer.weight.as_ref().map(|weight| (weight, weight.bits())).filter(|(_, bits)| *bits != 0);
            if let Some((weight, bits)) = weight {
                paint.layer_kind[i] = bits;
                paint.layer_weight[i] = Vector4::new(
                    values.value(&weight.factor),
                    values.value(&weight.exponent),
                    values.value(&weight.scale),
                    values.value(&weight.power),
                );
            }
        }
        paint
    }

    /// Only a sampler with a file.
    fn type_of_paint_slot(&self, slot: &str) -> Option<String> {
        if let Some(array) = slot.strip_prefix('A').and_then(parse_int) {
            let name = format!("Texture2DArray_{array}_");
            let mut samplers = self.samplers.iter();
            let sampler = samplers.find(|sampler| sampler.r#type.contains(&name) && !sampler.path.is_empty());
            return sampler.map(|sampler| sampler.r#type.clone());
        }
        self.type_with_file(Some(parse_int(slot)?))
    }
}
