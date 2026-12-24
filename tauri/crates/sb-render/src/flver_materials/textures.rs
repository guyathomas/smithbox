//! Which file goes into which place of a material

use std::collections::BTreeMap;

use sb_project::locators::resource_name::normalize;
use sb_resources::material_definitions::{
    choose_metallic, route, Customize, Deformer, MaterialDefinition, ResolvedDetail, ResolvedFur, ResolvedLaser,
    ResolvedPaint, ResolvedSlots, Source, Surface, TextureUse, MAX_LAYERS,
};

use super::{customize_mode, dsr_specular, is_paint, MaterialOptions, MaterialSource, MaterialTexture};
use MaterialTexture as Place;

/// The textures of an energy effect, as its recipe calls them, in the order of [`MaterialTexture::Laser`]
pub(super) const LASER_ROLES: [&str; 7] = ["Edge", "Core", "Distort", "Flow", "Mask", "Extra", "Displace"];

/// A place of a material and how its texture is read
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Bound {
    /// The name in the pool. It is empty if neither the model nor the material names a file, and `None` where the texture is only
    /// known at run time.
    pub name: Option<String>,
    pub tiling: [f32; 2],
    /// How far its UVs move each second
    pub scroll: [f32; 2],
}

impl Default for Bound {
    fn default() -> Self {
        Self { name: None, tiling: [1.0; 2], scroll: [0.0; 2] }
    }
}

/// What the textures of a material say about how it is shaded
#[derive(Debug, Default)]
pub(super) struct Bindings<'a> {
    definition: Option<&'a MaterialDefinition>,
    source: Option<&'a MaterialSource<'a>>,
    has_matbin_texture_paths: bool,
    pub places: BTreeMap<Place, Bound>,
    /// The highest layer that has a texture, from 1
    pub layers: usize,
    pub has_blend_mask: bool,
    /// Whether these are different in each layer
    pub blends_normal: bool,
    pub blends_specular: bool,
    pub blends_shininess: bool,
    /// Whether the specular places have metallic maps
    pub uses_metallic: bool,
    pub metallic_offsets: [f32; MAX_LAYERS],
    /// The type of each layer's albedo, which says the UV set of the layer
    pub albedo_types: [Option<&'a str>; MAX_LAYERS],
    /// The layers that are only a colour
    pub is_color_only: [bool; MAX_LAYERS],
    pub has_opacity: bool,
    pub uses_lightmap: bool,
    /// The lightmap of Demon's Souls is read by the third UV set, as two layers have the first
    pub is_lightmap_third_uv: bool,
    pub albedo_tint: [f32; 3],
    /// `w` is -1 if the red of the texture is the glow
    pub emissive_color: [f32; 4],
}

/// The scale of a texture in the FLVER, if it says anything. 1 is what most have, and 0 would leave one pixel of the texture.
fn own_tiling([u, v]: [f32; 2]) -> Option<[f32; 2]> {
    ([u, v] != [1.0; 2] && u != 0.0 && v != 0.0 && u.is_finite() && v.is_finite()).then_some([u, v])
}

