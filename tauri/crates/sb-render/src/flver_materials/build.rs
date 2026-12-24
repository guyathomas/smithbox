//! Puts a material together: which shader it needs, with which constants, and what that needs of the vertices

use std::sync::Arc;

use sb_resources::material_definitions::{
    has_known_blend, shader_name, Blending, Customize, Deformer, MaterialDefinition, Surface, MAX_LAYERS,
};

use super::deform::Deform;
use super::shading::Shading;
use super::textures::Bindings;
use super::{customize_mode, dsr_specular, is_paint};
use super::{FlverMaterial, FlverShader, MaterialOptions, MaterialSource};
use crate::flver_geometry::{MeshNeeds, VertexFormat};
use crate::gpu_core::Constants;

// Above the UV set of the first layer
const LIT_AS_MODEL: u16 = 0x100;
const LIT_BY_ENVIRONMENT: u16 = 0x200;
const ENVIRONMENT_SPECULAR_SHIFT: u32 = 10;
const ENVIRONMENT_SHADOW_SHIFT: u32 = 12;
// Above that of the second
const HAS_MASK_TILING: u16 = 0x100;
const IS_MASK_BLEND: u16 = 0x200;
const IS_DOUBLE_FACE: u16 = 0x400;
// Above that of the third
const IS_OPACITY_BLEND: u16 = 0x100;
const IS_ALPHA_MASK: u16 = 0x200;

/// The number of the shaders' constant 14 for paint, after those of [`Customize`]
const PAINT: u32 = 10;

/// What a base under strands is on average. The shader makes up for it, also where there is no base.
const FUR_BASE: f32 = 1.0 / 4.55;

impl FlverMaterial {
    /// `definition` is what the MTD or MATBIN means that `source` names. In the games that have both the MATBIN goes first.
    pub fn new(
        source: &MaterialSource,
        definition: Option<Arc<MaterialDefinition>>,
        options: &MaterialOptions,
    ) -> Self {
        let own = definition.as_deref();
        if !options.has_textures {
            return Self::plain(source, definition);
        }

        let mut bindings = Bindings::new(source, own, options);
        let fur = own.and_then(|definition| definition.fur.as_ref());
        if let Some(fur) = fur {
            bindings.albedo_tint = fur.color;
            bindings.emissive_color[3] = fur.dither_width;
        }
        let mut shading = Shading::new(&bindings, own, bindings.albedo_tint);
        if fur.is_some_and(|fur| fur.base_type.is_none()) {
            shading.is_albedo_white = true;
            shading.diffuse[..3].iter_mut().for_each(|color| *color *= FUR_BASE);
        }

        let mut variant = Variant::new(&bindings, own, options);
        let fades = options.profile.has_vertex_alpha_opacity
            && options.fades
            && shading.blending == Blending::Opaque
            && variant.shader.vertex_format() != VertexFormat::Deform
            && !bindings.is_blended()
            && !bindings.has_opacity
            && fur.is_none()
            && shading.customize.is_none()
            && !own.is_some_and(|definition| is_paint(definition) || definition.reads_vertex_color())
            && !bindings.uses_lightmap;
        if fades {
            shading.blending = Blending::Alpha;
            shading.depth_write = false;
        }
        let is_metallic = options.profile.is_metallic
            && (bindings.uses_metallic || !bindings.is_taken(super::MaterialTexture::Specular(0)));

        let has_mask_entries = has_mask_entries(source, own);
        if !has_mask_entries {
            variant.mask_blend = false;
        }
        let deform = own.map(|definition| Deform::new(definition).reach(definition.deformer));
        let needs = MeshNeeds {
            format: variant.shader.vertex_format(),
            max_uv_sets: if fur.is_some_and(|fur| fur.third_uv) { 3 } else { 2 },
            third_uv: variant.third_uv,
            fade_uv: variant.fade_uv,
            blend_tex_coords: own
                .filter(|definition| definition.blend.is_some())
                .map_or([1, 0], |definition| [definition.blend_vertex_attribute, definition.blend_vertex_attribute2]),
            reads_vertex_color: fades || own.is_some_and(MaterialDefinition::reads_vertex_color),
            has_animation_column: own.is_some_and(|definition| definition.deformer == Deformer::VatFrame),
            is_laser: own.is_some_and(|definition| definition.laser.is_some()),
            reach: deform.unwrap_or(0.0),
        };

        let is_opacity_blend = variant.fade_uv.is_some();
        let mut uv_sets = uv_sets(&bindings, own);
        uv_sets[0] |= lighting(own, options);
        for (is, set, flag) in [
            (has_mask_entries, 1, HAS_MASK_TILING),
            (variant.mask_blend, 1, IS_MASK_BLEND),
            (own.is_some_and(|definition| definition.double_face), 1, IS_DOUBLE_FACE),
            (is_opacity_blend && has_mask_entries, 2, IS_OPACITY_BLEND),
            (own.is_some_and(|definition| definition.mask_alpha), 2, IS_ALPHA_MASK),
        ] {
            uv_sets[set] |= if is { flag } else { 0 };
        }

        let mut is_white = bindings.is_color_only;
        is_white[0] = shading.is_albedo_white;
        let constants = constants(&bindings, own, options, &shading, variant.shader, fades, is_metallic);
        Self {
            shader: variant.shader,
            constants,
            blending: shading.blending,
            depth_write: shading.depth_write,
            is_decal: own.is_some_and(|definition| definition.mesh_decal),
            needs,
            diffuse: shading.diffuse,
            customize: shading.customize,
            emissive_color: bindings.emissive_color,
            uv_sets,
            metallic_offsets: is_metallic.then_some(bindings.metallic_offsets),
            is_white,
            is_opacity_blend,
            mask_blend_intensity: variant.mask_blend.then(|| source.blend_mask_intensity.unwrap_or(1.0)),
            has_mask_entries,
            uses_lightmap: bindings.uses_lightmap,
            places: bindings.places,
            ..Self::plain(source, definition.clone())
        }
    }

