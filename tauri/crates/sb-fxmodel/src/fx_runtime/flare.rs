//! Appearances that are drawn over the scene, as far as their source can be seen: lens flares and light shafts.

use super::billboard::vary;
use super::read::Values;
use super::value::{scalar, vector4};
use super::{hash_unit, FxHost, FxParticleOutput, FxValue};
use crate::numerics::{clamp01, max, min};
use sb_io::{Vector2, Vector3, Vector4};

/// Rows of flares between a source and where the camera sees its reflection.
#[derive(Debug, Clone, PartialEq)]
pub struct FxLensFlareDef {
    pub blend_mode: i32,
    pub source_size: f32,
    pub layers: [Option<FxLensFlareLayer>; 4],
}

#[derive(Debug, Clone, PartialEq)]
pub struct FxLensFlareLayer {
    pub texture: i32,
    /// How many flares it has, at most [`FxLensFlareDef::MAX_COUNT`].
    pub count: i32,
    pub width: Option<FxValue>,
    pub height: Option<FxValue>,
    pub color: Option<FxValue>,
    pub color_multiplier: Vector4,
    pub uniform_scale: bool,
    pub scale_variation_x: f32,
    pub scale_variation_y: f32,
    /// 0 stays at the source, 1 goes through the middle of the screen, 2 to the other side of it.
    pub reflection: i32,
    pub offset: f32,
    pub offset_variation: f32,
    pub attenuation_radius: f32,
}

/// Layers of a texture at the source, each larger than the last.
#[derive(Debug, Clone, PartialEq)]
pub struct FxLightShaftDef {
    /// 0 for none.
    pub texture: i32,
    pub blend_mode: i32,
    /// At most [`FxLightShaftDef::MAX_LAYERS`].
    pub layers: i32,
    pub spread: f32,
    pub weight: f32,
    pub width: Option<FxValue>,
    pub height: Option<FxValue>,
    pub color1: Option<FxValue>,
    pub color2: Option<FxValue>,
    pub color3: Option<FxValue>,
}

/// A flare, or a layer of a light shaft, as it is drawn.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FxLensFlareInstance {
    pub position: Vector3,
    pub size: Vector2,
    pub color: Vector4,
    pub offset: f32,
    pub reflection: i32,
    /// -1 for none.
    pub attenuation_radius: f32,
    pub source_size: f32,
}

impl Default for FxLensFlareDef {
    fn default() -> Self {
        Self { blend_mode: 4, source_size: 1.0, layers: [const { None }; 4] }
    }
}

impl FxLensFlareDef {
    /// The most flares of a layer. The games' files have up to 9.
    pub const MAX_COUNT: i32 = 16;

    pub(super) fn read(values: &Values) -> Self {
        let layers = [("layer1", 1), ("layer2", 0), ("layer3", 0), ("layer4", 0)];
        Self {
            blend_mode: values.int("blendMode", 4),
            source_size: values.float("sourceSize", 1.0),
            layers: layers.map(|(name, texture)| {
                let texture = values.int(name, texture);
                (texture > 0).then(|| FxLensFlareLayer::read(values, name, texture))
            }),
        }
    }

    /// A flare of a layer. None if there is nothing to draw.
    pub fn evaluate(
        &self,
        at: &FxParticleOutput,
        layer: usize,
        index: usize,
        host: &dyn FxHost,
    ) -> Option<FxLensFlareInstance> {
        let def = self.layers.get(layer)?.as_ref().filter(|def| (index as i64) < i64::from(def.count))?;
        let context = &at.context(host);
        let mut width = scalar(&def.width, context, 1.0);
        let mut height = if def.uniform_scale { width } else { scalar(&def.height, context, 1.0) };
        let key = context.seed ^ (layer as u32).wrapping_mul(0x9E37_79B1) ^ (index as u32).wrapping_mul(0x85EB_CA77);
        let vary_x = vary(def.scale_variation_x, key, 0x1B87_3593);
        // Without a Y variation, C# leaves the height alone, even if the scale is uniform
        if def.scale_variation_y != 1.0 {
            height *= if def.uniform_scale { vary_x } else { vary(def.scale_variation_y, key, 0xCC9E_2D51) };
        }
        width *= vary_x;

        let mut color = clamp01(vector4(&def.color, context)) * def.color_multiplier;
        color.w *= at.node.fade_alpha();
        if !is_drawn(color, width, height) {
            return None;
        }

        let offset = def.offset * (def.offset_variation + (1.0 - def.offset_variation) * hash_unit(key, 0xE654_6B64));
        let is_reflected = def.reflection != 0;
        let is_attenuated = def.attenuation_radius > 0.0 && offset.abs() > 1e-4 && is_reflected;
        Some(FxLensFlareInstance {
            position: at.position,
            size: Vector2::new(width, height),
            color,
            offset: if is_reflected { offset } else { 0.0 },
            reflection: def.reflection,
            attenuation_radius: if is_attenuated { def.attenuation_radius / offset.abs() } else { -1.0 },
            source_size: self.source_size,
        })
    }
}

