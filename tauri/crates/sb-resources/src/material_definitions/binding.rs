//! Where a material's textures go. The one place that decides it. Loading them is left to the caller.
//! `MaterialBinding` in C#.

use std::borrow::Cow;

use super::blend::BlendWeight;
use super::names::{self, contains_ignore_case, ALBEDO, METALLIC, NORMAL};
use super::{MaterialDefinition, ResolvedDetail, Sampler};

/// The most layers the renderer draws.
pub const MAX_LAYERS: usize = 4;

/// What the renderer does with one texture of a material.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextureUse {
    /// Bound nowhere, see [`TextureRoute::reason`].
    Dropped,
    Albedo,
    Normal,
    /// A specular color map (DS3, Sekiro, Bloodborne).
    Specular,
    Shininess,
    /// In the specular slot (Elden Ring and later).
    Metallic,
    Emissive,
    BlendMask,
    BlendDetailMask,
    /// DS3's `g_DOLTexture`: the textures are the map's, so only the material is marked.
    Lightmap,
    MagmaGlow,
    OverlayAlbedo,
    OverlayNormal,
    WaterNormal,
    FurAlbedo,
    FurNormal,
    /// The finer normal of snow, in the second normal slot.
    SnowNormal,
    /// The height of snow or water, in the third normal slot.
    LayeredHeight,
    /// A shader graph's OpacityTexture (DS3's `Fujir_*_OpacityBlend`: `OpacityTexture1` layer 0, `OpacityTexture2` layer 1),
    /// whose red multiplies the alpha. In the slots of the blend mask and its detail mask.
    Opacity,
    /// Of an AC6 paint material's recipe: mask, base, camo or a layer's.
    Paint,
    /// Of an AC6 energy effect's recipe.
    Laser,
}

/// Where a texture goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextureRoute {
    pub r#use: TextureUse,
    pub layer: usize,
    /// The texture is loaded from the definition before the material's own textures are gone through, so nothing more is
    /// to be done for it then.
    pub loaded_elsewhere: bool,
    pub from_known_layers: bool,
    /// Why it is dropped, for tools.
    pub reason: Cow<'static, str>,
}

