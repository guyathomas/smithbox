use super::read::Values;
use super::value::{scalar, vector4};
use super::{hash_unit, FxAxisSpeed, FxEvalContext, FxHost, FxParticleOutput, FxValue};
use crate::numerics::{Vector2, Vector3, Vector4};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum FxBillboardKind {
    PointSprite,
    #[default]
    BillboardEx,
    MultiTexture,
    /// Bends the scene behind it.
    Distortion,
    /// Blurs the scene behind it towards its middle.
    RadialBlur,
}

/// A flat particle with a texture, or one that changes what is behind it.
#[derive(Debug, Clone, PartialEq)]
pub struct FxBillboardDef {
    pub kind: FxBillboardKind,
    /// The IDs of the textures, 0 for none. Only MultiTexture has the third. That of a Distortion or RadialBlur is a
    /// mask, and a Distortion's second a normal map.
    pub textures: [i32; 3],
    pub blend_mode: i32,
    pub orientation: i32,
    pub columns: i32,
    pub total_frames: i32,
    pub interpolate_frames: bool,
    pub depth_blend: bool,
    pub uniform_scale: bool,
    pub scale_before_rotation: bool,
    pub premultiply_alpha: bool,
    /// Of a MultiTexture. 0 multiplies the colours of the layers and takes the first one's alpha. 1 takes the
    /// brightness of the other two as opacity instead, 2 only that of the second.
    pub layer_opacity_mode: i32,
    pub octagonal: bool,
    /// Each particle's size is multiplied by a number between this and 1.
    pub scale_variation_x: f32,
    pub scale_variation_y: f32,
    pub distances: FxViewDistances,

    pub width: Option<FxValue>,
    pub height: Option<FxValue>,
    /// Of a PointSprite, instead of the width and height.
    pub size: Option<FxValue>,
    pub offset: [Option<FxValue>; 3],
    pub color1: Option<FxValue>,
    pub color2: Option<FxValue>,
    pub color3: Option<FxValue>,
    pub rgb_multiplier: Option<FxValue>,
    pub alpha_multiplier: Option<FxValue>,
    pub alpha_threshold: Option<FxValue>,
    pub alpha_fade_threshold: Option<FxValue>,
    /// Degrees.
    pub rotation: [Option<FxValue>; 3],
    pub angular_speed: [FxAxisSpeed; 3],
    pub frame_index: Option<FxValue>,
    pub frame_index_offset: Option<FxValue>,
    pub depth_offset: Option<FxValue>,
    /// How each texture of a MultiTexture is placed. The second is also that of a Distortion's normal map.
    pub layers: [FxBillboardLayer; 3],

    /// 0 stirs, 2 twists, others use the normal map.
    pub distortion_mode: i32,
    /// 0 is a rectangle, 1 half an ellipsoid, 2 an ellipsoid.
    pub distortion_shape: i32,
    /// Of a RadialBlur.
    pub iterations: i32,
    pub intensity: Option<FxValue>,
    pub radius: Option<FxValue>,
    pub stir_speed: Option<FxValue>,
    pub blur_radius: Option<FxValue>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct FxBillboardLayer {
    pub color: Option<FxValue>,
    pub speed_u: Option<FxValue>,
    pub speed_v: Option<FxValue>,
    pub offset_u: Option<FxValue>,
    pub offset_v: Option<FxValue>,
    pub scale_u: Option<FxValue>,
    pub scale_v: Option<FxValue>,
}

/// How far from the camera a particle can be. -1 is no limit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FxViewDistances {
    pub min_fade: f32,
    pub min: f32,
    pub max_fade: f32,
    pub max: f32,
    pub min_threshold: f32,
    pub max_threshold: f32,
}

/// A particle of a billboard as it is drawn.
#[derive(Debug, Clone, PartialEq)]
pub struct FxBillboardInstance {
    pub position: Vector3,
    pub size: Vector2,
    /// Degrees.
    pub rotation: Vector3,
    pub frame: f32,
    pub color: Vector4,
    pub alpha_threshold: f32,
    pub alpha_fade_threshold: f32,
    pub depth_offset: f32,
    pub node_right: Vector3,
    pub node_up: Vector3,
    /// Of each layer, the offset and the scale of the texture. The third layer of a Distortion or RadialBlur has its
    /// intensity, radius, angle in radians and blur radius instead.
    pub layer_uvs: [Vector4; 3],
    pub layer_colors: [Vector4; 3],
}

