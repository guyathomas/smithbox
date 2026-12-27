use std::sync::Arc;

use sb_io::{Vector2, Vector3, Vector4};
use wgpu::{BindGroupLayout, CompareFunction, DepthStencilState, PrimitiveState};

use super::{ParticleBlend, ParticleShape, Particles};
use crate::debug_primitives::{Primitive, Shape};
use crate::gpu_core::{Constants, GeometrySlot, OutOfMemory, RenderPipelineDesc, ShaderKey};
use crate::resources::Handle;
use crate::scene_core::{DrawOrder, Instances, MeshDraw, RenderSet, SceneResources};
use crate::scene_pipeline::{depth_state, record, scene_targets, Record, LINEAR_OUTPUT};
use crate::textures::{number_of, TextureResource};

/// Flat particles that look the same
pub type Billboards = Particles<Quad>;

/// What all billboards have as their shape
#[derive(Clone)]
pub struct Quad(Arc<Primitive>);

impl Quad {
    /// It is drawn after the next [flush](crate::gpu_core::GeometryPool::flush)
    pub fn new(resources: &SceneResources) -> Result<Self, OutOfMemory> {
        Primitive::new(resources, &Self::outline()).map(Self)
    }

    pub(super) fn outline() -> Shape {
        let [a, b, c, d] = [(-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)].map(|(x, y)| Vector3::new(x, y, 0.0));
        Shape::triangles([[a, b, c], [a, c, d]])
    }
}

/// Which way a billboard is turned, and which kind of particles a batch has
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Facing {
    /// [`Sprite`]s that are parallel to the screen
    #[default]
    Screen,
    /// To where the camera is, instead of along its plane
    Camera,
    /// To the south of the map, -z
    South,
    /// To the east of the map, +x
    East,
    /// To the south of the node
    NodeSouth,
    /// Upright in the map, turned to the camera
    Yaw,
    /// Upright in the node, turned to the camera
    NodeYaw,
    /// [`Segment`]s of a trail or a line
    Segments,
    /// [`Flare`]s, which are drawn over everything and only as much as their source can be seen
    Flares,
}

impl Facing {
    /// Of the number in the files
    pub fn from_file(orientation: i32) -> Self {
        match orientation {
            0 | 3 => Self::South,
            2 => Self::NodeSouth,
            4 => Self::Yaw,
            5 => Self::East,
            6 => Self::Camera,
            7 => Self::NodeYaw,
            _ => Self::Screen,
        }
    }
}

/// What the second and the third texture do
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum LayerOpacity {
    /// Their colours multiply, and only the first layer has an opacity
    #[default]
    Color,
    /// The brightness of both is an opacity, for textures without one
    Both,
    /// That of the second is, and the third multiplies
    Second,
}

