//! One material, with everything the renderer needs from its MTD or MATBIN and from the shader table.

use std::collections::HashMap;

use sb_assets::{matbin, mtd, Matbin, Mtd};
use sb_contract::ProjectType;
use serde::Serialize;

use super::blend::{BlendLayer, BlendWeight, ResolvedBlend};
use super::detail::ResolvedDetail;
use super::fur::ResolvedFur;
use super::laser::ResolvedLaser;
use super::magma::ResolvedMagma;
use super::mask_blend::ResolvedMaskBlend;
use super::names;
use super::paint::ResolvedPaint;
use super::sampler::Sampler;
use super::slots::ResolvedSlots;
use super::snow::{ResolvedReflectWater, ResolvedSnow};
use super::surface::Surface;
use super::table::{Deformer, ShaderEntry, ShaderKeys, ShaderTable};
use super::values::Params;
use super::water::ResolvedWater;

/// The values of `g_BlendMode` the renderer tells apart.
pub mod blend_mode {
    pub const EDGE: i32 = 1;
    pub const ALPHA: i32 = 2;
    pub const ADD: i32 = 4;
    pub const SUBTRACT: i32 = 5;
}

/// The kind of file a material came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum Source {
    Mtd,
    Matbin,
}

/// How a material's color combines with what is behind it. The numbers are what the shader takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Blending {
    Opaque = 0,
    Alpha = 1,
    Add = 2,
    Subtract = 3,
    /// What is behind is multiplied by the material's unlit albedo (ER's `[EyeAO]`, the shade over the eyes). Only a
    /// [`SlotRecipe`](super::SlotRecipe) asks for it, as a `g_BlendMode` of 3 means water in the older games.
    Multiply = 4,
}

/// A material is resolved once, so that nothing else needs to know how these files and tables are laid out. The parts
/// that are `None` don't apply to it.
///
/// It serializes with the C# names, which is what a dump of the C# program has.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct MaterialDefinition {
    pub name: String,
    pub source: Source,
    pub shader_name: String,
    /// The bracketed parts of the shader's name: `AMSN_V`, `Mb2` and `Ov_N`.
    pub shader_tokens: Vec<String>,
    /// Whether the table has a [`ShaderEntry`] for the shader.
    pub is_known_shader: bool,
    /// See [`blend_mode`].
    pub blend_mode: i32,
    pub alpha_ref: i32,
    pub cull_none: bool,
    pub disable_depth_write: bool,
    /// A mesh laid on top of another surface, such as a stain or crack, that shares its depth.
    pub mesh_decal: bool,
    /// The shader multiplies the diffuse by the vertex color, and the opacity of an alpha blended material by its alpha
    /// (a "Col" shader of DES and DS1). In their multi texture shaders the alpha weighs the layers.
    pub vertex_color: bool,
    /// The MTD's `g_MaterialWorkflow`, 0 when it has none: how DS1R's shaders read the specular map. 0: red roughness,
    /// green metallic, blue the reflectance (× 0.2), alpha occlusion. 1 (the `_Spec` MTDs): RGB the specular color,
    /// alpha the roughness.
    pub material_workflow: i32,
    /// `gFC_SpcMapMulCol` of DS1R's shaders as one value: the luminance of `g_SpecularMapColor` × its power.
    pub specular_map_scale: f32,
    pub diffuse_color: [f32; 3],
    /// All values, by name without the shader's prefix.
    pub params: Params,
    pub samplers: Vec<Sampler>,
    /// The number of layers the shader blends, or 1 if it doesn't.
    pub blend_layer_count: i32,
    pub blend_weight: BlendWeight,
    pub blend_layers: Vec<BlendLayer>,
    /// The TEXCOORD the blend recipe's vertex sources read, 1 unless the recipe says otherwise.
    pub blend_vertex_attribute: i32,
    /// A second TEXCOORD they read, of which only x, or 0.
    pub blend_vertex_attribute2: i32,
    /// Set when `blend_weight` is [`BlendWeight::Recipe`].
    pub blend: Option<ResolvedBlend>,
    pub detail: Option<ResolvedDetail>,
    pub magma: Option<ResolvedMagma>,
    pub surface: Surface,
    /// The texture to use as the albedo of an unlit surface, or the normal of water.
    pub surface_type: Option<String>,
    /// An unlit fog card: `surface_type` is a density mask whose red is the alpha, and the color is `diffuse_color` alone.
    pub mask_alpha: bool,
    pub water: Option<ResolvedWater>,
    pub fur: Option<ResolvedFur>,
    pub snow: Option<ResolvedSnow>,
    pub reflect_water: Option<ResolvedReflectWater>,
    pub mask_blend: Option<ResolvedMaskBlend>,
    /// Bloodborne's double face shaders (`..._Bloody_Df`, `_Df_Cloth`, `_Df_Cm`): front faces show the first layer and
    /// back faces the second, the inside of a coat, each with its own UV set. The vertex alpha isn't a weight.
    pub double_face: bool,
    pub slots: Option<ResolvedSlots>,
    pub paint: Option<ResolvedPaint>,
    pub laser: Option<ResolvedLaser>,
    /// Sampler type of a metallic map to what the shader adds to its red before saturating it. Only maps whose shader
    /// adds something are here.
    pub metallic_offsets: HashMap<String, f32>,
    pub deformer: Deformer,
    /// The values the deformer uses, by role (`Amplitude`), as far as the material has them.
    pub deformer_params: Params,
    /// The paths of the textures the deformer uses, by role (`VatPosition`).
    pub deformer_textures: HashMap<String, String>,
    /// The sampler type of the texture whose red is the glow, see [`EmissiveMask`](super::EmissiveMask).
    pub emissive_mask_type: Option<String>,
}