/// The offset and scale of a texture that is drawn as it is.
const WHOLE_TEXTURE: Vector4 = Vector4::new(0.0, 0.0, 1.0, 1.0);

impl Default for FxViewDistances {
    fn default() -> Self {
        Self { min_fade: -1.0, min: -1.0, max_fade: -1.0, max: -1.0, min_threshold: -1.0, max_threshold: -1.0 }
    }
}

impl FxViewDistances {
    pub(super) fn read(values: &Values) -> Self {
        let distance = |name| values.float(name, -1.0);
        Self {
            min_fade: distance("minFadeDistance"),
            min: distance("minDistance"),
            max_fade: distance("maxFadeDistance"),
            max: distance("maxDistance"),
            min_threshold: distance("minDistanceThreshold"),
            max_threshold: distance("maxDistanceThreshold"),
        }
    }

    /// What the opacity is multiplied by at a distance from the camera.
    pub fn fade(&self, distance: f32) -> f32 {
        if self.min_threshold > 0.0 && distance < self.min_threshold
            || self.max_threshold > 0.0 && distance > self.max_threshold
        {
            return 0.0;
        }
        let mut fade = 1.0;
        if self.min >= 0.0 && self.min_fade > self.min {
            fade *= ((distance - self.min) / (self.min_fade - self.min)).clamp(0.0, 1.0);
        }
        if self.max > 0.0 && self.max_fade >= 0.0 && self.max_fade < self.max {
            fade *= ((self.max - distance) / (self.max - self.max_fade)).clamp(0.0, 1.0);
        }
        fade
    }
}

impl Default for FxBillboardDef {
    fn default() -> Self {
        Self {
            kind: FxBillboardKind::default(),
            textures: [0; 3],
            blend_mode: 2,
            orientation: 1,
            columns: 1,
            total_frames: 1,
            interpolate_frames: true,
            depth_blend: true,
            uniform_scale: false,
            scale_before_rotation: true,
            premultiply_alpha: false,
            layer_opacity_mode: 0,
            octagonal: false,
            scale_variation_x: 1.0,
            scale_variation_y: 1.0,
            distances: FxViewDistances::default(),
            width: None,
            height: None,
            size: None,
            offset: [const { None }; 3],
            color1: None,
            color2: None,
            color3: None,
            rgb_multiplier: None,
            alpha_multiplier: None,
            alpha_threshold: None,
            alpha_fade_threshold: None,
            rotation: [const { None }; 3],
            angular_speed: Default::default(),
            frame_index: None,
            frame_index_offset: None,
            depth_offset: None,
            layers: Default::default(),
            distortion_mode: 1,
            distortion_shape: 0,
            iterations: 1,
            intensity: None,
            radius: None,
            stir_speed: None,
            blur_radius: None,
        }
    }
}

impl FxBillboardDef {
    /// Whether it changes what is behind it, rather than drawing a texture.
    pub fn is_screen_effect(&self) -> bool {
        matches!(self.kind, FxBillboardKind::Distortion | FxBillboardKind::RadialBlur)
    }

