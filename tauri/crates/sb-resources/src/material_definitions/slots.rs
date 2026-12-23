//! Shaders whose first texture of a role isn't the base one, and the character creator's colors: skin, hair, eyes.
//! From `<game>_ChrCustomize.json`.

use sb_io::Vector4;
use serde::{Deserialize, Serialize};

use super::names;
use super::{Blending, MaterialDefinition, ShaderTable};

/// Which texture slot of a shader is each role, and which params the character creator's colors are.
///
/// ER's `P[ChrCustomize][Skin]` lists the albedos of its beard stubble (slot 3) and burn scar (8) before the skin's own
/// (7), and its burn normal (10) after the skin's (0). A slot that isn't given is left to the usual binding. Numbers of
/// textures are their slots, and other texts are params unless they say what they are.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct SlotRecipe {
    pub albedo: Option<i32>,
    pub normal: Option<i32>,
    /// The color that is the albedo, for shaders with no albedo texture (ER's hair, beards, brows and lashes), as the game
    /// multiplies it by the character's color.
    pub color: Option<String>,
    /// The cut-out is the alpha of the normal map, not of the albedo: that is where these shaders have their strands.
    pub alpha_from_normal: bool,
    /// The alpha test (0 to 1) where the material sets none.
    pub alpha_ref: Option<f32>,
    /// The character color the game multiplies the albedo by, for previews of a face: `part` for the color of the face
    /// part the material is on (hair, beard, brows, lashes), or the name of a face color such as `skin`.
    pub character_color: Option<String>,
    /// The name of a [`Customize`], in any letter case.
    pub customize: Option<String>,
    /// The mask of the coloring.
    pub mask: Option<i32>,
    /// Hair: root darkness, and the density of white hairs.
    pub root_black: Option<String>,
    pub white_density: Option<String>,
    /// Hair: the bool that picks the mask's y for the root, else its z.
    pub root_channel: Option<String>,
    /// Hair: the bool that turns the root mask on, else the root is 1.
    pub root_masked: Option<String>,
    /// Skin: the beard stubble and its amount.
    pub stubble: Option<i32>,
    pub stubble_amount: Option<String>,
    /// Eye patch: the cloth or leather albedo laid over it. The game takes slot 3 where the mask's x is, but the leather
    /// materials leave 3 empty and the cloth ones give both the same texture, so slot 5 stands for both.
    pub detail: Option<i32>,
    /// FaceGen skin: the sampler type of the body's skin texture, as MTDs have no slot numbers.
    pub body: Option<String>,
    /// The color where the material has no `color` (DS3's `FC_SkinMatchColor` is set by the game).
    pub color_value: Option<Vec<f32>>,
    /// FaceGen skin: the color is only added where the albedo's alpha is (the iris of DS3's eyes).
    pub alpha_masked: bool,
    /// Eye: the iris color, over the mask's x. `color` is the sclera, multiplying the texture.
    pub iris: Option<String>,
    pub cataract: Option<String>,
    pub cataract_color: Option<String>,
    pub pupil: Option<String>,
    pub iris_scale: Option<String>,
    /// How the material blends in place of its `g_BlendMode`. Only `Multiply` is known.
    pub blend: Option<String>,
    /// Body hair.
    pub density: Option<String>,
    /// Hair: the shininess, which is the gloss the mask allows.
    pub gloss: Option<String>,
    /// Skin.
    pub makeup: Option<MakeupRecipe>,
    /// Eye: the height of the iris (0.8·r + 0.05·a) for its parallax, and how deep that is.
    pub height: Option<i32>,
    pub height_depth: Option<String>,
    /// Skin.
    pub decal: Option<DecalRecipe>,
    /// Skin.
    pub burn: Option<BurnRecipe>,
}