impl TextureRoute {
    fn to(r#use: TextureUse, layer: usize) -> Self {
        Self { r#use, layer, loaded_elsewhere: false, from_known_layers: false, reason: Cow::Borrowed("") }
    }

    fn elsewhere(r#use: TextureUse, layer: usize) -> Self {
        Self { loaded_elsewhere: true, ..Self::to(r#use, layer) }
    }

    fn drop(reason: impl Into<Cow<'static, str>>) -> Self {
        Self { reason: reason.into(), ..Self::to(TextureUse::Dropped, 0) }
    }
}

/// Whether the renderer knows how to weigh the layers of this material. Otherwise only its first layer is shown, since
/// blending by the wrong weights looks worse than not blending.
pub fn has_known_blend(definition: Option<&MaterialDefinition>) -> bool {
    definition.is_some_and(|definition| match definition.blend_weight {
        BlendWeight::Recipe => true,
        BlendWeight::TexCoord1X => definition.blend_layers.len() == 2,
        BlendWeight::Unknown => false,
    })
}

/// The type of the metallic map of a material that is drawn without known layers: the bottom layer's (the lowest numbered
/// that has a file), as the blend recipes don't say which layer the others belong to.
///
/// `flver_has_file` says whether the FLVER's material gives a path for a type.
pub fn choose_metallic(definition: Option<&MaterialDefinition>, flver_has_file: impl Fn(&str) -> bool) -> Option<&str> {
    let maps = definition?.metallic_maps().filter(|map| !map.path.is_empty() || flver_has_file(&map.r#type));
    maps.min_by_key(|map| (map.suffix.max(0), map.slot)).map(|map| map.r#type.as_str())
}

/// Where a texture of a material goes.
///
/// `texture_type` is what the FLVER calls it, which is the type of the material's sampler. `metallic_type` is what
/// [`choose_metallic`] picked. `gloss_in_specular` is for DS1R and DS2, which keep their gloss in the specular slot.
pub fn route(
    definition: Option<&MaterialDefinition>,
    texture_type: Option<&str>,
    metallic_type: Option<&str>,
    gloss_in_specular: bool,
) -> TextureRoute {
    let sampler = texture_type.and_then(|name| definition?.sampler(name));
    if let (Some(definition), Some(name)) = (definition, texture_type) {
        if let Some(route) = route_of_parts(definition, name, sampler) {
            return route;
        }
    }
    route_by_name(definition, texture_type, sampler, metallic_type, gloss_in_specular)
}

/// Routes by what the definition says about its textures: one that a part of it names goes to that part.
fn route_of_parts(definition: &MaterialDefinition, name: &str, sampler: Option<&Sampler>) -> Option<TextureRoute> {
    use TextureRoute as Route;
    use TextureUse as Use;
    let is = |r#type: &Option<String>| r#type.as_deref() == Some(name);
    let role = sampler.map(|sampler| sampler.role.as_str());
    let is_layer_role = matches!(role, Some(ALBEDO | NORMAL));

    // A recipe that binds everything: the own albedo and normal as layer 0, and the rest for the paint
    if let Some(paint) = &definition.paint {
        let others = [&paint.mask_type, &paint.base_type, &paint.base_normal_type, &paint.camo_type];
        let mut others = others.into_iter().chain(&paint.layer_albedo_types).chain(&paint.layer_normal_types);
        return Some(if is(&paint.albedo_type) {
            Route::elsewhere(Use::Albedo, 0)
        } else if is(&paint.normal_type) {
            Route::elsewhere(Use::Normal, 0)
        } else if others.any(is) {
            Route::elsewhere(Use::Paint, 0)
        } else {
            Route::drop("a texture the paint recipe doesn't use")
        });
    }
    if let Some(laser) = &definition.laser {
        return Some(if laser.types.values().any(is) {
            Route::elsewhere(Use::Laser, 0)
        } else {
            Route::drop("a texture the laser recipe doesn't use")
        });
    }
    if definition.magma.as_ref().is_some_and(|magma| magma.texture_type == name) {
        return Some(Route::elsewhere(Use::MagmaGlow, 0));
    }
    // A mask whose red is the glow
    if is(&definition.emissive_mask_type) {
        return Some(Route::to(Use::Emissive, 0));
    }

    if let Some(detail) = &definition.detail {
        // The stack's layers are 1 up. Their weight map is the base normal, which is loaded a second time for it and so is
        // still routed as itself below. The back face's come after the most layers a stack has
        let pairs = [(0, &detail.albedo_type, &detail.normal_type)].into_iter();
        let stack = detail.stack.iter().enumerate().map(|(i, layer)| (i + 1, &layer.albedo_type, &layer.normal_type));
        let back = (ResolvedDetail::MAX_STACK_LAYERS + 1, &detail.back_albedo_type, &detail.back_normal_type);
        for (layer, albedo, normal) in pairs.chain(stack).chain([back]) {
            if is(albedo) {
                return Some(Route::elsewhere(Use::OverlayAlbedo, layer));
            }
            if is(normal) {
                return Some(Route::elsewhere(Use::OverlayNormal, layer));
            }
        }
    }

    // All normals of water end the same, and the last would replace the one that was chosen
    if let Some(water) = &definition.water {
        if definition.surface_type.is_some() && role.is_some_and(names::is_normal_role) {
            return Some(if is(&definition.surface_type) || is(&water.detail_type) {
                Route::elsewhere(Use::WaterNormal, 0)
            } else {
                Route::drop("a water normal the water recipe doesn't use")
            });
        }
    }
    // Snow's own normal is the third, the second is the snow's, and the first is the height of the cover. None are layers
    if let Some(snow) = &definition.snow {
        if is(&snow.normal_type) {
            return Some(Route::to(Use::Normal, 0));
        }
        if is(&snow.detail_type) {
            return Some(Route::elsewhere(Use::SnowNormal, 0));
        }
        if is(&snow.height_type) {
            return Some(Route::elsewhere(Use::LayeredHeight, 0));
        }
    }
    if definition.reflect_water.as_ref().is_some_and(|water| is(&water.height_type)) {
        return Some(Route::elsewhere(Use::LayeredHeight, 0));
    }

    if let Some(fur) = &definition.fur {
        // The masked layer: the mask in the blend mask's slot and the texture in the third albedo slot, which fur has no
        // other use for
        if is(&fur.mask_type) {
            return Some(Route::elsewhere(Use::BlendMask, 0));
        }
        if is(&fur.masked_type) {
            return Some(Route::elsewhere(Use::FurAlbedo, 2));
        }
        if is_layer_role {
            return Some(if is(&fur.base_type) || fur.strand_type == name {
                Route::elsewhere(Use::FurAlbedo, 0)
            } else if is(&fur.base_normal_type) || is(&fur.strand_normal_type) {
                Route::elsewhere(Use::FurNormal, 0)
            } else {
                Route::drop("a fur texture the fur recipe doesn't use")
            });
        }
    }

    if !has_known_blend(Some(definition)) {
        return None;
    }
    if let Some(blend) = &definition.blend {
        if is(&blend.mask_type) {
            return Some(Route::elsewhere(Use::BlendMask, 0));
        }
        if is(&blend.detail_type) {
            return Some(Route::elsewhere(Use::BlendDetailMask, 0));
        }
        if let Some(layer) = blend.layer_detail_types.iter().position(is) {
            return Some(Route::elsewhere(Use::BlendDetailMask, layer + 1));
        }
    }
    for (layer, textures) in definition.blend_layers.iter().enumerate() {
        let r#use = if is(&textures.albedo) {
            Use::Albedo
        } else if is(&textures.normal) {
            Use::Normal
        } else {
            continue;
        };
        let loaded_elsewhere = definition.blend.is_some();
        return Some(Route { loaded_elsewhere, from_known_layers: true, ..Route::to(r#use, layer) });
    }
    // Anything else in the role of a layer would take that layer's slot
    is_layer_role.then(|| Route::drop("a layer the blend doesn't use"))
}

/// Routes by the name of the texture and the role in it.
fn route_by_name(
    definition: Option<&MaterialDefinition>,
    texture_type: Option<&str>,
    sampler: Option<&Sampler>,
    metallic_type: Option<&str>,
    gloss_in_specular: bool,
) -> TextureRoute {
    use TextureRoute as Route;
    use TextureUse as Use;

    // DS3's lightmaps, g_DOLTexture and g_DOLTexture2: their textures are the map's, found per part
    if texture_type.is_some_and(|name| contains_ignore_case(name, "DOLTexture")) {
        return Route::elsewhere(Use::Lightmap, 0);
    }
    // Only what follows the slot says what this is: the rest is the shader's name, which can be M[...]_Emissive_Glow,
    // M[...][Ov_N_AlbedoMask_MetallicMask] or C[Fur]_Albedo_FallOff. The older games' g_ names have no slot, so for them
    // this is the whole name
    let name = texture_type.map_or("G_DIFFUSE".to_owned(), |name| after_slot(name).to_ascii_uppercase());
    if name.contains("EMISSIVE") {
        return Route::to(Use::Emissive, 0);
    }
    let role = sampler.map(|sampler| (sampler.role.as_str(), sampler.suffix));
    if let (Some(definition), Some((METALLIC, _))) = (definition, role) {
        return route_metallic(definition, texture_type, metallic_type);
    }

    // The hit damage effect's normal (DS3's DamageNormal, SYSTEX_DummyDamagedNormal) is no surface normal. It comes before
    // NormalMap_0, so it took the normal slot: noise for normals, and a blue of 1, full gloss
    if name.contains("DAMAGENORMAL") || name.contains("DAMAGEDNORMAL") {
        return Route::drop("the hit damage effect's normal");
    }

    // A mask blend without a recipe whose layers are told apart only by the number that ends the role (SDT's
    // WallTest_dobei: AlbedoMap_0 and AlbedoMap_1, NormalMap_0 and NormalMap_2). Each is the layer of its number's rank
    // among those of its role. By name they were all the bottom layer, and the second, which the mask still weighs in, was
    // left the gray default
    if let (Some(definition), Some((role @ (ALBEDO | NORMAL), suffix @ 0..))) = (definition, role) {
        if blends_by_mask(definition) {
            let numbered = definition.samplers.iter().filter(|s| s.role == role && s.suffix >= 0);
            let mut below: Vec<_> = numbered.map(|s| s.suffix).filter(|other| *other < suffix).collect();
            below.sort_unstable();
            below.dedup();
            return if below.len() < MAX_LAYERS {
                Route::to(if role == ALBEDO { Use::Albedo } else { Use::Normal }, below.len())
            } else {
                Route::drop("a layer above the layers drawn")
            };
        }
    }

    if let Some(layer) = albedo_layer(&name) {
        return Route::to(Use::Albedo, layer);
    }
    if let Some(layer) = match_layer(&name, ["G_BUMPMAPTEXTURE", "G_BUMPMAP"], "NORMAL_", "NORMAL") {
        return Route::to(Use::Normal, layer);
    }
    if let Some(layer) = match_layer(&name, ["G_SPECULARTEXTURE", "G_SPECULAR"], "SPECULAR_", "SPECULAR") {
        // These games keep their gloss in the specular slot, which the shader reads as shininess
        return Route::to(if gloss_in_specular { Use::Shininess } else { Use::Specular }, layer);
    }
    if let Some(layer) = match_layer(&name, ["G_SHININESSTEXTURE", "G_SHININESS"], "SHININESS", "SHININESS") {
        return Route::to(Use::Shininess, layer);
    }

    // DS3's SAT shaders (SAT_Equip, SAT_MultiBlend2_*_Equip): ReflectanceMap is the _r specular color map, the texture that
    // GXFlver materials call g_SpecularTexture. Its number is the layer, which only counts where the layers are weighed:
    // otherwise only the bottom layer is drawn, as with metallic maps
    if let Some(("ReflectanceMap", suffix)) = role {
        let layer = usize::try_from(suffix).unwrap_or(0);
        return if layer > 0 && !has_known_blend(definition) {
            Route::drop("a reflectance map of a layer above the bottom one")
        } else if layer < MAX_LAYERS {
            Route::to(Use::Specular, layer)
        } else {
            Route::drop("a reflectance map above the layers drawn")
        };
    }

    if name.contains("BLENDMASK") {
        // A mask with nothing above the first layer has no layer to blend to: the BlendMask of DS3's SAT_Equip is the burn
        // effect's (SYSTEX_DummyBurn_m), which blended the armor into the empty second layer's white
        return if definition.is_some_and(|definition| !has_upper_albedo(definition)) {
            Route::drop("a blend mask of a material with one layer")
        } else {
            Route::to(Use::BlendMask, 0)
        };
    }

    // The two opacities of a material without a blend recipe, as the slots they go in are a recipe's. The single
    // OpacityTexture of the SAT character blends is weighed otherwise, and stays dropped
    if definition.is_none_or(|definition| definition.blend.is_none()) {
        if name.contains("OPACITYTEXTURE2") {
            return Route::to(Use::Opacity, 1);
        }
        if name.contains("OPACITYTEXTURE1") {
            return Route::to(Use::Opacity, 0);
        }
    }

    match role {
        None => Route::drop("no sampler of the material has this type"),
        Some((role, _)) => Route::drop(format!("no route for the role {role}")),
    }
}

/// Elden Ring and later are metallic: the red of a MetallicMap is how much of a metal the surface is, and the shader works
/// F0 out from it and the albedo. Where the layers are known each has its own, otherwise only the bottom one is used.
fn route_metallic(
    definition: &MaterialDefinition,
    texture_type: Option<&str>,
    metallic_type: Option<&str>,
) -> TextureRoute {
    let layers = &definition.blend_layers;
    let per_layer = has_known_blend(Some(definition)) && layers.iter().any(|layer| layer.metallic.is_some());
    let layer = if per_layer {
        layers.iter().position(|layer| layer.metallic.as_deref() == texture_type)
    } else {
        (texture_type == metallic_type).then_some(0)
    };
    match layer.filter(|layer| *layer < MAX_LAYERS) {
        Some(layer) => TextureRoute { from_known_layers: per_layer, ..TextureRoute::to(TextureUse::Metallic, layer) },
        None if per_layer => TextureRoute::drop("a metallic map no layer pairs with"),
        None => TextureRoute::drop("a metallic map of a layer above the bottom one"),
    }
}

/// The part of a name from its last `Texture2D_` on, without its first letter: the C# looks for the start and adds one,
/// which gives the whole name where there is none.
fn after_slot(name: &str) -> &str {
    name.rfind("Texture2D_").map_or(name, |at| &name[at + 1..])
}

/// Whether the layers are weighed by a texture of the material's own: a blend mask with a layer above the first to blend to.
fn blends_by_mask(definition: &MaterialDefinition) -> bool {
    definition.samplers.iter().any(|s| contains_ignore_case(&s.role, "BlendMask")) && has_upper_albedo(definition)
}

/// Whether any sampler is an albedo above the first layer, by the number of its role (`AlbedoMap_1`) or by its name
/// (`g_DiffuseTexture2`, `Albedo_2`).
fn has_upper_albedo(definition: &MaterialDefinition) -> bool {
    definition.samplers.iter().any(|sampler| {
        (sampler.role == ALBEDO && sampler.suffix >= 1)
            || albedo_layer(&after_slot(&sampler.r#type).to_ascii_uppercase()).is_some_and(|layer| layer >= 1)
    })
}

fn albedo_layer(name: &str) -> Option<usize> {
    match_layer(name, ["G_DIFFUSETEXTURE", "G_DIFFUSE"], "ALBEDO_", "ALBEDO")
}

/// The layer, from 0, a name in capitals refers to. The first has no number, the layers after it are numbered 2, 3 and 4.
/// DES and DS1 put an underscore before the number (`g_Diffuse_2` of their `[M]` materials).
fn match_layer(name: &str, exact: [&str; 2], contains_prefix: &str, contains: &str) -> Option<usize> {
    let is_number = |text: &str, number: u8| text.as_bytes() == [number];
    for layer in (2..=MAX_LAYERS as u8).rev() {
        let number = b'0' + layer;
        let numbered = exact.iter().filter_map(|exact| name.strip_prefix(exact)).any(|rest| is_number(rest, number))
            || name
                .strip_prefix(exact[1])
                .and_then(|rest| rest.strip_prefix('_'))
                .is_some_and(|rest| is_number(rest, number))
            || name
                .match_indices(contains_prefix)
                .any(|(at, _)| name.as_bytes().get(at + contains_prefix.len()) == Some(&number));
        if numbered {
            return Some(usize::from(layer) - 1);
        }
    }
    (exact.contains(&name) || name.contains(contains)).then_some(0)
}