    /// None if the action isn't a billboard.
    pub(super) fn read(values: &Values) -> Option<Self> {
        let kind = match values.view.action.r#type {
            600 => FxBillboardKind::PointSprite,
            603 => FxBillboardKind::BillboardEx,
            604 => FxBillboardKind::MultiTexture,
            607 => FxBillboardKind::Distortion,
            608 => FxBillboardKind::RadialBlur,
            _ => return None,
        };
        let def = Self {
            kind,
            uniform_scale: values.bool("uniformScale", false),
            scale_variation_x: values.float("scaleVariationX", 1.0),
            scale_variation_y: values.float("scaleVariationY", 1.0),
            distances: FxViewDistances::read(values),
            offset: ["offsetX", "offsetY", "offsetZ"].map(|name| values.property(name)),
            rgb_multiplier: values.property("rgbMultiplier"),
            alpha_multiplier: values.property("alphaMultiplier"),
            alpha_threshold: values.property("alphaThreshold"),
            ..Self::default()
        };
        Some(if def.is_screen_effect() { def.read_screen_effect(values) } else { def.read_texture(values) })
    }

    fn read_texture(self, values: &Values) -> Self {
        let is_multi = self.kind == FxBillboardKind::MultiTexture;
        let first = if is_multi { "layer1" } else { "texture" };
        let opacity_mode = if is_multi { values.int("unk_ds3_f2_10", 0).clamp(0, 2) } else { 0 };
        Self {
            textures: [first, "layer2", "layer3"].map(|name| values.int(name, 0)),
            blend_mode: values.int("blendMode", 2),
            orientation: values.int("orientation", 1),
            columns: values.int("columns", 1).max(1),
            total_frames: values.int("totalFrames", 1).max(1),
            interpolate_frames: values.bool("interpolateFrames", true),
            depth_blend: values.bool("depthBlend", true),
            scale_before_rotation: values.bool("scaleBeforeRotation", true),
            premultiply_alpha: values.bool("premultiplyAlpha", false),
            layer_opacity_mode: opacity_mode,
            octagonal: values.bool("octagonal", false),
            width: values.property("width"),
            height: values.property("height"),
            size: values.property("size"),
            color1: values.property("color1"),
            color2: values.property("color2"),
            color3: values.property("color3"),
            alpha_fade_threshold: values.property("alphaFadeThreshold"),
            rotation: ["rotationX", "rotationY", "rotationZ"].map(|name| values.property(name)),
            angular_speed: values.angular_speed(),
            frame_index: values.property("frameIndex"),
            frame_index_offset: values.property("frameIndexOffset"),
            depth_offset: values.property("depthOffset"),
            layers: ["layer1", "layer2", "layer3"].map(|name| FxBillboardLayer::read(values, name)),
            ..self
        }
    }

    fn read_screen_effect(self, values: &Values) -> Self {
        let def = Self {
            interpolate_frames: false,
            color1: values.property("color"),
            intensity: values.property("intensity"),
            radius: values.property("radius"),
            stir_speed: values.property("stirSpeed"),
            blur_radius: values.property("blurRadius"),
            ..self
        };
        let normal_map = FxBillboardLayer::read(values, "normalMap");
        let layers = [FxBillboardLayer::default(), normal_map, FxBillboardLayer::default()];
        if def.kind == FxBillboardKind::RadialBlur {
            return Self {
                textures: [values.int("mask", 0), 0, 0],
                distortion_mode: 0,
                iterations: values.int("iterations", 1).clamp(1, 8),
                width: values.property("width"),
                height: values.property("height"),
                layers,
                ..def
            };
        }
        // A distortion has a volume, so facing south means along its node's axes, not the world's
        let orientation = match values.int("orientation", 1) {
            0 | 3 => 2,
            other => other,
        };
        Self {
            textures: [values.int("mask", 0), values.int("normalMap", 0), 0],
            orientation,
            distortion_mode: values.int("mode", 1).clamp(0, 4),
            distortion_shape: values.int("shape", 0).clamp(0, 2),
            width: values.property("sizeX"),
            height: values.property("sizeY"),
            layers,
            ..def
        }
    }

    /// None if there is nothing to draw.
    pub fn evaluate(&self, at: &FxParticleOutput, host: &dyn FxHost) -> Option<FxBillboardInstance> {
        let context = &at.context(host);
        let (width, height) = self.size(at, context);
        let color = self.color(at, context);
        if color.w <= 0.0 || width == 0.0 || height == 0.0 || color.w.is_nan() || width.is_nan() || height.is_nan() {
            return None;
        }

        let node = at.node.world();
        let [x, y, z] = [0, 1, 2].map(|i| scalar(&self.offset[i], context, 0.0));
        let offset = Vector3::new(x, y, z);
        let moved = at.position + offset.transform_normal(node);
        let position = if offset == Vector3::ZERO { at.position } else { moved };
        let [x, y, z] = [0, 1, 2].map(|i| self.angular_speed[i].angle(&self.rotation[i], context));
        let (layer_uvs, layer_colors) = self.layers(context);
        Some(FxBillboardInstance {
            position,
            size: Vector2::new(width, height),
            rotation: Vector3::new(x, y, z),
            frame: self.start_frame(context) + scalar(&self.frame_index_offset, context, 0.0),
            color,
            alpha_threshold: scalar(&self.alpha_threshold, context, 0.0) / 255.0,
            alpha_fade_threshold: scalar(&self.alpha_fade_threshold, context, 0.0) / 255.0,
            depth_offset: scalar(&self.depth_offset, context, 0.0),
            node_right: Vector3::UNIT_X.transform_normal(node).normalize(),
            node_up: Vector3::UNIT_Y.transform_normal(node).normalize(),
            layer_uvs,
            layer_colors,
        })
    }

    fn size(&self, at: &FxParticleOutput, context: &FxEvalContext) -> (f32, f32) {
        let (mut width, mut height) = if self.kind == FxBillboardKind::PointSprite {
            let size = scalar(&self.size, context, 1.0);
            (size, size)
        } else {
            let width = scalar(&self.width, context, 1.0);
            (width, if self.uniform_scale { width } else { scalar(&self.height, context, 1.0) })
        };
        if let Some(config) = at.node.config() {
            let scale = scalar(&config.particle_scale_x, context, 1.0);
            width *= scale;
            height *= if config.uniform_scale { scale } else { scalar(&config.particle_scale_y, context, 1.0) };
        }
        let seed = at.particle.seed;
        width *= vary(self.scale_variation_x, seed, 0x51_ED27);
        height *= vary(self.scale_variation_y, seed, 0x2545_F491);
        (width, height)
    }

    fn color(&self, at: &FxParticleOutput, context: &FxEvalContext) -> Vector4 {
        let multipliers = (&self.rgb_multiplier, &self.alpha_multiplier);
        at.color(context, [&self.color1, &self.color2], vector4(&self.color3, context), multipliers)
    }

    /// A random first frame is a whole one, so that particles don't blend two frames all the time.
    fn start_frame(&self, context: &FxEvalContext) -> f32 {
        match &self.frame_index {
            Some(index) if index.modifiers().is_empty() => index.scalar(context),
            Some(index) => index.scalar(context).floor(),
            None => 0.0,
        }
    }

    fn layers(&self, context: &FxEvalContext) -> ([Vector4; 3], [Vector4; 3]) {
        if self.is_screen_effect() {
            let own = Vector4::new(
                scalar(&self.intensity, context, 1.0),
                scalar(&self.radius, context, 1.0),
                scalar(&self.stir_speed, context, 60.0) * context.particle_age * RADIANS,
                scalar(&self.blur_radius, context, 0.5),
            );
            return ([WHOLE_TEXTURE, self.layers[1].uv(context), own], [Vector4::ONE; 3]);
        }
        if self.kind == FxBillboardKind::MultiTexture {
            let uvs = [0, 1, 2].map(|i| self.layers[i].uv(context));
            return (uvs, [0, 1, 2].map(|i| vector4(&self.layers[i].color, context).clamp01()));
        }
        ([WHOLE_TEXTURE; 3], [Vector4::ONE; 3])
    }
}