/// A skin's burn scar (the body permutation of ER's `[Skin]`): the skin is mixed to the burn albedo where the alpha of the
/// burn normal map times the amount says, both on the second UV set.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct BurnRecipe {
    pub albedo: Option<i32>,
    pub normal: Option<i32>,
    /// ER's recipe leaves it out, so a body without a face shows no burn (its MATBIN's own value is 0 or 1 by body). A face's
    /// `burn_scar` sets it.
    pub amount: Option<String>,
}

/// A skin's decal (the face permutation of ER's `[Skin]`): a texture set at run time, with its shape in the alpha, placed on
/// the second UV set, rotated and scaled about its center, and mixed to a color where its alpha and the mask's x say.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct DecalRecipe {
    /// Only for its tiling: the material leaves it empty.
    pub texture: Option<i32>,
    pub mask: Option<i32>,
    pub color: Option<String>,
    pub offset: Option<String>,
    /// In radians.
    pub angle: Option<String>,
    pub scale: Option<String>,
    /// A bool.
    pub mirror: Option<String>,
}

/// The makeup of a skin: its two masks, and its layers in the order they apply.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct MakeupRecipe {
    pub masks: Vec<i32>,
    pub layers: Vec<MakeupLayerRecipe>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct MakeupLayerRecipe {
    /// The face param of its amount (`face_cheek`). Its color is that name with `Color_R`, `_G` and `_B`.
    pub field: Option<String>,
    pub color: Option<String>,
    pub amount: Option<String>,
    /// Which of the masks weighs it, 0 or 1, and by which channel.
    pub mask: i32,
    pub channel: i32,
    /// `Multiply`, `Mix` or `Line`, in any letter case. Anything else is Multiply.
    pub kind: Option<String>,
}

/// How a shader of the character creator colors its texture. The numbers are what the shader takes, `Mode...` in
/// `MaterialCustomize`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[repr(u32)]
pub enum Customize {
    None = 0,
    /// Root darkness and white hairs over the color.
    Hair = 1,
    /// The albedo re-tinted to the color where the mask's z is 0.
    Skin = 2,
    /// Sclera, iris, pupil and cataract.
    Eye = 3,
    /// ER's `[EyeAO]`: a multiplier no darker than the color.
    Shade = 4,
    /// Cut out by the normal map's alpha times a density.
    BodyHair = 5,
    /// The mask's x is the cloth or leather that takes the color.
    EyePatch = 6,
    /// DS3's and Bloodborne's skins: the color is added to the root of the texture.
    FaceGen = 7,
    /// DS3's and Bloodborne's hair: the color multiplies the root of the texture.
    HairTint = 8,
    /// DS1's eyes: the color multiplies the texture where its alpha is.
    EyeTint = 9,
}

/// A [`SlotRecipe`] with the sampler types and values of one material.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct ResolvedSlots {
    pub albedo_type: Option<String>,
    pub normal_type: Option<String>,
    /// The albedo color, 0 to 1.
    pub color: Option<[f32; 3]>,
    pub alpha_from_normal: bool,
    pub alpha_ref: Option<f32>,
    /// See [`SlotRecipe::character_color`].
    pub character_color: Option<String>,
    pub customize: Customize,
    pub mask_type: Option<String>,
    pub root_black: f32,
    pub white_density: f32,
    /// 1 for the mask's y, 2 for its z.
    pub root_channel: i32,
    pub root_masked: bool,
    pub stubble_type: Option<String>,
    pub stubble_amount: f32,
    pub detail_type: Option<String>,
    pub body_type: Option<String>,
    pub alpha_masked: bool,
    pub iris: [f32; 3],
    pub cataract: f32,
    pub cataract_color: [f32; 3],
    pub pupil: f32,
    pub iris_scale: f32,
    /// In place of the material's own.
    pub blending: Option<Blending>,
    pub density: f32,
    /// -1 if the recipe names none.
    pub gloss: f32,
    pub makeup: Option<ResolvedMakeup>,
    pub height_type: Option<String>,
    /// 0 for no parallax.
    pub height_depth: f32,
    pub decal: Option<ResolvedDecal>,
    /// Never with a decal: they share an entry of the material's record.
    pub burn: Option<ResolvedBurn>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct ResolvedBurn {
    pub albedo_type: String,
    pub normal_type: String,
    pub amount: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct ResolvedDecal {
    pub texture_type: Option<String>,
    pub mask_type: Option<String>,
    pub color: [f32; 3],
    pub offset: [f32; 2],
    pub angle: f32,
    pub scale: f32,
    pub mirror: bool,
}

/// A [`MakeupRecipe`] with the values of one material. C# keeps the last three fields as `Data`, the record it uploads
/// (`MaterialMakeup`), which has the indices of the textures too.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct ResolvedMakeup {
    pub mask_types: [Option<String>; 2],
    /// Each layer's [`MakeupLayerRecipe::field`].
    pub fields: [Option<String>; Self::MAX_LAYERS],
    /// Each layer's color, and in w its amount.
    pub layers: [Vector4; Self::MAX_LAYERS],
    /// Five bits per layer from bit 5·i: the mask, two for the channel, and two for the kind: 0 multiplies, 1 mixes, 2 is a
    /// line.
    pub layout: u32,
    /// The number of layers.
    pub count: u32,
}

