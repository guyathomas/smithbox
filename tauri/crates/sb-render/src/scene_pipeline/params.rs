use sb_io::{Matrix4x4, Vector4};

use super::record::record;

/// More lights than this in [`SceneParams::lights`] are left out. Those of a map are in a table of their own.
pub const MAX_LIGHTS: usize = 16;

record! {
    /// A light of [`SceneParams::lights`]
    pub struct LightRecord {
        /// xyz: where it is, w: its range, or 0 without a limit
        pub position_range: Vector4,
        /// xyz: the direction the light travels in, w: its [kind](super::LightKind)
        pub direction_type: Vector4,
        /// rgb: its colour, a: its intensity
        pub color_intensity: Vector4,
        /// x and y: the cosines of the inner and the outer angle, z: 1 to fade across the range, 2 to do so in a straight
        /// line, w: how far it is at full strength then
        pub spot: Vector4,
    }
}

impl LightRecord {
    pub const NONE: Self = Self {
        position_range: Vector4::ZERO,
        direction_type: Vector4::ZERO,
        color_intensity: Vector4::ZERO,
        spot: Vector4::ZERO,
    };
}

record! {
    /// What every shader of the scene reads of a frame, as `sceneparam` of `SceneParams.wgsl`. [`Frame`](super::Frame) fills
    /// it, and [passes](super::ScenePass) fill what they own.
    ///
    /// The textures that go with it are in [`ViewTextures`](super::ViewTextures). The numbers in the `*_texture` fields are
    /// 1 where there is one to read, and 0 where the default is bound.
    pub struct SceneParams {
        /// With the jitter of the temporal anti-aliasing in it, but not for the overlay
        pub projection: Matrix4x4,
        pub view: Matrix4x4,
        pub eye_position: Vector4,

        /// Which cube texture of the table is the environment
        pub env_map: u32,
        pub ambient_light_mult: f32,
        pub direct_light_mult: f32,
        pub indirect_light_mult: f32,
        pub emissive_map_mult: f32,
        pub scene_brightness: f32,
        pub simple_flver_brightness: f32,
        pub simple_flver_saturation: f32,
        pub selection_color: Vector4,
        pub outline_color: Vector4,
        pub enable_dithering: u32,
        pub enable_tinting: u32,
        pub dither_opacity: f32,

        pub light_count: u32,
        pub lights: [LightRecord; MAX_LIGHTS],

        /// In seconds
        pub material_time: f32,
        /// How many seconds a gust of wind takes to come around
        pub wind_period: f32,
        /// The bits of `MaterialFeatures`
        pub material_features: u32,
        /// Whether what is drawn after the opaque part finds a copy of the depth. The opaque part itself never does.
        pub scene_depth_texture: u32,
        /// x and y: the direction on the world's x and z that the wind blows in, z: its steady force, w: that of its waves
        pub wind: Vector4,

        /// How opaque collision and navmesh faces are
        pub collision_opacity: f32,
        /// The height in the world that nav volumes are cut at
        pub nav_volume_slice_height: f32,
        pub nav_volume_slice_flags: u32,

        /// The first entry of the light volumes in the materials
        pub irradiance_volume_start: u32,
        pub irradiance_volume_count: u32,
        /// Brings the light of the volumes, which is in the game's units, to that of the view
        pub irradiance_volume_exposure: f32,
        /// 1: the reflections of the environment are scaled by the light of the volumes
        pub irradiance_volume_flags: u32,

        /// 1: the light comes from the map's GPARAMs, 2: the hemisphere also adds to the light volumes, 4: characters take
        /// the model lights of the [`LightingSet`](super::LightingSet)
        pub map_lighting_flags: u32,
        /// rgb: scales reflections
        pub env_map_scale: Vector4,
        /// Of reflections: 0 is grey, 1 unchanged
        pub env_map_saturate: f32,

        /// The first entry of the map's lights in the materials
        pub map_light_start: u32,
        pub map_light_count: u32,
        /// The first entry of the lightmaps in the materials
        pub lightmap_start: u32,
        /// What is drawn in place of the lit colour. 0: the lit colour, 1: where the light from around comes from, 2: that
        /// light alone, 3: how much of the sun is let through, 4: Editor mode, 5: that with the normals for Texturing
        /// (Normal). The last two leave out all lighting but the sun and the environment.
        pub lighting_debug_view: u32,
        _map_lighting: [f32; 3],

        /// From the world to the clip space of each part of the sun's shadow map. Its depth is reversed: 1 is nearest to the
        /// sun.
        pub shadow_matrix: [Matrix4x4; 4],
        /// How far from the camera, along its view, each part ends
        pub shadow_splits: Vector4,
        /// How many metres one texel is wide
        pub shadow_texel_sizes: Vector4,
        /// The depth in the map for each metre towards the sun
        pub shadow_depth_scales: Vector4,
        pub shadow_texture: u32,
        pub shadow_cascade_count: u32,
        /// Where shadows start to fade out, and where they are gone
        pub shadow_fade_start: f32,
        pub shadow_fade_end: f32,
        pub shadow_depth_bias: f32,
        pub shadow_slope_bias: f32,
        /// The share of each part that blends into the next
        pub shadow_cascade_fade: f32,
        /// How much of the sun a shadow takes away
        pub shadow_strength: f32,
        /// How many texels the whole map has across, with all parts in it
        pub shadow_map_size: f32,
        _shadow: [f32; 3],

