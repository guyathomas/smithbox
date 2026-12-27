use std::sync::Arc;

use parking_lot::Mutex;
use sb_io::{Matrix4x4, Vector2, Vector3, Vector4};

use sb_settings::RenderFilter;
use sb_viewport::{BoundingBox, DrawGroups};
use wgpu::{BindGroupLayout, PrimitiveState};

use crate::debug_primitives::{Primitive, PrimitiveProxy, ProxyLook, Shape};
use crate::gpu_core::{Constants, OutOfMemory, RenderPipelineDesc, ShaderKey};
use crate::mesh_proxies::{MeshScene, ALPHA_BLEND};
use crate::resources::{AccessLevel, Handle, Listener, Use};
use crate::scene_core::{DrawOrder, RenderSet, Renderable, SceneResources, SelectableId};
use crate::scene_pipeline::{record, scene_targets, Record, LINEAR_OUTPUT};
use crate::textures::{TextureKind, TextureResource};

/// What the fog of a box is like: a row of the GPARAM group "FogVolume ParamEditor"
///
/// The files have more: every how many steps the fog is lit and how strong shadows are on it. The boxes of fog here have no shadows, and
/// each step is lit.
#[derive(Debug, Clone, PartialEq)]
pub struct FogBoxSettings {
    /// How far from the camera it appears and is whole. Always, if the second isn't larger.
    pub near_fade: [f32; 2],
    /// How far away it gets thinner and is gone. Never, if the second isn't larger.
    pub far_fade: [f32; 2],
    /// In metres from the sides of the box
    pub edge_fade_distance: f32,
    pub edge_fade_exponent: f32,
    /// How much thinner it is at the top: by `e` to the power of this
    pub height_fall_off: f32,
    /// How far above the height map it is gone
    pub height_map_fade_distance: f32,
    /// How far from the camera there is any. 0 for no end.
    pub max_injecting_depth: f32,

    pub max_sample_count: u32,
    /// How long a step is, as a share of the way through the box. At 0 there are as many as `max_sample_count`.
    pub stepping_distance: f32,
    /// It isn't followed any further when it lets less light through than this
    pub suspended_transmittance: f32,

    /// Of a light in place of the sun, see [`angle_to_direction`](crate::scene_pipeline::angle_to_direction)
    pub light_angle: Option<Vector2>,
    /// The light towards the sun and away from it, with the intensity in the last number
    pub light_color: Vector4,
    pub opposite_color: Vector4,
    pub ambient_color: Vector4,
    /// How much of the colour map is taken, from 0 to 1
    pub color_map_intensity: f32,
    pub color_map_tiling: Vector2,

    pub density: f32,

    pub noise_octaves: u32,
    /// For each metre
    pub noise_frequency: f32,
    /// By how much each octave has a higher frequency, and by how much it counts less
    pub noise_lacunarity: f32,
    pub noise_gain: f32,
    pub noise_offset: f32,

    /// In metres for each second
    pub scroll_speed: Vector3,
    /// How fast the finer octaves are, as a share of that
    pub scroll_detail_scale: f32,
}

impl Default for FogBoxSettings {
    fn default() -> Self {
        Self {
            near_fade: [0.0; 2],
            far_fade: [0.0; 2],
            edge_fade_distance: 0.25,
            edge_fade_exponent: 2.5,
            height_fall_off: 0.0,
            height_map_fade_distance: 0.0,
            max_injecting_depth: 0.0,
            max_sample_count: 16,
            stepping_distance: 0.1,
            suspended_transmittance: 0.001,
            light_angle: None,
            light_color: Vector4::ONE,
            opposite_color: Vector4::ONE,
            ambient_color: Vector4::UNIT_W,
            color_map_intensity: 1.0,
            color_map_tiling: Vector2::ONE,
            density: 0.01,
            noise_octaves: 3,
            noise_frequency: 0.1,
            noise_lacunarity: 4.0,
            noise_gain: 0.5,
            noise_offset: 0.0,
            scroll_speed: Vector3::ZERO,
            scroll_detail_scale: 1.0,
        }
    }
}

