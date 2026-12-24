//! What shaders read of a material: some entries of 48 bytes, one after another. `Structs/Material.cs` and
//! `FlverMaterial.UpdateMaterial` in C#.
//!
//! The first three are the textures, the colours and what moves or glows. What comes next depends on the material:
//!
//! | Entries | |
//! |---|---|
//! | 3 | how it moves its vertices |
//! | 3 to 7 | the colours of a character |
//! | 3 to 17 | paint |
//! | 3 to 9 | an energy effect |
//! | 3 to 7 | layers. The next are only there with those before them. |
//! | 8 | a detail |
//! | 9 to 10 | a glow |
//! | 11 to 12 | water, or snow |
//! | 13 to 14 | more about layers |
//! | 15 to 19 | more details |

use half::f16;
use sb_io::{Vector2, Vector3, Vector4};
use sb_resources::material_definitions::{
    Customize, Deformer, MaterialDefinition, ResolvedBlend, ResolvedDetail, ResolvedLaser, ResolvedMagma,
    ResolvedPaint, ResolvedReflectWater, ResolvedSnow, ResolvedWater,
};

use super::deform::Deform;
use super::textures::LASER_ROLES;
use super::{customize_mode, has_deformer, is_paint, CustomizeValues, FlverMaterial, MaterialTexture as Place};
use crate::textures::TextureTables;

/// The size of an entry in bytes. Shaders find a material by its place in the pool, counted in these.
pub const ENTRY_SIZE: u64 = 48;

/// A texture that is on the graphics card, or on its way there
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextureIndex {
    /// Its place in the tables
    pub index: u16,
    /// See [`TextureResource::legacy_srgb_bc1`](crate::textures::TextureResource::legacy_srgb_bc1). The shader takes that back
    /// for textures that hold numbers.
    pub is_srgb: bool,
}

/// 32-bit words in the order of the shader's structures
#[derive(Default)]
struct Words(Vec<u32>);

impl Words {
    fn number(&mut self, value: f32) {
        self.0.push(value.to_bits());
    }

    fn floats(&mut self, values: impl IntoIterator<Item = f32>) {
        self.0.extend(values.into_iter().map(f32::to_bits));
    }

    /// Two numbers in one word
    fn halves(&mut self, [low, high]: [u16; 2]) {
        self.0.push(u32::from(low) | u32::from(high) << 16);
    }

    fn four(&mut self, [a, b, c, d]: [u16; 4]) {
        self.halves([a, b]);
        self.halves([c, d]);
    }

    fn rgb(&mut self, [r, g, b]: [f32; 3], last: f32) {
        self.floats([r, g, b, last]);
    }

    /// Zeros up to an entry
    fn fill_to(&mut self, entry: usize) {
        self.0.resize(entry * ENTRY_SIZE as usize / 4, 0);
    }
}

/// As the shader works with it. Files have colours as screens show them.
fn linear(color: f32) -> f32 {
    color.powf(2.2)
}

fn pair(a: [f32; 2], b: [f32; 2]) -> [f32; 4] {
    [a[0], a[1], b[0], b[1]]
}

fn xy(v: Vector2) -> [f32; 2] {
    [v.x, v.y]
}

fn xyz(v: Vector3) -> [f32; 3] {
    [v.x, v.y, v.z]
}

fn xyzw(v: Vector4) -> [f32; 4] {
    [v.x, v.y, v.z, v.w]
}

/// Writes one record
struct Writer<'a, F> {
    material: &'a FlverMaterial,
    texture: F,
    words: Words,
}

impl FlverMaterial {
    /// The bytes for a slot of [`SceneResources::materials`](crate::scene_core::SceneResources), aligned to [`ENTRY_SIZE`].
    /// `texture` says which textures are there. The size doesn't depend on them.
    pub fn record(&self, texture: impl Fn(Place) -> Option<TextureIndex>) -> Vec<u8> {
        let mut writer = Writer { material: self, texture, words: Words::default() };
        writer.common();
        match self.definition() {
            Some(definition) => writer.parts(definition),
            None if self.has_mask_entries => writer.layers(None),
            None => {}
        }
        writer.words.0.into_iter().flat_map(u32::to_le_bytes).collect()
    }
}