impl ResolvedMakeup {
    pub const MAX_LAYERS: usize = 6;
}

impl Customize {
    fn named(name: &str) -> Self {
        let names = [
            ("hair", Self::Hair),
            ("skin", Self::Skin),
            ("eye", Self::Eye),
            ("shade", Self::Shade),
            ("bodyhair", Self::BodyHair),
            ("eyepatch", Self::EyePatch),
            ("facegen", Self::FaceGen),
            ("hairtint", Self::HairTint),
            ("eyetint", Self::EyeTint),
        ];
        let found = names.into_iter().find(|(other, _)| name.eq_ignore_ascii_case(other));
        found.map_or(Self::None, |(_, customize)| customize)
    }
}

impl MaterialDefinition {
    /// The recipe is one for the material itself (DS1's `Ps_FaceGen[DS][M]`, whose shader is a plain blend that armor uses
    /// too), else for its shader. A slot the material gives no file is left to the usual binding.
    pub(super) fn resolve_slots(&mut self, table: &ShaderTable) {
        let recipe = table.slots.get(names::file_stem(&self.name)).or_else(|| table.slots.get(&self.shader_name));
        let Some(recipe) = recipe else {
            return;
        };
        let params = &self.params;
        let value = |name: &Option<String>, fallback: f32| params.first_of(name.as_deref(), fallback);
        let is_set = |name: &Option<String>| value(name, 0.0) != 0.0;
        let white = |name: &Option<String>| params.vector(name.as_deref()).unwrap_or([1.0; 3]);

        let color = params
            .vector(recipe.color.as_deref())
            .or_else(|| recipe.color_value.as_ref().and_then(|color| color.first_chunk().copied()));
        // A coloring needs its color: without it the material is drawn as before
        let customize = match (&recipe.customize, color) {
            (Some(name), Some(_)) => Customize::named(name),
            _ => Customize::None,
        };
        let multiplies = recipe.blend.as_ref().is_some_and(|blend| blend.eq_ignore_ascii_case("multiply"));
        let decal = recipe.decal.as_ref().and_then(|decal| self.resolve_decal(decal));
        let burn = recipe.burn.as_ref().filter(|_| decal.is_none()).and_then(|burn| {
            Some(ResolvedBurn {
                albedo_type: self.type_with_file(burn.albedo)?,
                normal_type: self.type_with_file(burn.normal)?,
                amount: value(&burn.amount, 0.0),
            })
        });

        let slots = ResolvedSlots {
            albedo_type: self.type_with_file(recipe.albedo),
            normal_type: self.type_with_file(recipe.normal),
            color,
            alpha_from_normal: recipe.alpha_from_normal,
            alpha_ref: recipe.alpha_ref,
            character_color: recipe.character_color.clone(),
            customize,
            mask_type: self.type_with_file(recipe.mask),
            root_black: value(&recipe.root_black, 0.0),
            white_density: value(&recipe.white_density, 0.0),
            root_channel: if is_set(&recipe.root_channel) { 1 } else { 2 },
            root_masked: is_set(&recipe.root_masked),
            stubble_type: self.type_with_file(recipe.stubble),
            stubble_amount: value(&recipe.stubble_amount, 0.0),
            detail_type: self.type_with_file(recipe.detail),
            body_type: recipe.body.clone().filter(|body| self.sampler(body).is_some()),
            alpha_masked: recipe.alpha_masked,
            iris: white(&recipe.iris),
            cataract: value(&recipe.cataract, 0.0),
            cataract_color: white(&recipe.cataract_color),
            pupil: value(&recipe.pupil, 0.0),
            iris_scale: value(&recipe.iris_scale, 1.0),
            blending: multiplies.then_some(Blending::Multiply),
            density: value(&recipe.density, 0.0),
            gloss: value(&recipe.gloss, -1.0),
            makeup: recipe.makeup.as_ref().and_then(|makeup| self.resolve_makeup(makeup)),
            height_type: self.type_with_file(recipe.height),
            height_depth: value(&recipe.height_depth, 0.0),
            decal,
            burn,
        };
        let changes_anything = slots.albedo_type.is_some()
            || slots.normal_type.is_some()
            || slots.color.is_some()
            || slots.alpha_from_normal
            || slots.character_color.is_some()
            || slots.customize != Customize::None
            || slots.blending.is_some();
        if changes_anything {
            self.slots = Some(slots);
        }
    }