record! {
    /// As `fogBox` in `FogBox.wgsl`, which says what they mean
    pub struct FogBoxRecord {
        world_to_local: Matrix4x4,
        size_density: Vector4,
        fade: Vector4,
        shape: Vector4,
        noise: Vector4,
        scroll: Vector4,
        towards_sun: Vector4,
        away_from_sun: Vector4,
        ambient: Vector4,
        light: Vector4,
        color_map: Vector4,
        pub(super) numbers: [u32; 4],
        march: Vector4,
    }
}

/// Where a box of fog is and what its fog is like
#[derive(Clone)]
pub struct FogBoxLook {
    /// Places a box from -0.5 to 0.5
    pub world: Matrix4x4,
    pub settings: FogBoxSettings,
    /// How high the fog goes, seen from above, from 0 at the floor of the box to 1. `None` for all of it.
    pub height_map: Option<Handle<TextureResource>>,
    /// Colours the fog, seen from above
    pub color_map: Option<Handle<TextureResource>>,
    pub visible: bool,
    pub filter: RenderFilter,
    pub groups: Option<Arc<DrawGroups>>,
    pub selects: Option<SelectableId>,
}

impl Default for FogBoxLook {
    fn default() -> Self {
        Self {
            world: Matrix4x4::IDENTITY,
            settings: FogBoxSettings::default(),
            height_map: None,
            color_map: None,
            visible: true,
            filter: RenderFilter::FogVolume,
            groups: None,
            selects: None,
        }
    }
}

impl FogBoxLook {
    pub(super) fn record(&self) -> FogBoxRecord {
        let s = &self.settings;
        let number = |map: &Option<Handle<TextureResource>>| {
            let texture = map.as_ref()?.get()?;
            (texture.slot.kind() == TextureKind::D2).then(|| texture.slot.index().into())
        };
        let size =
            [Vector3::UNIT_X, Vector3::UNIT_Y, Vector3::UNIT_Z].map(|axis| axis.transform_normal(&self.world).length());
        let angle = s.light_angle.unwrap_or(Vector2::ZERO);
        let has_angle = if s.light_angle.is_some() { 1.0 } else { 0.0 };
        FogBoxRecord {
            world_to_local: self.world.invert().unwrap_or(Matrix4x4::IDENTITY),
            size_density: Vector4::new(size[0], size[1], size[2], s.density),
            fade: Vector4::new(s.near_fade[0], s.near_fade[1], s.far_fade[0], s.far_fade[1]),
            shape: Vector4::new(
                s.edge_fade_distance,
                s.edge_fade_exponent,
                s.height_fall_off,
                s.height_map_fade_distance,
            ),
            noise: Vector4::new(s.noise_frequency, s.noise_lacunarity, s.noise_gain, s.noise_offset),
            scroll: s.scroll_speed.extend(s.scroll_detail_scale),
            towards_sun: s.light_color,
            away_from_sun: s.opposite_color,
            ambient: s.ambient_color,
            light: Vector4::new(angle.x, angle.y, has_angle, s.color_map_intensity),
            color_map: Vector4::new(s.color_map_tiling.x, s.color_map_tiling.y, 0.0, 0.0),
            numbers: [
                number(&self.height_map).unwrap_or(0),
                number(&self.color_map).unwrap_or(0),
                s.noise_octaves,
                s.max_sample_count,
            ],
            march: Vector4::new(s.max_injecting_depth, s.stepping_distance, s.suspended_transmittance, 0.0),
        }
    }
}

impl ProxyLook for FogBoxLook {
    type Pipelines = ();
    const MATERIAL_SIZE: u64 = FogBoxRecord::SIZE;

    fn place(&self) -> Matrix4x4 {
        self.world
    }