/// A degree in radians.
pub(super) const RADIANS: f32 = std::f32::consts::PI / 180.0;

/// A particle's own factor between the variation and 1.
pub(super) fn vary(variation: f32, seed: u32, purpose: u32) -> f32 {
    if variation == 1.0 {
        1.0
    } else {
        variation + (1.0 - variation) * hash_unit(seed, purpose)
    }
}

impl FxAxisSpeed {
    /// The angle after turning since the particle was emitted.
    pub(super) fn angle(&self, start: &Option<FxValue>, context: &FxEvalContext) -> f32 {
        let start = scalar(start, context, 0.0);
        match &self.speed {
            Some(speed) => {
                start + speed.scalar(context) * scalar(&self.multiplier, context, 1.0) * context.particle_age
            }
            None => start,
        }
    }
}

impl FxBillboardLayer {
    fn read(values: &Values, name: &str) -> Self {
        let value = |of: &str| values.property(&format!("{name}{of}"));
        Self {
            color: value("Color"),
            speed_u: value("SpeedU"),
            speed_v: value("SpeedV"),
            offset_u: value("OffsetU"),
            offset_v: value("OffsetV"),
            scale_u: value("ScaleU"),
            scale_v: value("ScaleV"),
        }
    }

    fn uv(&self, context: &FxEvalContext) -> Vector4 {
        let moved = |offset, speed| scalar(offset, context, 0.0) + scalar(speed, context, 0.0) * context.particle_age;
        Vector4::new(
            moved(&self.offset_u, &self.speed_u),
            moved(&self.offset_v, &self.speed_v),
            scalar(&self.scale_u, context, 1.0),
            scalar(&self.scale_v, context, 1.0),
        )
    }
}