        /// rgb: the albedo that wet surfaces lean towards, a: how far
        pub wet_albedo: Vector4,
        /// x: the shininess that wet surfaces lean towards, y: how far
        pub wet_shininess: Vector4,

        /// The volumetric fog, for what is transparent. What is opaque gets it from a pass of its own.
        pub fog_volume_texture: u32,
        pub fog_near: f32,
        /// ln(far / near)
        pub fog_log_ratio: f32,
        pub fog_slices: f32,
        /// x: where the volume ends, y: where the fog beyond it ends, or 0 without any, z and w: the size of the target
        pub fog_range: Vector4,
        pub fog_density: Vector4,
        pub fog_extinction: Vector4,
        pub fog_sky: Vector4,
        pub fog_direct: Vector4,
        pub fog_opposite: Vector4,
        pub fog_sun: Vector4,

        /// From the world to the map of what the rain reaches, which looks straight down: x and y from -1 to 1 across, z is
        /// the depth, 1 at the top
        pub rain_matrix: Matrix4x4,
        pub rain_texture: u32,
        /// In texels
        pub rain_map_size: f32,
        /// In metres
        pub rain_texel_size: f32,
        /// The depth in the map for each metre of height
        pub rain_depth_scale: f32,

        /// x: what is nearer to the eye than this is left out. 0 leaves out nothing, as in maps of shadows and rain.
        pub camera_clip: Vector4,

        /// rgb: the colour of the lines as it is shown, a: how opaque they are on the surfaces
        pub wireframe_color: Vector4,
        /// x: how many pixels the lines are wide, y: 1 to leave out the surfaces
        pub wireframe_params: Vector4,

        /// The first row of the light clusters in the materials, in units of 16 bytes
        pub light_cluster_start: u32,
        /// 0: there are none in this frame, so that all lights have to be gone through
        pub light_clusters_built: u32,
        _light_cluster: [u32; 2],
        /// x: where the clusters begin, y: how many there are each time the depth doubles, z: where the last one ends
        pub light_cluster_depth: Vector4,
    }
}

impl SceneParams {
    /// For a camera with nothing around it: no light but the sun, no fog, no shadows
    pub fn new(projection: Matrix4x4, view: Matrix4x4, eye_position: Vector4) -> Self {
        let selection = Vector4::new(1.0, 0.5, 0.0, 1.0);
        Self {
            projection,
            view,
            eye_position,
            env_map: 0,
            ambient_light_mult: 1.0,
            direct_light_mult: 1.0,
            indirect_light_mult: 1.0,
            emissive_map_mult: 1.0,
            scene_brightness: 1.0,
            simple_flver_brightness: 1.0,
            simple_flver_saturation: 0.5,
            selection_color: selection,
            outline_color: selection,
            enable_dithering: 1,
            enable_tinting: 1,
            dither_opacity: 0.5,
            light_count: 0,
            lights: [LightRecord::NONE; MAX_LIGHTS],
            material_time: 0.0,
            wind_period: 0.0,
            material_features: 0,
            scene_depth_texture: 0,
            wind: Vector4::ZERO,
            collision_opacity: 1.0,
            nav_volume_slice_height: 0.0,
            nav_volume_slice_flags: 0,
            irradiance_volume_start: 0,
            irradiance_volume_count: 0,
            irradiance_volume_exposure: 0.0,
            irradiance_volume_flags: 0,
            map_lighting_flags: 0,
            env_map_scale: Vector4::ONE,
            env_map_saturate: 1.0,
            map_light_start: 0,
            map_light_count: 0,
            lightmap_start: 0,
            lighting_debug_view: 0,
            _map_lighting: [0.0; 3],
            shadow_matrix: [Matrix4x4::ZERO; 4],
            shadow_splits: Vector4::ZERO,
            shadow_texel_sizes: Vector4::ZERO,
            shadow_depth_scales: Vector4::ZERO,
            shadow_texture: 0,
            shadow_cascade_count: 0,
            shadow_fade_start: 0.0,
            shadow_fade_end: 0.0,
            shadow_depth_bias: 0.0,
            shadow_slope_bias: 0.0,
            shadow_cascade_fade: 0.0,
            shadow_strength: 0.0,
            shadow_map_size: 0.0,
            _shadow: [0.0; 3],
            wet_albedo: Vector4::ZERO,
            wet_shininess: Vector4::ZERO,
            fog_volume_texture: 0,
            fog_near: 0.0,
            fog_log_ratio: 0.0,
            fog_slices: 0.0,
            fog_range: Vector4::ZERO,
            fog_density: Vector4::ZERO,
            fog_extinction: Vector4::ZERO,
            fog_sky: Vector4::ZERO,
            fog_direct: Vector4::ZERO,
            fog_opposite: Vector4::ZERO,
            fog_sun: Vector4::ZERO,
            rain_matrix: Matrix4x4::IDENTITY,
            rain_texture: 0,
            rain_map_size: 0.0,
            rain_texel_size: 0.0,
            rain_depth_scale: 0.0,
            camera_clip: Vector4::ZERO,
            wireframe_color: Vector4::ZERO,
            wireframe_params: Vector4::ZERO,
            light_cluster_start: 0,
            light_clusters_built: 0,
            _light_cluster: [0; 2],
            light_cluster_depth: Vector4::ZERO,
        }
    }
}
