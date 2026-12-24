//! The colours of a material, and how it is blended with what is behind it

use sb_resources::material_definitions::{blend_mode, Blending, Customize, MaterialDefinition, ResolvedSlots};

use super::customize_mode;
use super::textures::{at_most_one, Bindings};
use super::MaterialTexture as Place;

/// The alpha test of a material without a definition
const DEFAULT_ALPHA_TEST: f32 = 0.5;

/// The colours of a character on a material. What the numbers are depends on its [`Customize`], see `FlverShader.wgsl`. The
/// textures and their tiling are filled in for the record.
#[derive(Debug, Clone, PartialEq)]
pub struct CustomizeValues {
    pub color: [f32; 4],
    pub params: [f32; 4],
    pub extra_a: [f32; 4],
    pub extra_b: [f32; 4],
    pub makeup: MakeupValues,
}

/// The makeup of a skin
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MakeupValues {
    /// Each layer's colour, and in the last number its amount
    pub layers: [[f32; 4]; 6],
    /// See [`ResolvedMakeup::layout`](sb_resources::material_definitions::ResolvedMakeup::layout)
    pub layout: u32,
    pub count: u32,
}

pub(super) struct Shading {
    pub diffuse: [f32; 4],
    pub customize: Option<CustomizeValues>,
    pub blending: Blending,
    pub depth_write: bool,
    /// The material has a colour in place of an albedo texture
    pub is_albedo_white: bool,
}

impl Shading {
    /// `tint` multiplies the albedo of the first layer
    pub fn new(bindings: &Bindings, definition: Option<&MaterialDefinition>, mut tint: [f32; 3]) -> Self {
        let Some(definition) = definition else {
            let diffuse = [1.0, 1.0, 1.0, DEFAULT_ALPHA_TEST];
            return Self {
                diffuse,
                customize: None,
                blending: Blending::Opaque,
                depth_write: true,
                is_albedo_white: false,
            };
        };

        // Without an albedo a material is its colour, or gray if it has none
        let has_albedo = bindings.is_taken(Place::Albedo(0));
        let mut samplers = definition.samplers.iter();
        let color = samplers.find(|s| s.role == "AlbedoMap" && s.color.is_some()).and_then(|s| s.color);
        let color = color.or_else(|| definition.detail.as_ref()?.base_color);
        let mode = customize_mode(Some(definition));
        let slots = definition.slots.as_ref();
        let slot_color = slots.and_then(|slots| slots.color);
        let mut customize = None;
        let mut is_albedo_white = false;
        if let Some(color) = color.filter(|_| !has_albedo) {
            is_albedo_white = true;
            tint = color.map(at_most_one);
        } else if let (Some(slots), Some(color)) = (slots.filter(|_| mode != Customize::None), slot_color) {
            // The shader makes the albedo of the colour, or gives the texture another one
            is_albedo_white = !has_albedo;
            customize = Some(CustomizeValues::new(slots, mode, color));
            // The colour of an eye patch is that of its albedo's sampler too, but only belongs where its mask is
            if mode == Customize::EyePatch {
                tint = [1.0; 3];
            }
        } else if let Some(color) = slot_color.filter(|_| !has_albedo) {
            is_albedo_white = true;
            tint = color.map(at_most_one);
        }

        // From 0 to 255 in the file. Materials without one only have a test in the "edge" mode of the older games
        let mut alpha = match definition.alpha_ref {
            1.. => definition.alpha_ref as f32 / 255.0,
            _ if definition.blend_mode == blend_mode::EDGE => DEFAULT_ALPHA_TEST,
            _ => 0.0,
        };
        if let Some(of_slots) = slots.filter(|slots| slots.alpha_from_normal && alpha == 0.0) {
            alpha = of_slots.alpha_ref.unwrap_or(alpha);
        }

        // A recipe gives each layer its own tint
        let tint = if definition.blend.is_some() { [1.0; 3] } else { tint };
        let [r, g, b] = std::array::from_fn(|i| definition.diffuse_color[i] * tint[i]);
        let blending = match definition.blend_mode {
            blend_mode::ALPHA => Blending::Alpha,
            blend_mode::ADD => Blending::Add,
            blend_mode::SUBTRACT => Blending::Subtract,
            _ => Blending::Opaque,
        };
        let blending = slots.and_then(|slots| slots.blending).unwrap_or(blending);
        // Its mode only says that it is water
        let blending = if definition.reflect_water.is_some() { Blending::Alpha } else { blending };
        Self {
            diffuse: [r, g, b, alpha],
            customize,
            blending,
            depth_write: blending == Blending::Opaque && !definition.disable_depth_write,
            is_albedo_white,
        }
    }
}

impl CustomizeValues {
    fn new(slots: &ResolvedSlots, mode: Customize, [r, g, b]: [f32; 3]) -> Self {
        let number = mode as u32 as f32;
        let one_if = |is: bool| if is { 1.0 } else { 0.0 };
        let [iris_r, iris_g, iris_b] = slots.iris;
        let (w, params) = match mode {
            Customize::Eye => (slots.cataract, [iris_r, iris_g, iris_b, slots.pupil]),
            Customize::BodyHair => (0.0, [slots.density, 0.0, 0.0, number]),
            Customize::Skin => (0.0, [slots.stubble_amount, 1.0, 1.0, number]),
            Customize::FaceGen => (0.0, [one_if(slots.alpha_masked), 1.0, 1.0, number]),
            Customize::EyePatch => (0.0, [0.0, 1.0, 1.0, number]),
            _ => {
                let root = [slots.white_density, slots.root_channel as f32, one_if(slots.root_masked), number];
                (slots.root_black, root)
            }
        };

        let (extra_a, extra_b) = match (mode, &slots.decal, &slots.burn) {
            (Customize::Eye, ..) => {
                let [r, g, b] = slots.cataract_color;
                ([r, g, b, slots.iris_scale], [-1.0, slots.height_depth, 1.0, 1.0])
            }
            (Customize::Skin, Some(decal), _) => {
                let ([r, g, b], [x, y]) = (decal.color, decal.offset);
                ([r, g, b, decal.scale], [x, y, decal.angle, if decal.mirror { -1.0 } else { 1.0 }])
            }
            (Customize::Skin, None, Some(burn)) => ([1.0; 4], [-1.0, burn.amount, 0.0, 0.0]),
            _ => ([1.0; 4], [slots.gloss, 0.0, 0.0, 0.0]),
        };
        let makeup = slots.makeup.as_ref().map(|makeup| MakeupValues {
            layers: makeup.layers.map(|color| [color.x, color.y, color.z, color.w]),
            layout: makeup.layout,
            count: makeup.count,
        });
        Self { color: [r, g, b, w], params, extra_a, extra_b, makeup: makeup.unwrap_or_default() }
    }
}