    fn material(&self) -> Vec<u8> {
        self.record().to_bytes()
    }

    fn dress(&self, renderable: Renderable) -> Renderable {
        Renderable {
            order: DrawOrder::Transparent,
            filter: self.filter,
            groups: self.groups.clone(),
            visible: self.visible,
            selects: self.selects,
            ..renderable
        }
    }

    fn pipelines(&self, _primitive: &Primitive) {}

    /// A click goes through it
    fn describe(
        primitive: &Primitive,
        _look: (),
        set: RenderSet,
        layouts: &[BindGroupLayout],
    ) -> (RenderPipelineDesc, Option<RenderPipelineDesc>) {
        let main = RenderPipelineDesc {
            shader: ShaderKey::new("FogBox"),
            vertex: "vs_main",
            fragment: Some("fs_main"),
            constants: Constants::new().with(LINEAR_OUTPUT, set == RenderSet::Scene),
            layouts: layouts.to_vec(),
            vertices: Some(Primitive::vertices()),
            primitive: PrimitiveState { topology: primitive.topology(), ..Default::default() },
            // The shader finds what is in front from the depth itself
            depth: Some(wgpu::DepthStencilState {
                depth_compare: Some(wgpu::CompareFunction::Always),
                ..crate::scene_pipeline::depth_state(false)
            }),
            targets: scene_targets(Some(ALPHA_BLEND), false),
        };
        (main, None)
    }
}

/// A box of fog in a scene, which can't be clicked. The [marker](crate::debug_primitives::Marker::FogVolume) of the box is something else.
/// Dropping it takes it out.
pub struct FogBox {
    proxy: PrimitiveProxy<FogBoxLook>,
    /// Those of the height map and of the colour map
    bound: Mutex<[Option<Bound>; 2]>,
}

struct Bound {
    handle: Handle<TextureResource>,
    _listening: (Listener, Use),
}

impl FogBox {
    /// What all of them have
    pub fn shape(resources: &SceneResources) -> Result<Arc<Primitive>, OutOfMemory> {
        Primitive::new(resources, &Shape::solid_box(Vector3::splat(-0.5), Vector3::splat(0.5)))
    }

    /// `shape` is [`FogBox::shape`], and `scene` has to be the one that isn't the overlay
    pub fn new(scene: &Arc<MeshScene>, shape: &Arc<Primitive>, look: FogBoxLook) -> Self {
        let fog = Self { proxy: PrimitiveProxy::new(scene, shape, look), bound: Mutex::default() };
        fog.bind();
        fog
    }

    pub fn look(&self) -> FogBoxLook {
        self.proxy.look()
    }

    /// Changes its fog or where it is, from any thread. `change` can't use the box. Until its textures are loaded it is drawn without them.
    pub fn change(&self, change: impl FnOnce(&mut FogBoxLook)) {
        self.proxy.change(change);
        self.bind();
    }

    /// Whether it is in the scene, so that it is drawn if it is visible
    pub fn is_there(&self) -> bool {
        self.proxy.is_there()
    }

    pub fn bounds(&self) -> BoundingBox {
        self.proxy.bounds()
    }

    /// Has textures loaded and waits for them, if there are others than before
    fn bind(&self) {
        let mut bound = self.bound.lock();
        let look = self.proxy.look();
        let mut before = Vec::new();
        for (bound, wanted) in bound.iter_mut().zip([look.height_map, look.color_map]) {
            if bound.as_ref().map(|bound| &bound.handle) == wanted.as_ref() {
                continue;
            }
            let new = wanted.map(|handle| {
                let refresh = self.proxy.refresher();
                let listener = handle.listen(AccessLevel::Drawing, move |_| refresh());
                Bound { _listening: (listener, handle.acquire()), handle }
            });
            before.push(std::mem::replace(bound, new));
        }
        // They tell their pool, which may call someone
        drop(bound);
    }
}