impl MaterialSource<'_> {
    /// Dark Souls 2 has the tiling of its textures here, and it goes before the material's. The other games have 1.
    pub(super) fn tiling(&self, r#type: &str) -> Option<[f32; 2]> {
        let own = self.textures.iter().rev().filter(|texture| texture.r#type == Some(r#type));
        own.filter_map(|texture| own_tiling(texture.scale)).next()
    }

    fn path(&self, r#type: &str) -> &str {
        let own = self.textures.iter().rev().find(|texture| texture.r#type == Some(r#type));
        own.map_or("", |texture| texture.path)
    }
}

/// Finds the texture of a MATBIN that a FLVER means, though it calls it by another name: the numbers in it can differ
/// (`Mb2` and `Mb3`, `1Mask` and `2Mask`)
fn similar_type(own: &str, wanted: &str) -> bool {
    let end = |name: &str| name.split("__").nth(1).map(str::to_owned);
    let is_same_end = end(own).is_some() && end(own) == end(wanted);
    let both = |old: &str, map: &str| (wanted == old || wanted.contains(map)) && own.contains(map);
    is_same_end || both("g_DiffuseTexture", "AlbedoMap") || both("g_BumpmapTexture", "NormalMap")
}

impl<'a> Bindings<'a> {
    pub fn new(
        source: &'a MaterialSource<'a>,
        definition: Option<&'a MaterialDefinition>,
        options: &MaterialOptions,
    ) -> Self {
        let mut bindings = Self {
            definition,
            source: Some(source),
            has_matbin_texture_paths: options.profile.has_matbin_texture_paths,
            layers: 1,
            albedo_tint: [1.0; 3],
            emissive_color: [1.0, 1.0, 1.0, 0.0],
            ..Self::default()
        };
        let metallic = choose_metallic(definition, |r#type| !source.path(r#type).is_empty());
        if let Some(definition) = definition {
            bindings.bind_definition(definition);
        }
        for texture in &source.textures {
            bindings.bind_texture(texture.r#type, texture.path, metallic, options);
        }
        if options.profile.has_des_materials && options.has_lightmaps {
            bindings.bind_des_lightmap(source);
        }
        if let Some(definition) = definition {
            bindings.bind_deformer(definition);
            // A model doesn't always list the lightmaps, as it has no paths for them
            let mut samplers = definition.samplers.iter();
            let is_lightmap =
                |r#type: &str| r#type.as_bytes().windows(10).any(|part| part.eq_ignore_ascii_case(b"DOLTexture"));
            bindings.uses_lightmap |= samplers.any(|sampler| is_lightmap(&sampler.r#type));
        }
        bindings
    }

    pub fn is_blended(&self) -> bool {
        self.layers > 1 || self.has_blend_mask
    }

    /// Whether a file was found for a place, or at least looked for
    pub fn is_taken(&self, place: Place) -> bool {
        self.places.get(&place).is_some_and(|bound| bound.name.is_some())
    }

    /// Puts a texture into a place that has none yet. Without a path it is the material's.
    fn bind(&mut self, place: Place, r#type: Option<&str>, path: &str) {
        let mut path = path;
        let mut found = r#type;
        let sampler = |r#type: Option<&str>| r#type.and_then(|r#type| self.definition?.sampler(r#type));
        if !path.is_empty() {
            // The models of The Duskbloods only give the paths of albedos, and most of those are of the normal
            let is_matbin = self.definition.is_some_and(|definition| definition.source == Source::Matbin);
            if let Some(sampler) = sampler(r#type).filter(|sampler| !sampler.path.is_empty()) {
                if self.has_matbin_texture_paths && is_matbin {
                    path = &sampler.path;
                }
            }
        } else if let Some(definition) = self.definition {
            let similar = || {
                let wanted = r#type.filter(|_| definition.source == Source::Matbin)?;
                definition.samplers.iter().find(|sampler| similar_type(&sampler.r#type, wanted))
            };
            let Some(sampler) = sampler(r#type).or_else(similar).filter(|sampler| !sampler.path.is_empty()) else {
                return;
            };
            path = &sampler.path;
            found = Some(&sampler.r#type);
        }

        if !self.is_taken(place) {
            let name = normalize(path);
            self.read_sampler(place, found, r#type);
            self.places.entry(place).or_default().name = Some(name);
        }
    }

    /// Takes over what a sampler says about its texture. `own_type` is what the FLVER calls it.
    fn read_sampler(&mut self, place: Place, r#type: Option<&str>, own_type: Option<&str>) {
        let sampler = r#type.and_then(|r#type| self.definition?.sampler(r#type));
        let own_tiling = own_type.and_then(|r#type| self.source?.tiling(r#type));
        if sampler.is_none() && own_tiling.is_none() {
            return;
        }
        let bound = self.places.entry(place).or_default();
        bound.tiling = own_tiling.or(sampler.map(|sampler| sampler.tiling)).unwrap_or([1.0; 2]);
        bound.scroll = sampler.map_or([0.0; 2], |sampler| sampler.scroll);

        let color = sampler.and_then(|sampler| sampler.color);
        match (place, color) {
            // The game doesn't let it be over 1, other than the colour of light
            (Place::Albedo(0), Some(color)) => self.albedo_tint = color.map(at_most_one),
            (Place::Emissive, Some([r, g, b])) => self.emissive_color = [r, g, b, 0.0],
            _ => {}
        }
        let mask = self.definition.and_then(|definition| definition.emissive_mask_type.as_deref());
        if place == Place::Emissive && mask.is_some() && mask == r#type {
            self.emissive_color[3] = -1.0;
        }
    }

    /// One that the definition names, with the path that the FLVER has for it, if any
    fn bind_named(&mut self, place: Place, r#type: Option<&str>) {
        if let Some(r#type) = r#type {
            let path = self.source.map_or("", |source| source.path(r#type));
            self.bind(place, Some(r#type), path);
        }
    }

    /// One that the definition names, with the material's own path
    fn bind_own(&mut self, place: Place, r#type: Option<&str>) {
        if r#type.is_some() {
            self.bind(place, r#type, "");
        }
    }

    /// One that the definition names, with the FLVER's path if the material has none
    fn bind_own_first(&mut self, place: Place, r#type: Option<&str>) {
        let sampler = r#type.and_then(|r#type| self.definition?.sampler(r#type));
        if sampler.is_none_or(|sampler| sampler.path.is_empty()) {
            self.bind_named(place, r#type);
        } else {
            self.bind_own(place, r#type);
        }
    }

    /// The textures that the definition knows by name. A FLVER doesn't always list them, or calls them something else. Where it
    /// has a path that goes first: pieces of terrain share a material, and each has its own mask.
    fn bind_definition(&mut self, definition: &'a MaterialDefinition) {
        if let Some(paint) = definition.paint.as_ref().filter(|_| is_paint(definition)) {
            return self.bind_paint(paint);
        }
        if let Some(laser) = &definition.laser {
            return self.bind_laser(laser);
        }
        if let Some(slots) = &definition.slots {
            self.bind_slots(slots, customize_mode(Some(definition)));
        }

        // The samplers of an MTD have no paths, so its textures are the FLVER's
        let unnamed = |r#type: &Option<String>| {
            let sampler = r#type.as_deref().and_then(|r#type| definition.sampler(r#type));
            sampler.is_some_and(|sampler| sampler.path.is_empty())
        };
        let is_water = definition.surface == Surface::Water;
        let place = if is_water { Place::Normal(0) } else { Place::Albedo(0) };
        if is_water && unnamed(&definition.surface_type) {
            self.bind_named(place, definition.surface_type.as_deref());
        } else {
            self.bind_own(place, definition.surface_type.as_deref());
        }
        if let Some(fur) = &definition.fur {
            self.bind_fur(fur);
        }
        if let Some(water) = &definition.water {
            if unnamed(&water.detail_type) {
                self.bind_named(Place::Normal(1), water.detail_type.as_deref());
            } else {
                self.bind_own(Place::Normal(1), water.detail_type.as_deref());
            }
        }
        // A finer normal, and the height the cover is found from or that water waves by
        let snow = definition.snow.as_ref();
        self.bind_named(Place::Normal(1), snow.and_then(|snow| snow.detail_type.as_deref()));
        let water = definition.reflect_water.as_ref().and_then(|water| water.height_type.as_deref());
        self.bind_named(Place::Normal(2), snow.and_then(|snow| snow.height_type.as_deref()).or(water));
        self.bind_own(Place::Magma, definition.magma.as_ref().map(|magma| magma.texture_type.as_str()));
        if let Some(detail) = &definition.detail {
            self.bind_detail(detail);
        }
        if definition.blend.is_some() {
            self.bind_blend(definition);
        }
    }

    fn bind_paint(&mut self, paint: &'a ResolvedPaint) {
        self.bind_own(Place::Albedo(0), paint.albedo_type.as_deref());
        self.bind_own(Place::Normal(0), paint.normal_type.as_deref());
        self.bind_own(Place::PaintMask, paint.mask_type.as_deref());
        self.bind_own(Place::PaintCamo, paint.camo_type.as_deref());
        self.bind_own(Place::PaintBase, paint.base_type.as_deref());
        self.bind_own(Place::PaintBaseNormal, paint.base_normal_type.as_deref());
        for (layer, (albedo, normal)) in (0..).zip(paint.layer_albedo_types.iter().zip(&paint.layer_normal_types)) {
            self.bind_own(Place::PaintLayerAlbedo(layer), albedo.as_deref());
            self.bind_own(Place::PaintLayerNormal(layer), normal.as_deref());
        }
        self.albedo_types[0] = paint.albedo_type.as_deref();
        self.uses_metallic = true;
    }

    fn bind_laser(&mut self, laser: &ResolvedLaser) {
        for (number, role) in (0..).zip(LASER_ROLES) {
            self.bind_own(Place::Laser(number), laser.texture_type(role));
        }
    }

    /// The first texture of a role can be an overlay, such as beard stubble before the skin, so these come before the others
    fn bind_slots(&mut self, slots: &ResolvedSlots, mode: Customize) {
        self.bind_own(Place::Albedo(0), slots.albedo_type.as_deref());
        self.bind_own(Place::Normal(0), slots.normal_type.as_deref());
        if mode != Customize::None {
            self.bind_own(Place::CustomizeMask, slots.mask_type.as_deref());
        }
        match mode {
            Customize::FaceGen => self.bind_named(Place::CustomizeSecond, slots.body_type.as_deref()),
            Customize::EyePatch => self.bind_own(Place::CustomizeSecond, slots.detail_type.as_deref()),
            Customize::Eye => self.bind_own(Place::CustomizeSecond, slots.height_type.as_deref()),
            Customize::Skin => {
                self.bind_own(Place::CustomizeSecond, slots.stubble_type.as_deref());
                if let Some(decal) = &slots.decal {
                    self.bind_own(Place::DecalMask, decal.mask_type.as_deref());
                    // The decal itself is the face's
                    self.read_sampler(Place::Decal, decal.texture_type.as_deref(), None);
                }
                if let Some(burn) = &slots.burn {
                    self.bind_own(Place::Burn, Some(&burn.albedo_type));
                    self.bind_own(Place::BurnNormal, Some(&burn.normal_type));
                }
                if let Some(makeup) = &slots.makeup {
                    for (number, r#type) in (0..).zip(&makeup.mask_types) {
                        self.bind_own(Place::MakeupMask(number), r#type.as_deref());
                    }
                }
            }
            _ => {}
        }
    }

    fn bind_fur(&mut self, fur: &ResolvedFur) {
        self.bind_own_first(Place::Albedo(0), fur.base_type.as_deref());
        self.bind_own_first(Place::Albedo(1), Some(&fur.strand_type));
        self.bind_own_first(Place::Normal(0), fur.base_normal_type.as_deref());
        self.bind_own_first(Place::Normal(1), fur.strand_normal_type.as_deref());
        if fur.mask_type.is_some() && fur.masked_type.is_some() {
            self.bind_named(Place::Albedo(2), fur.masked_type.as_deref());
            self.bind_named(Place::BlendMask, fur.mask_type.as_deref());
        }
        // Only the shaders that blend have a second UV set
        self.layers = 2;
    }

    fn bind_detail(&mut self, detail: &ResolvedDetail) {
        self.bind_named(Place::DetailAlbedo, detail.albedo_type.as_deref());
        self.bind_named(Place::DetailNormal, detail.normal_type.as_deref());
        if detail.has_stack_entries() {
            self.bind_named(Place::StackWeight, detail.stack_weight_type.as_deref());
            let layers = detail.stack.iter().map(|layer| (&layer.albedo_type, &layer.normal_type));
            for (number, (albedo, normal)) in (0..).zip(layers) {
                self.bind_named(Place::StackAlbedo(number), albedo.as_deref());
                self.bind_named(Place::StackNormal(number), normal.as_deref());
            }
            self.bind_named(Place::StackAlbedo(Place::STACK_BACK), detail.back_albedo_type.as_deref());
            self.bind_named(Place::StackNormal(Place::STACK_BACK), detail.back_normal_type.as_deref());
        }
    }

    fn bind_blend(&mut self, definition: &'a MaterialDefinition) {
        for (layer, (number, textures)) in (0..).zip(definition.blend_layers.iter().enumerate()).take(MAX_LAYERS) {
            if textures.albedo.is_some() {
                self.bind_named(Place::Albedo(layer), textures.albedo.as_deref());
                self.albedo_types[number] = self.albedo_types[number].or(textures.albedo.as_deref());
            } else if textures.color_only {
                self.is_color_only[number] = true;
            }
            if textures.normal.is_some() {
                self.bind_named(Place::Normal(layer), textures.normal.as_deref());
                self.blends_normal = true;
            }
        }
        self.layers = definition.blend_layers.len();

        let Some(blend) = &definition.blend else { return };
        self.bind_named(Place::BlendMask, blend.mask_type.as_deref());
        self.bind_named(Place::DetailMask, blend.detail_type.as_deref());
        for (layer, r#type) in (0..).zip(&blend.layer_detail_types) {
            self.bind_named(Place::LayerDetailMask(layer), r#type.as_deref());
        }
    }

    /// One of the textures the FLVER lists. Those that the definition brought are there already.
    fn bind_texture(&mut self, r#type: Option<&'a str>, path: &str, metallic: Option<&str>, options: &MaterialOptions) {
        let is_gloss = options.profile.has_gloss_in_specular();
        let route = route(self.definition, r#type, metallic, is_gloss);
        if route.loaded_elsewhere {
            self.uses_lightmap |= route.r#use == TextureUse::Lightmap;
            return;
        }
        let number = route.layer;
        let layer = u8::try_from(number).unwrap_or(u8::MAX);
        match route.r#use {
            TextureUse::Albedo => {
                self.bind(Place::Albedo(layer), r#type, path);
                self.layers = self.layers.max(number + 1);
                self.albedo_types[number] = self.albedo_types[number].or(r#type);
            }
            TextureUse::Normal => {
                self.bind(Place::Normal(layer), r#type, path);
                // Known layers are counted by their albedos
                if route.from_known_layers {
                    self.blends_normal = true;
                } else {
                    self.layers = self.layers.max(number + 1);
                    self.blends_normal |= number > 0;
                }
            }
            TextureUse::Specular => {
                self.bind(Place::Specular(layer), r#type, path);
                self.layers = self.layers.max(number + 1);
                self.blends_specular |= number > 0;
            }
            TextureUse::Shininess => {
                self.bind(Place::Shininess(layer), r#type, path);
                self.layers = self.layers.max(number + 1);
                self.blends_shininess |= number > 0;
                // The shader reads the specular maps of Dark Souls: Remastered from the specular place
                let is_specular = r#type.is_some_and(|name| name.to_ascii_lowercase().contains("specular"));
                if is_specular && dsr_specular(self.definition, is_gloss) != 0 {
                    self.bind(Place::Specular(layer), r#type, path);
                    self.blends_specular |= number > 0;
                }
            }
            TextureUse::Metallic => {
                self.bind(Place::Specular(layer), r#type, path);
                self.uses_metallic = true;
                let offsets = self.definition.map(|definition| &definition.metallic_offsets);
                let offset = offsets.and_then(|offsets| offsets.get(r#type?));
                self.metallic_offsets[number] = offset.copied().unwrap_or(0.0);
                self.blends_specular |= number > 0;
            }
            TextureUse::Emissive => self.bind(Place::Emissive, r#type, path),
            TextureUse::BlendMask => {
                self.bind(Place::BlendMask, r#type, path);
                self.has_blend_mask = true;
            }
            TextureUse::Opacity => {
                self.bind(if number == 0 { Place::BlendMask } else { Place::DetailMask }, r#type, path);
                self.has_opacity = true;
            }
            _ => {}
        }
    }

    /// The light of a map piece of Demon's Souls is a texture that its last UV set is for
    fn bind_des_lightmap(&mut self, source: &'a MaterialSource<'a>) {
        let mut textures = source.textures.iter();
        let is_lightmap = |r#type| r#type == Some("g_Lightmap");
        if let Some(map) = textures.find(|t| is_lightmap(t.r#type) && !t.path.trim().is_empty()) {
            self.bind(Place::Lightmap, map.r#type, map.path);
            self.uses_lightmap = true;
            self.is_lightmap_third_uv = self.is_blended();
        }
    }

    /// The textures of an animation of the vertices. Only the shader table knows which they are.
    fn bind_deformer(&mut self, definition: &'a MaterialDefinition) {
        if matches!(
            definition.deformer,
            Deformer::Vat | Deformer::VatLoop | Deformer::Birds | Deformer::DirectionalWave
        ) {
            for (role, place) in [("VatPosition", Place::VatPosition), ("VatNormal", Place::VatNormal)] {
                if let Some(path) = definition.deformer_textures.get(role) {
                    self.bind(place, None, path);
                }
            }
        }
    }
}

/// `NaN` stays, as in C#
pub(super) fn at_most_one(value: f32) -> f32 {
    if value.is_nan() {
        value
    } else {
        value.min(1.0)
    }
}