impl FxLensFlareLayer {
    fn read(values: &Values, name: &str, texture: i32) -> Self {
        let property = |of: &str| values.property(&format!("{name}{of}"));
        let float = |of: &str, default| values.float(&format!("{name}{of}"), default);
        Self {
            texture,
            count: values.int(&format!("{name}Count"), 1).clamp(0, FxLensFlareDef::MAX_COUNT),
            width: property("Width"),
            height: property("Height"),
            color: property("Color"),
            color_multiplier: values.vector4(&format!("{name}ColorMultiplier"), Vector4::ONE),
            uniform_scale: values.bool(&format!("{name}UniformScale"), false),
            scale_variation_x: float("ScaleVariationX", 1.0),
            scale_variation_y: float("ScaleVariationY", 1.0),
            reflection: values.int(&format!("{name}Reflection"), 0).clamp(0, 2),
            offset: float("Offset", 0.0),
            offset_variation: float("OffsetVariation", 1.0),
            attenuation_radius: float("AttenuationRadius", -1.0),
        }
    }
}

impl Default for FxLightShaftDef {
    fn default() -> Self {
        Self {
            texture: 0,
            blend_mode: 4,
            layers: 30,
            spread: 1.0,
            weight: 1.0,
            width: None,
            height: None,
            color1: None,
            color2: None,
            color3: None,
        }
    }
}

impl FxLightShaftDef {
    /// The most layers that are drawn. The games' files have 35 or 200.
    pub const MAX_LAYERS: i32 = 64;

    pub(super) fn read(values: &Values) -> Self {
        Self {
            texture: values.int("texture", 0),
            blend_mode: values.int("blendMode", 4),
            layers: values.int("layers", 30).clamp(1, Self::MAX_LAYERS),
            spread: max(values.float("unk_ds3_f1_4", 1.0), 0.0),
            weight: values.float("unk_ds3_f1_3", 1.0).clamp(0.0, 4.0),
            width: values.property("width"),
            height: values.property("height"),
            color1: values.property("color1"),
            color2: values.property("color2"),
            color3: values.property("color3"),
        }
    }

    /// A layer. None if there is nothing to draw.
    pub fn evaluate(&self, at: &FxParticleOutput, layer: usize, host: &dyn FxHost) -> Option<FxLensFlareInstance> {
        let context = &at.context(host);
        let t = if self.layers > 1 { layer as f32 / (self.layers - 1) as f32 } else { 0.0 };
        let second = vector4(&self.color2, context);
        let color = if t < 0.5 {
            vector4(&self.color1, context).lerp(second, t * 2.0)
        } else {
            second.lerp(vector4(&self.color3, context), t * 2.0 - 1.0)
        };
        let mut color = clamp01(color);
        // The layers add up to about the weight
        color.w *= self.weight * 2.0 / self.layers as f32 * at.node.fade_alpha();

        let (width, height) = (scalar(&self.width, context, 1.0), scalar(&self.height, context, 1.0));
        let scale = 1.0 + t * self.spread;
        let size = Vector2::new(width * scale, height * scale);
        is_drawn(color, size.x, size.y).then(|| FxLensFlareInstance {
            position: at.position,
            size,
            color,
            offset: 0.0,
            reflection: 0,
            attenuation_radius: -1.0,
            // Whether the source can be seen depends on a quarter of its size
            source_size: min(width.abs(), height.abs()) * 0.25,
        })
    }
}

fn is_drawn(color: Vector4, width: f32, height: f32) -> bool {
    // Not for NaN either
    let is_seen = color.w > 0.0;
    is_seen && width != 0.0 && height != 0.0 && !width.is_nan() && !height.is_nan()
}