    /// Only where the material has the decal's mask: in ER the `[Skin]` of the face has it and the body's has none, as its
    /// permutation has no decal. Both lay UV 1 over the whole square, so without this the face's decal would land on the body
    /// too.
    fn resolve_decal(&self, recipe: &DecalRecipe) -> Option<ResolvedDecal> {
        let mask_type = self.type_with_file(recipe.mask);
        if recipe.mask.is_some() && mask_type.is_none() {
            return None;
        }
        let params = &self.params;
        Some(ResolvedDecal {
            texture_type: self.type_in(recipe.texture),
            mask_type,
            color: params.vector(recipe.color.as_deref()).unwrap_or([1.0; 3]),
            offset: params.vector(recipe.offset.as_deref()).unwrap_or([0.0; 2]),
            angle: params.first_of(recipe.angle.as_deref(), 0.0),
            scale: params.first_of(recipe.scale.as_deref(), 1.0),
            mirror: params.first_of(recipe.mirror.as_deref(), 0.0) != 0.0,
        })
    }

    fn resolve_makeup(&self, recipe: &MakeupRecipe) -> Option<ResolvedMakeup> {
        if recipe.layers.is_empty() {
            return None;
        }
        let mut makeup = ResolvedMakeup::default();
        for (mask_type, slot) in makeup.mask_types.iter_mut().zip(&recipe.masks) {
            *mask_type = self.type_with_file(Some(*slot));
        }
        for (i, layer) in recipe.layers.iter().take(ResolvedMakeup::MAX_LAYERS).enumerate() {
            let [r, g, b] = self.params.vector(layer.color.as_deref()).unwrap_or([1.0; 3]);
            makeup.layers[i] = Vector4::new(r, g, b, self.params.first_of(layer.amount.as_deref(), 0.0));
            let is = |name| layer.kind.as_ref().is_some_and(|kind| kind.eq_ignore_ascii_case(name));
            let kind = if is("mix") {
                1
            } else if is("line") {
                2
            } else {
                0
            };
            let bits = (layer.mask & 1) as u32 | (((layer.channel & 3) as u32) << 1) | (kind << 3);
            makeup.layout |= bits << (5 * i);
            makeup.fields[i].clone_from(&layer.field);
            makeup.count += 1;
        }
        Some(makeup)
    }
}