    /// Without textures
    fn plain(source: &MaterialSource, definition: Option<Arc<MaterialDefinition>>) -> Self {
        let name = source.name.unwrap_or_default();
        let mask = name.strip_prefix('#').and_then(|name| name.get(..2));
        let mask = mask.filter(|mask| mask.bytes().all(|b| b.is_ascii_digit()));
        let paths = source.textures.iter().map(|texture| texture.path);
        let is_placeholder = |texture: &super::SourceTexture| {
            // An Elden Ring MATBIN can have a texture for what is only a placeholder in the FLVER
            let own = texture.r#type.and_then(|r#type| definition.as_deref()?.sampler(r#type));
            own.is_none_or(|sampler| sampler.path.is_empty()) && is_placeholder(texture.path)
        };
        let shader = FlverShader::Simple;
        Self {
            name: shader_name(source.mtd).to_owned(),
            own_name: source.name.map(str::to_owned),
            mask: mask.and_then(|mask| mask.parse().ok()),
            is_body_hair: name.to_ascii_lowercase().contains("_hairy"),
            has_low_detail_name: [name, source.mtd].into_iter().chain(paths).any(is_low_detail_name),
            has_only_placeholders: !source.textures.is_empty()
                && customize_mode(definition.as_deref()) == Customize::None
                && source.textures.iter().all(is_placeholder),
            definition,
            shader,
            constants: Constants::new(),
            blending: Blending::Opaque,
            depth_write: true,
            is_decal: false,
            needs: MeshNeeds { format: shader.vertex_format(), ..MeshNeeds::default() },
            diffuse: [1.0, 1.0, 1.0, 0.5],
            customize: None,
            animation_time: 0.0,
            emissive_color: [1.0, 1.0, 1.0, 0.0],
            uv_sets: [0; 4],
            metallic_offsets: None,
            is_white: [false; 4],
            is_opacity_blend: false,
            mask_blend_intensity: None,
            has_mask_entries: false,
            uses_lightmap: false,
            places: Default::default(),
        }
    }
}

struct Variant {
    shader: FlverShader,
    third_uv: usize,
    fade_uv: Option<usize>,
    /// The mask is weighed as the game does it
    mask_blend: bool,
}