impl LayerOpacity {
    /// Of the number in the files
    pub fn from_file(mode: i32) -> Self {
        match mode {
            1 => Self::Both,
            2 => Self::Second,
            _ => Self::Color,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Distortion {
    /// The middle turns with time, and the rim stays
    #[default]
    Stir,
    /// The middle is turned
    Twist,
    /// A normal map pushes what is behind
    NormalMap,
}

impl Distortion {
    /// Of the number in the files. Those that aren't known look like a normal map.
    pub fn from_file(mode: i32) -> Self {
        match mode {
            0 => Self::Stir,
            2 => Self::Twist,
            _ => Self::NormalMap,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub enum BillboardEffect {
    #[default]
    None,
    /// The texture is multiplied by two more, each with its own [`TextureLayer`]
    Layers { second: Option<Handle<TextureResource>>, third: Option<Handle<TextureResource>>, opacity: LayerOpacity },
    /// It shows what is behind it, bent, in a circle or ellipse. The texture is a mask. `bulges` is for the shapes that aren't flat.
    Distortion { how: Distortion, normal_map: Option<Handle<TextureResource>>, bulges: bool },
    /// As that, but blurred towards the middle
    RadialBlur { iterations: u32, bulges: bool },
}

/// How all billboards of a batch look
#[derive(Debug, Clone, PartialEq)]
pub struct BillboardMaterial {
    pub facing: Facing,
    /// What shows the scene behind it is always [`Alpha`](ParticleBlend::Alpha)
    pub blend: ParticleBlend,
    /// Without one, or while it isn't loaded, there is a soft round spot
    pub texture: Option<Handle<TextureResource>>,
    /// The texture has so many frames, in rows of `columns`
    pub columns: u32,
    pub frames: u32,
    /// A frame goes over into the next one
    pub blends_frames: bool,
    /// How far in front of the scene it is gone, in metres, so that it has soft edges where it meets that. 0 for hard ones.
    pub depth_fade: f32,
    /// The colour of the textures is multiplied by their opacity
    pub multiplies_opacity: bool,
    /// It is stretched after it was turned, so that one that isn't square is skewed
    pub stretches_last: bool,
    /// No texture and no spot, but the colour alone
    pub is_plain: bool,
    pub effect: BillboardEffect,
    pub brightness: f32,
}

impl Default for BillboardMaterial {
    fn default() -> Self {
        Self {
            facing: Facing::Screen,
            blend: ParticleBlend::Alpha,
            texture: None,
            columns: 1,
            frames: 1,
            blends_frames: false,
            depth_fade: 0.0,
            multiplies_opacity: false,
            stretches_last: false,
            is_plain: false,
            effect: BillboardEffect::None,
            brightness: 1.0,
        }
    }
}

record! {
    /// As `fxMaterial` in `FxBillboard.wgsl`
    pub struct BillboardRecord {
        pub(super) textures: [u32; 4],
        sheet: [u32; 4],
        mode: [u32; 4],
        tuning: Vector4,
    }
}

const BLENDS_FRAMES: u32 = 1;
const MULTIPLIES_OPACITY: u32 = 2;
const HAS_LAYERS: u32 = 4;
const STRETCHES_LAST: u32 = 8;
const IS_PLAIN: u32 = 16;
const DISTORTS: u32 = 32;
const BLURS: u32 = 64;
const MULTIPLIES: u32 = 128;
const BULGES: u32 = 256;

impl BillboardMaterial {
    fn shows_scene(&self) -> bool {
        matches!(self.effect, BillboardEffect::Distortion { .. } | BillboardEffect::RadialBlur { .. })
    }

    fn blend(&self) -> ParticleBlend {
        if self.shows_scene() {
            ParticleBlend::Alpha
        } else {
            self.blend
        }
    }

    pub(super) fn record(&self) -> BillboardRecord {
        let mut flags = [
            (self.blends_frames, BLENDS_FRAMES),
            (self.multiplies_opacity, MULTIPLIES_OPACITY),
            (self.stretches_last, STRETCHES_LAST),
            (self.is_plain, IS_PLAIN),
            (self.blend() == ParticleBlend::Multiply, MULTIPLIES),
        ]
        .iter()
        .map(|(is_so, flag)| if *is_so { *flag } else { 0 })
        .sum();
        let (mut layers, mut opacity, mut distortion, mut blurs) = ([0; 2], 0, 0, 1);
        match &self.effect {
            BillboardEffect::None => {}
            BillboardEffect::Layers { second, third, opacity: how } => {
                flags |= HAS_LAYERS;
                layers = [number_of(second), number_of(third)];
                opacity = match how {
                    LayerOpacity::Color => 0,
                    LayerOpacity::Both => 1,
                    LayerOpacity::Second => 2,
                };
            }
            BillboardEffect::Distortion { how, normal_map, bulges } => {
                flags |= DISTORTS | if *bulges { BULGES } else { 0 };
                layers[0] = number_of(normal_map);
                distortion = match how {
                    Distortion::Stir => 0,
                    Distortion::Twist => 1,
                    Distortion::NormalMap => 2,
                };
            }
            BillboardEffect::RadialBlur { iterations, bulges } => {
                flags |= BLURS | if *bulges { BULGES } else { 0 };
                blurs = *iterations;
            }
        }
        let facing = match self.facing {
            Facing::Screen => 0,
            Facing::Camera => 1,
            Facing::South => 2,
            Facing::East => 3,
            Facing::NodeSouth => 4,
            Facing::Yaw => 5,
            Facing::NodeYaw => 6,
            Facing::Segments => 7,
            Facing::Flares => 8,
        };
        BillboardRecord {
            textures: [number_of(&self.texture), layers[0], layers[1], 0],
            sheet: [self.columns.max(1), self.frames.max(1), flags, facing],
            mode: [opacity, distortion, blurs, 0],
            tuning: Vector4::new(self.brightness, self.depth_fade, 0.0, 0.0),
        }
    }
}

/// Where a layer of a texture is on a particle: at its uv times the scale, and moved by the offset
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextureLayer {
    pub offset: Vector2,
    pub scale: Vector2,
}

impl Default for TextureLayer {
    fn default() -> Self {
        Self { offset: Vector2::ZERO, scale: Vector2::ONE }
    }
}

impl TextureLayer {
    fn packed(self) -> Vector4 {
        Vector4::new(self.offset.x, self.offset.y, self.scale.x, self.scale.y)
    }
}

/// How strong a [`Distortion`](BillboardEffect::Distortion) or a [`RadialBlur`](BillboardEffect::RadialBlur) is
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct EffectStrength {
    pub intensity: f32,
    /// Of the part that shows it. At 1 it touches the sides of the particle.
    pub radius: f32,
    /// How far [`Stir`](Distortion::Stir) has turned the middle, in radians
    pub angle: f32,
    /// How far it blurs, as a share of the way to the middle
    pub blur: f32,
}

/// One flat particle. Angles are in radians.
#[derive(Debug, Clone, PartialEq)]
pub struct Sprite {
    pub center: Vector3,
    pub size: Vector2,
    /// Around the normal, and for those that don't face the camera also around their own x and y
    pub turn: Vector3,
    pub color: Vector4,
    /// With a fraction, for materials that [blend frames](BillboardMaterial::blends_frames)
    pub frame: f32,
    /// Below this opacity it isn't drawn, from 0 to 1
    pub cut_below: f32,
    /// Here the opacity starts, and it is stretched so that it still ends at 1
    pub fade_below: f32,
    /// How far it is moved towards the camera
    pub depth_offset: f32,
    /// The second one is also that of a normal map
    pub layers: [TextureLayer; 3],
    /// Only with [`BillboardEffect::Layers`]
    pub layer_colors: [Vector4; 3],
    /// For materials that show the scene behind. It takes the place of the third layer.
    pub strength: Option<EffectStrength>,
    /// The axes of the node, for the materials that face as that does
    pub node_right: Vector3,
    pub node_up: Vector3,
}

impl Default for Sprite {
    fn default() -> Self {
        Self {
            center: Vector3::ZERO,
            size: Vector2::ONE,
            turn: Vector3::ZERO,
            color: Vector4::ONE,
            frame: 0.0,
            cut_below: 0.0,
            fade_below: 0.0,
            depth_offset: 0.0,
            layers: [TextureLayer::default(); 3],
            layer_colors: [Vector4::ONE; 3],
            strength: None,
            node_right: Vector3::UNIT_X,
            node_up: Vector3::UNIT_Y,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SegmentEnd {
    pub position: Vector3,
    /// From the middle to one side
    pub half_width: Vector3,
    pub color: Vector4,
}

/// A piece of a trail or a line, between two ends
#[derive(Debug, Clone, PartialEq)]
pub struct Segment {
    pub ends: [SegmentEnd; 2],
    pub frame: f32,
    pub cut_below: f32,
    pub fade_below: f32,
    pub layer: TextureLayer,
}

/// Light in the lens of the camera, from a source in the scene
#[derive(Debug, Clone, PartialEq)]
pub struct Flare {
    pub source: Vector3,
    /// How large the source is. Five points of it say how much of it can be seen.
    pub source_diameter: f32,
    pub size: Vector2,
    pub color: Vector4,
    /// Where it is on the way from the source, at 0, to its reflection, at 1
    pub offset: f32,
    pub reflection: Reflection,
    /// It is gone when the middle of the screen is so far from the source. 0 for never.
    pub fade_radius: f32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Reflection {
    /// It stays at the source
    #[default]
    None,
    /// Through the middle of the screen
    Radial,
    /// To the other side of the screen, at the same height
    Horizontal,
}

impl Reflection {
    /// Of the number in the files
    pub fn from_file(reflection: i32) -> Self {
        match reflection {
            1 => Self::Radial,
            2 => Self::Horizontal,
            _ => Self::None,
        }
    }
}

/// A particle as the shader reads it, made of a [`Sprite`], a [`Segment`] or a [`Flare`]. The [`Facing`] of the material has to be one for
/// that.
#[derive(Debug, Clone, PartialEq)]
pub struct Billboard([Vector4; 12]);

/// Where the shader finds the number of the material
const MATERIAL_AT: usize = 7 * size_of::<f32>();

/// As two 16-bit shares of 1. The bits stay as they are, as nothing reckons with this number.
fn limits(cut_below: f32, fade_below: f32) -> f32 {
    let share = |value: f32| (value.clamp(0.0, 1.0) * 65535.0).round_ties_even() as u32;
    f32::from_bits(share(cut_below) | share(fade_below) << 16)
}

impl From<&Sprite> for Billboard {
    fn from(sprite: &Sprite) -> Self {
        let third = match sprite.strength {
            Some(EffectStrength { intensity, radius, angle, blur }) => Vector4::new(intensity, radius, angle, blur),
            None => sprite.layers[2].packed(),
        };
        let limits = limits(sprite.cut_below, sprite.fade_below);
        Self([
            sprite.center.extend(sprite.turn.z),
            Vector4::new(sprite.size.x, sprite.size.y, sprite.frame, 0.0),
            sprite.color,
            Vector4::new(sprite.turn.x, sprite.turn.y, limits, sprite.depth_offset),
            sprite.layers[0].packed(),
            sprite.layers[1].packed(),
            third,
            sprite.layer_colors[0],
            sprite.layer_colors[1],
            sprite.layer_colors[2],
            sprite.node_right.extend(0.0),
            sprite.node_up.extend(0.0),
        ])
    }
}

impl From<&Segment> for Billboard {
    fn from(segment: &Segment) -> Self {
        let [a, b] = segment.ends;
        let mut rows = [Vector4::ZERO; 12];
        rows[0] = a.position.extend(0.0);
        rows[1] = Vector4::new(1.0, 1.0, segment.frame, 0.0);
        rows[2] = a.color;
        rows[3] = Vector4::new(0.0, 0.0, limits(segment.cut_below, segment.fade_below), 0.0);
        rows[4] = segment.layer.packed();
        rows[5] = a.half_width.extend(0.0);
        rows[6] = b.half_width.extend(0.0);
        rows[7] = b.color;
        rows[10] = b.position.extend(0.0);
        Self(rows)
    }
}

impl From<&Flare> for Billboard {
    fn from(flare: &Flare) -> Self {
        let reflection = match flare.reflection {
            Reflection::None => 0.0,
            Reflection::Radial => 1.0,
            Reflection::Horizontal => 2.0,
        };
        let mut rows = [Vector4::ZERO; 12];
        rows[0] = flare.source.extend(0.0);
        rows[1] = Vector4::new(flare.size.x, flare.size.y, 0.0, 0.0);
        rows[2] = flare.color;
        rows[3] = Vector4::new(flare.offset, reflection, 0.0, flare.fade_radius);
        rows[4] = TextureLayer::default().packed();
        rows[6] = Vector4::new(flare.source_diameter, 0.0, 0.0, 0.0);
        Self(rows)
    }
}

impl ParticleShape for Quad {
    type Material = BillboardMaterial;
    type Particle = Billboard;
    type Pipelines = (ParticleBlend, bool);
    const PARTICLE_SIZE: u64 = 192;
    const MATERIAL_SIZE: u64 = BillboardRecord::SIZE;
    const FIRST_ROOM: usize = 64;

    fn geometry(&self) -> &GeometrySlot {
        self.0.geometry()
    }

    fn mesh(&self, instances: Instances) -> Option<MeshDraw> {
        self.0.mesh(instances)
    }

    fn textures(material: &BillboardMaterial) -> [Option<Handle<TextureResource>>; 3] {
        let (second, third) = match &material.effect {
            BillboardEffect::Layers { second, third, .. } => (second.clone(), third.clone()),
            BillboardEffect::Distortion { normal_map, .. } => (normal_map.clone(), None),
            BillboardEffect::None | BillboardEffect::RadialBlur { .. } => (None, None),
        };
        [material.texture.clone(), second, third]
    }

    fn record(material: &BillboardMaterial) -> Vec<u8> {
        material.record().to_bytes()
    }

    fn write(&self, particle: &Billboard, number: u32, bytes: &mut Vec<u8>) {
        let start = bytes.len() + MATERIAL_AT;
        particle.0.write(bytes);
        bytes[start..start + 4].copy_from_slice(&number.to_le_bytes());
    }

    fn pipelines(&self, material: &BillboardMaterial) -> (ParticleBlend, bool) {
        (material.blend(), material.facing == Facing::Flares)
    }

    fn order(&self, material: &BillboardMaterial) -> DrawOrder {
        if material.shows_scene() {
            DrawOrder::ScreenEffect
        } else {
            DrawOrder::Transparent
        }
    }

    fn describe(
        &self,
        (blend, is_flare): (ParticleBlend, bool),
        set: RenderSet,
        layouts: &[BindGroupLayout],
    ) -> RenderPipelineDesc {
        // Particles never hide each other. A flare can be somewhere else than its source, so what is there doesn't hide it.
        let depth = depth_state(false);
        let depth = match is_flare {
            true => DepthStencilState { depth_compare: Some(CompareFunction::Always), ..depth },
            false => depth,
        };
        RenderPipelineDesc {
            shader: ShaderKey::new("FxBillboard"),
            vertex: "vs_main",
            fragment: Some("fs_main"),
            constants: Constants::new().with(LINEAR_OUTPUT, set == RenderSet::Scene),
            layouts: layouts.to_vec(),
            vertices: Some(Primitive::vertices()),
            primitive: PrimitiveState { topology: self.0.topology(), ..Default::default() },
            depth: Some(depth),
            targets: scene_targets(blend.state(), false),
        }
    }
}