impl<F: Fn(Place) -> Option<TextureIndex>> Writer<'_, F> {
    fn index_or(&self, place: Place, default: u16) -> u16 {
        (self.texture)(place).map_or(default, |texture| texture.index)
    }

    /// 0, which the shaders of most places take as none
    fn index(&self, place: Place) -> u16 {
        self.index_or(place, 0)
    }

    fn is_srgb(&self, place: Place) -> bool {
        (self.texture)(place).is_some_and(|texture| texture.is_srgb)
    }

    fn tiling(&self, place: Place) -> [f32; 2] {
        self.material.places.get(&place).map_or([1.0; 2], |bound| bound.tiling)
    }

    /// Those of two places
    fn tilings(&self, a: Place, b: Place) -> [f32; 4] {
        pair(self.tiling(a), self.tiling(b))
    }

    fn scrolls(&self, a: Place, b: Place) -> [f32; 4] {
        let scroll = |place| self.material.places.get(&place).map_or([0.0; 2], |bound| bound.scroll);
        pair(scroll(a), scroll(b))
    }

    fn common(&mut self) {
        const BLACK: u16 = TextureTables::BLACK;
        const WHITE: u16 = TextureTables::WHITE;
        let material = self.material;

        let layers: [u8; 4] = [0, 1, 2, 3];
        let albedo =
            layers.map(|i| self.index_or(Place::Albedo(i), if material.is_white[usize::from(i)] { WHITE } else { 0 }));
        self.words.four(albedo);
        self.words.four(layers.map(|i| self.index_or(Place::Normal(i), TextureTables::FLAT_NORMAL)));
        self.words.four(layers.map(|i| self.index_or(Place::Specular(i), BLACK)));
        // The games whose models are shaded as metal have no shininess
        self.words.four(match material.metallic_offsets {
            Some(offsets) => offsets.map(|offset| f16::from_f32(offset).to_bits()),
            None => layers.map(|i| self.index_or(Place::Shininess(i), BLACK)),
        });
        let mask = self.index_or(Place::BlendMask, if material.is_opacity_blend { WHITE } else { 0 });
        self.words.four([mask, self.index_or(Place::Emissive, BLACK), self.index(Place::Lightmap), 0]);
        self.words.four(material.uv_sets);

        self.words.floats(material.diffuse);
        self.words.floats(self.tilings(Place::Albedo(0), Place::Normal(0)));
        self.words.floats(self.tilings(Place::Albedo(1), Place::Normal(1)));

        self.words.floats(material.emissive_color);
        let emissive = material.places.get(&Place::Emissive).cloned().unwrap_or_default();
        self.words.floats(pair(emissive.tiling, emissive.scroll));
        self.words.floats(self.scrolls(Place::Albedo(0), Place::Normal(0)));
    }

    fn parts(&mut self, definition: &MaterialDefinition) {
        let detail = definition.detail.as_ref();
        let stack = detail.filter(|detail| detail.has_stack_entries());
        let more_layers = definition.blend.as_ref().filter(|blend| blend.extended || blend.adjusted);
        let water = definition.water.is_some() || definition.snow.is_some() || definition.reflect_water.is_some();
        let entries = if stack.is_some() {
            20
        } else if more_layers.is_some() {
            15
        } else if water {
            13
        } else if definition.magma.is_some() {
            11
        } else if detail.is_some() {
            9
        } else if definition.blend.is_some() || self.material.has_mask_entries {
            8
        } else {
            return self.other_parts(definition);
        };

        self.layers(Some(definition));
        if entries >= 9 {
            self.detail(detail);
        }
        if entries >= 11 {
            self.magma(definition.magma.as_ref());
        }
        // A material only has one of these
        if let Some(water) = &definition.reflect_water {
            self.reflect_water(water);
        } else if let Some(snow) = &definition.snow {
            self.snow(snow);
        } else if let Some(water) = &definition.water {
            self.water(water);
        }
        if entries >= 15 {
            self.words.fill_to(13);
            self.more_layers(more_layers, definition);
        }
        if let Some(stack) = stack {
            self.stack(stack, definition);
        }
    }

    /// What a material without layers can have
    fn other_parts(&mut self, definition: &MaterialDefinition) {
        if customize_mode(Some(definition)) != Customize::None {
            if let Some(customize) = &self.material.customize {
                self.customize(customize, definition);
            }
        } else if let Some(paint) = definition.paint.as_ref().filter(|_| is_paint(definition)) {
            self.paint(paint, definition);
        } else if has_deformer(definition) {
            self.deform(Some(definition));
            if let Some(laser) = &definition.laser {
                self.laser(laser, definition);
            }
        }
    }

    fn deform(&mut self, definition: Option<&MaterialDefinition>) {
        let Some(definition) = definition.filter(|definition| has_deformer(definition)) else {
            return self.words.fill_to(4);
        };
        let mut deform = Deform::new(definition);
        let mut position = self.index(Place::VatPosition);
        let mut normal = self.index(Place::VatNormal);
        match (definition.deformer, &definition.laser) {
            // Without its texture the model stands as it is
            (Deformer::VatFrame, _) if position == 0 => (deform.rate, normal) = (0.0, 0),
            (Deformer::VatFrame, _) => deform.rate = self.material.animation_time,
            (Deformer::Laser, Some(laser)) => {
                let place = Place::Laser(6);
                position = self.index(place);
                normal = self.is_srgb(place).into();
                let [u, v] = sampler_tiling(definition, laser.texture_type(LASER_ROLES[6]));
                (deform.extra[2], deform.extra[3]) = (u, v);
            }
            _ => {}
        }
        let [a, b, c, d] = deform.extra;
        self.words.floats([deform.amplitude, deform.rate, a, b]);
        self.words.floats(deform.direction);
        self.words.0.extend([position, normal].map(u32::from));
        self.words.floats([c, d]);
    }

    fn layers(&mut self, definition: Option<&MaterialDefinition>) {
        self.deform(definition);
        self.words.floats(self.tilings(Place::Albedo(2), Place::Normal(2)));
        self.words.floats(self.tilings(Place::Albedo(3), Place::Normal(3)));
        self.words.floats(self.tilings(Place::BlendMask, Place::DetailMask));

        let white = self.material.is_opacity_blend;
        let detail = self.index_or(Place::DetailMask, if white { TextureTables::WHITE } else { TextureTables::BLACK });
        if let Some(blend) = definition.and_then(|definition| definition.blend.as_ref()) {
            let [a, b, c] = blend.sharpness;
            self.words.floats([a, b, c, blend.detail_bias]);
            let [a, b, c] = blend.detail;
            self.words.floats([a, b, c, blend.scale]);
            for (layer, source) in (0..).zip(blend.sources) {
                self.words.0.push(if blend.extended {
                    // Each layer has a mask of its own in the upper half
                    let mask = self.index_or(Place::LayerDetailMask(layer), TextureTables::BLACK);
                    source & 0xFFFF | u32::from(mask) << 16
                } else if blend.adjusted && layer == 0 {
                    source | ResolvedBlend::SOURCE_ADJUSTED
                } else {
                    source
                });
            }
            self.words.0.push(detail.into());
            let [first, others @ ..] = blend.tints;
            for (tint, part_of_first) in others.into_iter().zip(first) {
                self.words.rgb(tint, part_of_first);
            }
        } else {
            // The mask pushes the vertex alpha by k = 2 · mask · intensity - intensity. That comes from the shader and the
            // files, not from the game's code.
            let intensity = self.material.mask_blend_intensity;
            let weight = intensity.map_or([0.0; 2], |intensity| [2.0 * intensity, -intensity]);
            for number in weight {
                self.words.floats([number, 0.0, 0.0, 0.0]);
            }
            self.words.0.extend([0, 0, 0, detail.into()]);
        }
        self.words.fill_to(7);
        for layer in 1..4 {
            self.words.floats(self.scrolls(Place::Albedo(layer), Place::Normal(layer)));
        }
    }

    fn detail(&mut self, detail: Option<&ResolvedDetail>) {
        self.words.floats(self.tilings(Place::DetailAlbedo, Place::DetailNormal));
        let textures = [Place::DetailAlbedo, Place::DetailNormal].map(|place| u32::from(self.index(place)));
        if let Some(detail) = detail {
            self.words.rgb(detail.color, detail.normal_strength);
            self.words.0.extend(textures);
            let has_entries = u32::from(detail.has_stack_entries());
            let flags = u32::from(detail.overlay) | (detail.stack.len() as u32) << 8 | has_entries << 11;
            self.words.0.push(flags);
            self.words.number(detail.overlay_strength);
        } else {
            self.words.floats([0.0; 4]);
            self.words.0.extend(textures);
            self.words.fill_to(9);
        }
    }

    fn magma(&mut self, magma: Option<&ResolvedMagma>) {
        let texture = self.index(Place::Magma);
        let [u, v] = self.tiling(Place::Magma);
        if let Some(magma) = magma {
            self.words.floats(pair(magma.scroll0, magma.scale0));
            self.words.floats(pair(magma.scroll1, magma.scale1));
            self.words.floats([u, v, magma.strength, magma.power]);
            self.words.floats(pair(magma.distort, [0.0; 2]));
            self.words.rgb(magma.color, magma.limit);
            self.words.0.extend([texture.into(), magma.red_sample as u32]);
        } else {
            self.words.floats([0.0; 8]);
            self.words.floats([u, v]);
        }
        self.words.fill_to(11);
    }

    fn water(&mut self, water: &ResolvedWater) {
        self.words.floats(pair(water.detail_tiling, water.detail_scroll));
        self.words.floats(pair(water.detail_bend, [water.detail_strength, water.gloss]));
        self.words.rgb(water.tint, if water.has_volume { 1.0 } else { 0.0 });
        self.words.rgb(water.scatter, water.edge_fade);
        self.words.rgb(water.absorption, 0.0);
        self.words.fill_to(13);
    }

    fn snow(&mut self, snow: &ResolvedSnow) {
        self.words.rgb(snow.color.map(linear), snow.roughness);
        self.words.floats([snow.metal, snow.f0, snow.cover_start, snow.cover_scale]);
        self.words.floats([snow.detail_tiling, snow.detail_tiling, snow.detail_strength, 0.0]);
        self.layered_height(snow.height_tiling, snow.height_blend, snow.height_scroll, 0.0);
    }

    fn reflect_water(&mut self, water: &ResolvedReflectWater) {
        let color = |color: f32| linear(if color < 0.0 { 0.0 } else { color });
        let [r, g, b, a] = water.color;
        self.words.rgb([r, g, b].map(color), a);
        self.words.floats([water.fresnel_power, water.fresnel_bias, water.fresnel_scale, water.specular_power]);
        self.words.rgb(water.fresnel_color.map(color), water.wave_height);
        self.layered_height(water.height_tiling, water.height_blend, water.height_scroll, water.fade_begin);
    }

    /// One height map, read three times
    fn layered_height(&mut self, tiling: [f32; 3], blend: [f32; 3], scroll: [f32; 6], extra: f32) {
        let [a, b, c] = *scroll.as_chunks::<2>().0 else { return };
        let half = |numbers: [f32; 2]| numbers.map(|number| f16::from_f32(number).to_bits());
        self.words.floats(tiling);
        self.words.halves(half(a));
        self.words.floats(blend);
        self.words.halves(half(b));
        self.words.halves(half(c));
        self.words.floats([extra, 0.0, 0.0]);
    }

    fn more_layers(&mut self, blend: Option<&ResolvedBlend>, definition: &MaterialDefinition) {
        let Some(blend) = blend else {
            // A layer without anything more
            self.words.fill_to(14);
            return self.words.floats([[0.0, 1.0, 1.0, 1.0]; 3].into_iter().flatten());
        };
        if blend.extended {
            self.words.floats(blend.layer_channels.into_iter().flatten());
            for i in 0..3 {
                let [u, v] = sampler_tiling(definition, blend.layer_detail_types[i].as_deref());
                self.words.floats([blend.layer_bias[i], blend.layer_soft_scale[i], u, v]);
            }
            return;
        }
        let [bottom, first, second, third] = blend.color_adjust;
        let [x, y, z] = blend.facing_direction;
        self.words.floats([first, bottom, 0.0, 0.0]);
        self.words.floats([second, x, y, z]);
        self.words.floats([third, 0.0, 0.0, 0.0]);
        for i in 0..3 {
            let (mix, scale) = (blend.layer_hard_mix[i], blend.layer_weight_scale[i]);
            self.words.floats([mix, scale, blend.layer_bias_override[i], blend.layer_facing_bias[i]]);
        }
    }

    fn stack(&mut self, detail: &ResolvedDetail, definition: &MaterialDefinition) {
        let weight = self.index(Place::StackWeight);
        for number in 0..=Place::STACK_BACK {
            let is_back = number == Place::STACK_BACK;
            let layer = detail.stack.get(usize::from(number)).filter(|_| !is_back);
            let mut own_type = layer.and_then(|layer| layer.albedo_type.as_deref().or(layer.normal_type.as_deref()));
            if is_back {
                own_type = detail.back_albedo_type.as_deref().or(detail.back_normal_type.as_deref());
                self.words.rgb(detail.back_color, 1.0);
            } else {
                self.words.rgb(layer.map_or([1.0; 3], |layer| layer.color), 1.0);
            }
            self.words.floats(layer.map_or([0.0, 0.0, 1.0, 0.0], |layer| {
                // The channel, with flags above it
                let flags = [(layer.invert, 4), (layer.replace, 8), (layer.own_alpha, 16)];
                let flags = flags.into_iter().filter(|(is, _)| *is).map(|(_, flag)| flag);
                let channel = layer.channel + flags.sum::<usize>();
                [layer.scale, layer.bias, layer.power, channel as f32]
            }));
            self.words.floats(sampler_tiling(definition, own_type));
            self.words.halves([Place::StackAlbedo(number), Place::StackNormal(number)].map(|place| self.index(place)));
            self.words.0.push(weight.into());
        }
    }

    fn customize(&mut self, customize: &CustomizeValues, definition: &MaterialDefinition) {
        let mode = customize_mode(Some(definition));
        let slots = definition.slots.as_ref();
        let second = self.index(Place::CustomizeSecond);
        let second_tiling = self.tiling(Place::CustomizeSecond);
        let has_second = matches!(mode, Customize::Skin | Customize::EyePatch | Customize::FaceGen);

        self.words.floats(customize.color);
        let [x, y, z, w] = customize.params;
        self.words.floats(if has_second { [x, second_tiling[0], second_tiling[1], w] } else { [x, y, z, w] });
        let mask = if mode == Customize::FaceGen { Place::Face } else { Place::CustomizeMask };
        self.words.floats(self.tiling(mask));
        let mask = self.index(mask);
        self.words.0.extend([mask, if has_second || mode == Customize::Eye { second } else { 0 }].map(u32::from));

        self.words.floats(customize.extra_a);
        let [x, y, z, w] = customize.extra_b;
        self.words.floats(if mode == Customize::Eye { pair([x, y], second_tiling) } else { [x, y, z, w] });
        let has = |part: bool| mode == Customize::Skin && part;
        self.words.floats(if has(slots.is_some_and(|slots| slots.decal.is_some())) {
            self.tilings(Place::DecalMask, Place::Decal)
        } else if has(slots.is_some_and(|slots| slots.burn.is_some())) {
            self.tilings(Place::Burn, Place::BurnNormal)
        } else {
            [0.0; 4]
        });

        self.words.floats(customize.makeup.layers.into_iter().flatten());
        let masks = [Place::MakeupMask(0), Place::MakeupMask(1)];
        self.words.0.extend(masks.map(|place| u32::from(self.index(place))));
        self.words.0.extend([customize.makeup.layout, customize.makeup.count]);
        self.words.floats(self.tilings(masks[0], masks[1]));
        let others = [Place::Decal, Place::DecalMask, Place::Burn, Place::BurnNormal];
        self.words.0.extend(others.map(|place| u32::from(self.index(place))));
    }

    fn paint(&mut self, paint: &ResolvedPaint, definition: &MaterialDefinition) {
        let tiling = |r#type: &Option<String>| sampler_tiling(definition, r#type.as_deref());
        let layers: [u8; 4] = [0, 1, 2, 3];
        self.words.halves([Place::PaintMask, Place::PaintCamo].map(|place| self.index(place)));
        self.words.halves([Place::PaintBase, Place::PaintBaseNormal].map(|place| self.index(place)));
        for layer in layers {
            let places = [Place::PaintLayerAlbedo(layer), Place::PaintLayerNormal(layer)];
            self.words.halves(places.map(|place| self.index(place)));
        }
        let has_camo = paint.camo_type.is_some() && paint.camo_amount != 0.0;
        let flags = [has_camo, self.is_srgb(Place::PaintMask), self.is_srgb(Place::PaintCamo)];
        self.words.0.extend([flags.iter().rev().fold(0, |flags, flag| flags << 1 | u32::from(*flag)), 0]);

        self.words.floats([paint.scale, paint.normal_strength, paint.gloss_from_normal, paint.camo_amount]);
        // The material's values tile the camo on top of its own scale
        let ([u, v], more) = (tiling(&paint.camo_type), paint.camo_tiling);
        let camo = [u * more.x * more.z, v * more.y * more.z];
        self.words.floats(pair(tiling(&paint.mask_type), camo));
        self.words.floats(pair(tiling(&paint.base_type), tiling(&paint.base_normal_type)));
        for (albedo, normal) in paint.layer_albedo_types.iter().zip(&paint.layer_normal_types) {
            self.words.floats(pair(tiling(albedo), tiling(normal)));
        }
        self.words.rgb(xyz(paint.unpainted), paint.wear_curve_scale);
        self.words.floats([paint.wear_curve_power, 0.0, 0.0, 0.0]);
        self.words.floats(paint.base_metallic);
        self.words.floats(paint.base_gloss);
        // Two unused, and four
        self.words.floats([0.0; 6]);
        self.words.floats(paint.layer_color.into_iter().flat_map(xyzw));
        self.words.floats(paint.layer_gloss);
        self.words.floats([0.0; 4]);
        self.words.floats(paint.layer_weight.into_iter().flat_map(xyzw));
        self.words.0.extend(paint.layer_kind);
        self.words.floats([0.0; 4]);
        self.words.floats(paint.paint.into_iter().chain(paint.camo).flat_map(xyzw));
        for glow in paint.glow {
            self.words.rgb(xyz(glow), 0.0);
        }
    }

    fn laser(&mut self, laser: &ResolvedLaser, definition: &MaterialDefinition) {
        let tiling = |role: usize| sampler_tiling(definition, laser.texture_type(LASER_ROLES[role]));
        let pairs = [(0, 1), (2, 3), (4, 5)];
        for (a, b) in pairs {
            self.words.halves([a, b].map(|number| self.index(Place::Laser(number))));
        }
        let flags = [laser.rim, laser.extra].into_iter().chain((0..6).map(|i| self.is_srgb(Place::Laser(i))));
        let flags = (0..).zip(flags).fold(0, |flags, (bit, is)| flags | u32::from(is) << bit);
        self.words.0.push(flags);
        for (a, b) in pairs {
            self.words.floats(pair(tiling(a.into()), tiling(b.into())));
        }

        for (color, value) in [
            ("Core", "Intensity"),
            ("Edge", "Speed"),
            ("Flow", "FlowStrength"),
            ("Extra", "ExtraEdge"),
            ("Rim", "RimBase"),
            ("Vertex", "RimGain"),
        ] {
            let Vector4 { x, y, z, .. } = laser.color(color);
            self.words.rgb([x, y, z], laser.value(value));
        }
        for role in [
            ["PulseFloor", "PulseOffset", "PulseRate", "DistortStrength"],
            ["DistortRate", "FacingPower", "FacingOffset", "EdgeOffset"],
            ["EdgePower", "FadeNear", "FadeFar", "SoftDepth"],
            ["Opacity", "Cutoff", "CurveMid", "CurveContrast"],
        ] {
            self.words.floats(role.map(|role| laser.value(role)));
        }
        self.words.floats([laser.value("CurveGain"), laser.value("RimPower"), laser.value("RimOffset"), 0.0]);
        for [a, b] in [["MaskScroll", "EdgeScroll"], ["CoreScroll", "DistortScroll"], ["FlowScroll", "ExtraScroll"]] {
            self.words.floats(pair(xy(laser.value2(a)), xy(laser.value2(b))));
        }
    }
}

/// The material's own tiling of a texture, whatever the FLVER says
fn sampler_tiling(definition: &MaterialDefinition, r#type: Option<&str>) -> [f32; 2] {
    r#type.and_then(|r#type| definition.sampler(r#type)).map_or([1.0; 2], |sampler| sampler.tiling)
}