impl Variant {
    fn new(bindings: &Bindings, definition: Option<&MaterialDefinition>, options: &MaterialOptions) -> Self {
        let of = |shader| Self { shader, third_uv: 0, fade_uv: None, mask_blend: false };
        let is_deformed = definition.is_some_and(super::has_deformer);
        let opacity = definition.filter(|_| bindings.has_opacity).and_then(opacity_uv_sets);
        let mask_blend = definition.and_then(|definition| definition.mask_blend.as_ref());
        if is_deformed || has_known_blend(definition) {
            of(if bindings.is_blended() { FlverShader::DeformBlend } else { FlverShader::Deform })
        } else if bindings.is_lightmap_third_uv && !bindings.has_blend_mask {
            of(FlverShader::BlendUv3)
        } else if let Some((third_uv, fade_uv)) = opacity {
            Self { third_uv, fade_uv: Some(fade_uv), ..of(FlverShader::BlendUv3) }
        } else if bindings.has_blend_mask {
            match mask_blend {
                // Its mask can have the fourth UV set
                Some(blend) => {
                    Self { third_uv: blend.mask_uv_index, mask_blend: true, ..of(FlverShader::BlendMaskUv3) }
                }
                None => of(FlverShader::BlendMask),
            }
        } else if bindings.is_blended()
            || has_second_uv_for_customize(definition)
            || (bindings.uses_lightmap && options.has_lightmaps)
        {
            of(FlverShader::Blend)
        } else {
            of(FlverShader::Standard)
        }
    }
}

/// The decal and the burn scar of a skin and the body of a face are on the second UV set
fn has_second_uv_for_customize(definition: Option<&MaterialDefinition>) -> bool {
    let slots = definition.and_then(|definition| definition.slots.as_ref());
    match customize_mode(definition) {
        Customize::Skin => slots.is_some_and(|slots| slots.decal.is_some() || slots.burn.is_some()),
        Customize::FaceGen => true,
        _ => false,
    }
}