impl MaterialDefinition {
    /// `name` is the material's short name, without folder and extension.
    pub fn from_matbin(name: &str, matbin: &Matbin, table: &ShaderTable) -> Self {
        let mut definition = Self::new(name, Source::Matbin);
        for param in &matbin.params {
            definition.params.insert(names::short_param(&param.name).to_owned(), matbin_floats(&param.value));
        }
        let samplers = matbin.samplers.iter();
        definition.samplers = samplers.map(|s| Sampler::new(&s.r#type, &s.path, [s.unk14.x, s.unk14.y])).collect();
        definition.finish(&matbin.shader_path, table);
        definition
    }

    /// `name` is the material's short name, without folder and extension. Where a game has a MATBIN of that name too, the
    /// MATBIN is the one to use.
    pub fn from_mtd(name: &str, mtd: &Mtd, table: &ShaderTable, game: ProjectType) -> Self {
        let mut definition = Self::new(name, Source::Mtd);
        for param in &mtd.params {
            definition.params.insert(names::short_param(&param.name).to_owned(), mtd_floats(&param.value));
        }
        let textures = mtd.textures.iter();
        definition.samplers = textures
            .map(|t| Sampler { uv_number: t.uv_number, ..Sampler::new(&t.r#type, &t.path, [0.0; 2]) })
            .collect();
        definition.finish(&mtd.shader_path, table);
        definition.resolve_unlit_mtd(game);
        definition
    }

    /// A Dark Souls shader, whose remastered form reads its specular map by `material_workflow`.
    pub fn frpg_shader(&self) -> bool {
        self.shader_name.starts_with("FRPG_")
    }

    /// Whether the vertex colors are used: by a "Col" shader, for the snow's cover, or for the water's tint and edge.
    pub fn reads_vertex_color(&self) -> bool {
        self.vertex_color || self.snow.is_some() || self.reflect_water.is_some()
    }

    fn new(name: &str, source: Source) -> Self {
        Self {
            name: name.to_owned(),
            source,
            shader_name: String::new(),
            shader_tokens: Vec::new(),
            is_known_shader: false,
            blend_mode: 0,
            alpha_ref: 0,
            cull_none: false,
            disable_depth_write: false,
            mesh_decal: false,
            vertex_color: false,
            material_workflow: 0,
            specular_map_scale: 1.0,
            diffuse_color: [1.0; 3],
            params: Params::default(),
            samplers: Vec::new(),
            blend_layer_count: 1,
            blend_weight: BlendWeight::Unknown,
            blend_layers: Vec::new(),
            blend_vertex_attribute: 1,
            blend_vertex_attribute2: 0,
            blend: None,
            detail: None,
            magma: None,
            surface: Surface::Standard,
            surface_type: None,
            mask_alpha: false,
            water: None,
            fur: None,
            snow: None,
            reflect_water: None,
            mask_blend: None,
            double_face: false,
            slots: None,
            paint: None,
            laser: None,
            metallic_offsets: HashMap::new(),
            deformer: Deformer::None,
            deformer_params: Params::default(),
            deformer_textures: HashMap::new(),
            emissive_mask_type: None,
        }
    }

    /// The order matters: a later rule reads or replaces what an earlier one made.
    fn finish(&mut self, shader_path: &str, table: &ShaderTable) {
        self.shader_name = names::file_stem(shader_path).to_owned();
        self.shader_tokens = names::tokens(&self.shader_name);
        self.read_engine_params();

        // A static switch of the material picks one of the shader's permutations. The tables have the common ones
        let permutation = self.params.first("GXFT_SATStaticSwitch", 0.0) as i32;
        let keys = ShaderKeys::new(&self.shader_name, permutation);

        self.resolve_blend_layers();
        self.resolve_tiling(table);
        self.resolve_texture_inputs(table, &keys);
        if let Some(entry) = table.shaders.get(&self.shader_name) {
            self.apply_shader_entry(entry);
        }
        // Cutscene vertex animations, which ER and NR have under many shader names, all with this token
        if self.deformer == Deformer::None && self.shader_tokens.iter().any(|t| t.eq_ignore_ascii_case("VA_Frame")) {
            self.deformer = Deformer::VatFrame;
        }
        self.resolve_blend_recipe(table, &keys);
        self.resolve_detail(table, &keys);
        self.resolve_magma(table, &keys);
        self.resolve_surface();
        self.resolve_water(table);
        self.resolve_fur(table);
        self.resolve_snow();
        self.resolve_reflect_water();
        self.resolve_slots(table);
        self.resolve_metallic(table);
        self.resolve_emissive_mask(table, &keys);
        self.resolve_mask_blend();
        self.resolve_paint(table, &keys, permutation);
        self.resolve_laser(table, permutation);
        self.double_face =
            self.blend.is_none() && self.mask_blend.is_none() && names::is_double_face(&self.shader_name);
        self.resolve_uv_sets(table);
    }

    /// The params every shader may have.
    fn read_engine_params(&mut self) {
        let params = &self.params;
        self.blend_mode = params.first("g_BlendMode", 0.0) as i32;
        self.alpha_ref = params.first("g_AlphaRef", 0.0) as i32;
        self.cull_none = params.first("g_GX_PrimCullNone", 0.0) != 0.0;
        self.disable_depth_write = params.first("g_GX_bDisableDepthWrite", 0.0) != 0.0;
        self.mesh_decal = params.first("g_GX_bMeshDecal", 0.0) != 0.0;
        self.vertex_color = names::has_vertex_color(&self.shader_name);
        self.material_workflow = params.first("g_MaterialWorkflow", 0.0) as i32;
        if let Some([r, g, b, ..]) = params.get("g_SpecularMapColor") {
            self.specular_map_scale = 0.212673 * r + 0.715152 * g + 0.072175 * b;
        }
        self.specular_map_scale *= params.first("g_SpecularMapColorPower", 1.0);
        if let Some([r, g, b, ..]) = params.get("g_DiffuseMapColor") {
            self.diffuse_color = [*r, *g, *b];
        }
    }

    fn apply_shader_entry(&mut self, entry: &ShaderEntry) {
        self.is_known_shader = true;
        self.deformer = entry.deformer;
        self.blend_weight = entry.blend_weight;
        for (role, param) in &entry.params {
            if let Some(value) = self.params.get(param) {
                self.deformer_params.insert(role.clone(), value.to_vec());
            }
        }
        for (role, slot) in &entry.textures {
            if let Some(sampler) = self.samplers.iter().find(|sampler| sampler.slot == *slot) {
                self.deformer_textures.insert(role.clone(), sampler.path.clone());
            }
        }
    }
}

fn matbin_floats(value: &matbin::ParamValue) -> Vec<f32> {
    use matbin::ParamValue;
    match value {
        ParamValue::Bool(value) => vec![f32::from(u8::from(*value))],
        ParamValue::Int(value) => vec![*value as f32],
        ParamValue::Int2(values) => values.map(|value| value as f32).to_vec(),
        ParamValue::Float(value) => vec![*value],
        ParamValue::Float2(values) => values.to_vec(),
        ParamValue::Float3(values) => values.to_vec(),
        ParamValue::Float4(values) => values.to_vec(),
        ParamValue::Float5(values) => values.to_vec(),
    }
}

fn mtd_floats(value: &mtd::ParamValue) -> Vec<f32> {
    use mtd::ParamValue;
    match value {
        ParamValue::None => Vec::new(),
        ParamValue::Bool(value) => vec![f32::from(u8::from(*value))],
        ParamValue::Int(value) => vec![*value as f32],
        ParamValue::Int2(values) => values.map(|value| value as f32).to_vec(),
        ParamValue::Float(value) => vec![*value],
        ParamValue::Float2(values) => values.to_vec(),
        ParamValue::Float3(values) => values.to_vec(),
        ParamValue::Float4(values) => values.to_vec(),
    }
}