/// The UV sets of an opacity's second texture and of the fade, which comes after those that the textures use. A set is the rank
/// of the MTD's UV number.
fn opacity_uv_sets(definition: &MaterialDefinition) -> Option<(usize, usize)> {
    let mut numbers: Vec<_> = definition.samplers.iter().map(|s| s.uv_number).filter(|number| *number > 0).collect();
    numbers.sort_unstable();
    numbers.dedup();
    let last = numbers.len().checked_sub(1)?;
    let mut samplers = definition.samplers.iter();
    let second = samplers.find(|sampler| sampler.r#type.to_ascii_lowercase().contains("opacitytexture2"));
    let set = second.and_then(|second| numbers.binary_search(&second.uv_number).ok());
    Some((set.unwrap_or(last.min(1)), numbers.len()))
}

/// Whether the entries of a blend are there only for the tiling of a mask, or for how it is weighed. They are where fur and the
/// colours of characters have something else.
fn has_mask_entries(source: &MaterialSource, definition: Option<&MaterialDefinition>) -> bool {
    let is_free = |d: &MaterialDefinition| {
        d.blend.is_none()
            && d.fur.is_none()
            && customize_mode(Some(d)) == Customize::None
            && !is_paint(d)
            && d.laser.is_none()
    };
    let named = |part: &str| {
        let types = source.textures.iter().filter_map(|texture| texture.r#type);
        types.filter(|r#type| r#type.to_ascii_lowercase().contains(part)).collect::<Vec<_>>()
    };
    definition.is_none_or(is_free)
        && (definition.is_some_and(|definition| definition.mask_blend.is_some())
            || definition.is_some() && !named("opacitytexture1").is_empty()
            || named("blendmask").into_iter().any(|r#type| source.tiling(r#type).is_some()))
}

/// The first layer reads the first UV set and the others the second, which is a copy of the first if there is only one
fn uv_sets(bindings: &Bindings, definition: Option<&MaterialDefinition>) -> [u16; MAX_LAYERS] {
    let mut sets = if has_known_blend(definition) { [0; 4] } else { [0, 1, 1, 1] };
    let Some(definition) = definition else { return sets };
    if let Some(fur) = &definition.fur {
        // The third set is in the second place of the vertices
        sets[0] = fur.base_second_uv.into();
        sets[1] = fur.third_uv.into();
        return sets;
    }
    // Where it is known which set the shader reads an albedo with, the layer has that one
    for (set, r#type) in sets.iter_mut().zip(bindings.albedo_types) {
        let sampler = r#type.and_then(|r#type| definition.sampler(r#type));
        if let Some(known) = sampler.and_then(|sampler| u16::try_from(sampler.uv_set).ok()) {
            *set = known;
        }
    }
    sets
}

/// Characters are lit by a set of lights of their own. In Demon's Souls the MTD says which light a material has.
fn lighting(definition: Option<&MaterialDefinition>, options: &MaterialOptions) -> u16 {
    if options.profile.has_material_lighting_type {
        if let Some(params) = definition.map(|definition| &definition.params) {
            match params.first("g_LightingType", 0.0) as i32 {
                1 => return LIT_AS_MODEL,
                3 => {
                    let specular = (params.first("g_EnvSpcSlotNo", 0.0) as i32).clamp(0, 3) as u16;
                    let shadow = params.first("g_ShadowPowMul", 0.8).clamp(0.0, 1.0);
                    let shadow = (shadow * 15.0).round_ties_even() as u16;
                    return LIT_BY_ENVIRONMENT
                        | specular << ENVIRONMENT_SPECULAR_SHIFT
                        | shadow << ENVIRONMENT_SHADOW_SHIFT;
                }
                _ => {}
            }
        }
    }
    if options.is_character {
        LIT_AS_MODEL
    } else {
        0
    }
}

fn constants(
    bindings: &Bindings,
    definition: Option<&MaterialDefinition>,
    options: &MaterialOptions,
    shading: &Shading,
    shader: FlverShader,
    fades: bool,
    is_metallic: bool,
) -> Constants {
    let has = |part: fn(&MaterialDefinition) -> bool| definition.is_some_and(part);
    let has_recipe = has(|definition| definition.blend.is_some());
    let mut constants = Constants::new().with(0, options.profile.game as u32);
    if bindings.is_blended() {
        constants = constants
            .with(1, bindings.blends_normal)
            .with(2, bindings.blends_specular)
            .with(3, bindings.blends_shininess)
            .with(4, bindings.layers.clamp(2, MAX_LAYERS) as u32)
            .with(5, has_known_blend(definition) && !has_recipe)
            .with(7, has_recipe);
    } else if shader == FlverShader::Blend {
        // One layer, which has all the weight
        constants = constants.with(4, 1);
    }

    let has_alpha_in_normal = has(|definition| definition.slots.as_ref().is_some_and(|slots| slots.alpha_from_normal));
    let customize = match &shading.customize {
        Some(_) => customize_mode(definition) as u32,
        None if has(is_paint) => PAINT,
        None => 0,
    };
    // 1: the colour of the vertices multiplies the albedo, 2: and their alpha the opacity, 3: only their alpha
    let vertex_color = match shading.blending {
        Blending::Alpha if has(|definition| definition.vertex_color) && !bindings.is_blended() => 2,
        _ if has(|definition| definition.vertex_color) => 1,
        _ if fades => 3,
        _ => 0,
    };
    let dsr_specular = dsr_specular(definition, options.profile.has_gloss_in_specular());
    let specular_scale = definition.filter(|_| dsr_specular != 0).map_or(1.0, |d| d.specular_map_scale);
    constants
        .with(6, shading.blending != Blending::Opaque)
        .with(8, has(|definition| definition.detail.is_some()))
        .with(9, has(|definition| definition.magma.is_some()))
        .with(10, definition.map_or(Surface::Standard, |definition| definition.surface) as u32)
        .with(11, shading.blending as u32)
        .with(12, is_metallic)
        .with(13, has_alpha_in_normal && bindings.is_taken(super::MaterialTexture::Normal(0)))
        .with(14, customize)
        .with(15, vertex_color)
        .with(16, dsr_specular)
        .with(17, specular_scale)
        .with(51, options.uv_scale == 1024.0)
        .with(60, definition.map_or(Deformer::None, |definition| definition.deformer) as u32)
}

/// Whether a path only fills a place: Dark Souls 3's `dummy128`, which no game comes with, or one of the flat `SYSTEX_Dummy`s. An
/// empty path is none, as the material can have one.
fn is_placeholder(path: &str) -> bool {
    let name = shader_name(path).to_ascii_lowercase();
    name == "dummy128" || name.starts_with("systex_dummy")
}

/// Whether a whole word of the name says so: `m30_00_low_hall_03_a` does, and `m30_00_lower_hall` doesn't
fn is_low_detail_name(path: &str) -> bool {
    let name = shader_name(path).to_ascii_lowercase();
    name.split(['_', ' ', '-', '#', '.']).any(|word| {
        let is_lod = word.strip_prefix("lod").is_some_and(|number| number.bytes().all(|b| b.is_ascii_digit()));
        is_lod || matches!(word, "low" | "lowpoly")
    })
}
