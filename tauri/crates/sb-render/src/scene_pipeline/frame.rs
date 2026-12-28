use sb_contract::ProjectType;
use sb_io::{Matrix4x4, Vector2, Vector3, Vector4};
use sb_resources::material_definitions::{MaterialClock, MaterialFeatures};
use sb_settings::ViewportSettings;
use sb_viewport::CameraView;

use super::lighting_set::premultiplied;
use super::{
    angle_to_direction, CubeTextures, Features, LightingProfile, LightingSet, MapLighting, SceneLight, SceneParams,
    ShadowSettings, MAX_LIGHTS,
};

/// What a frame is made of, besides the scene
pub struct FrameInput<'a> {
    /// The size of the picture is that of its rectangle
    pub view: CameraView,
    /// How far ahead of the camera its focus is
    pub focus_distance: f32,
    pub settings: &'a ViewportSettings,
    pub game: ProjectType,
    pub is_map_editor: bool,
    /// For a view that can be lit by a map. Whether it is depends on the settings.
    pub lighting: Option<&'a MapLighting>,
    /// For the parts of a map that name one, from set 1 on
    pub part_lighting: &'a [MapLighting],
    /// Besides the sun, the camera's own and those of the map
    pub lights: &'a [SceneLight],
    pub tables: LightTables,
    /// From [`MaterialClock::time`]
    pub material_time: f32,
    pub nav_volume_slice: NavVolumeSlice,
    /// In the table of cubes
    pub env_map: u32,
    /// For the cubes that a map names
    pub cube_texture: CubeTextures<'a>,
}

/// Where the light of the maps that are open is in the materials. `None` for a view that isn't lit by it.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct LightTables {
    pub volumes: Option<LightVolumes>,
    pub lights: Option<TableRange>,
    /// The first entry
    pub lightmaps: u32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TableRange {
    pub start: u32,
    pub count: u32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LightVolumes {
    pub entries: TableRange,
    /// Brings their light to that of the view, if the map has no exposure
    pub auto_exposure: f32,
}

/// Where nav volumes are cut
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct NavVolumeSlice {
    pub height: f32,
    pub flags: u32,
}

/// What is known of a frame before it is drawn, for the passes
pub struct Frame<'a> {
    pub input: &'a FrameInput<'a>,
    pub features: Features,
    /// Of the map, if it lights this frame
    pub lighting: Option<&'a MapLighting>,
    pub params: SceneParams,
    /// The projection without the jitter in it
    pub projection: Matrix4x4,
    /// The first is that of the view
    pub lighting_sets: Vec<LightingSet>,
    /// What casts the shadows and lights the fog
    pub sun: Sun,
    /// An orthographic or oblique view has no eye: it shows a slab around the camera, also what is behind it. Effects that
    /// are measured from the eye are left out.
    pub is_orthographic: bool,
    /// Linear light
    pub background: [f32; 3],
    pub size: [u32; 2],
    /// Whether anything that is drawn may give off light, see
    /// [`DrawList::can_glow`](crate::scene_core::DrawList::can_glow). Known once the lists are filled.
    pub can_glow: bool,
    pub depth: DepthStatus,
}

/// What the depth passes actually drew. Culling can leave all cascades
/// inactive even while shadow rendering is selected in the settings.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct DepthStatus {
    pub cascade_count: u32,
    pub ends: [f32; 4],
    pub rain: Option<([f32; 2], u32)>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sun {
    /// The one it travels in
    pub direction: Vector3,
    pub intensity: f32,
}

/// How the shadows of the sun are drawn
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShadowRequest {
    /// The one they are cast in
    pub direction: Vector3,
    pub settings: ShadowSettings,
    /// In an orthographic view they are fitted around what is so far ahead of the camera
    pub focus_distance: Option<f32>,
}

impl<'a> Frame<'a> {
    pub fn new(input: &'a FrameInput<'a>) -> Self {
        let FrameInput { view, settings, .. } = input;
        let features = Features::new(settings, input.game, input.is_map_editor);
        let is_lit_by_map = settings.Viewport_Map_Lighting && features.has_full_lighting();
        let lighting = input.lighting.filter(|_| is_lit_by_map);
        let exposure = lighting.map(|lighting| lighting.exposure * settings.Viewport_Map_Lighting_Exposure_Scale);
        let is_orthographic = view.projection.m34.abs() < 1e-6;

        let mut params = SceneParams::new(view.projection, view.drawn_view, view.position.extend(0.0));
        params.env_map = input.env_map;
        fill_look(&mut params, input, &features);
        if is_orthographic {
            // Its eye is in the middle of what it shows, where the clip would make a hole
            params.camera_clip.x = 0.0;
        }

        // Without most of its lighting, a map's lights stand out better on a darker base
        let base = settings.Viewport_Map_Lights_Only_Base_Scale.clamp(0.0, 1.0);
        let base = if features.map_lights_only { base } else { 1.0 };
        params.ambient_light_mult = base;
        fill_lights(&mut params, input, &features);
        fill_volumes(&mut params, input, &features, exposure);

        let own_sun = vector(settings.Viewport_Scene_Sun_Color).extend(settings.Viewport_Scene_Sun_Intensity * base);
        let mut sun = Sun { direction: vector(settings.Viewport_Scene_Light_Direction), intensity: own_sun.w };
        let mut lighting_sets = Vec::new();
        if let Some((lighting, exposure)) = lighting.zip(exposure) {
            sun = Sun { direction: lighting.sun.direction(), intensity: lighting.sun.diffuse.w * exposure };
            let has_models = lighting.models.is_some() && settings.Viewport_Map_Lighting_Model_Lights;
            let camera_yaw = has_models.then(|| camera_yaw(&view.drawn_view));
            // Where a game has light probes, they are all the light from around
            let hemisphere_in_volumes =
                settings.Viewport_Map_Lighting_Hemi_Inside_Volumes && !LightingProfile::of(input.game).has_light_probes;
            params.map_lighting_flags = 1 | u32::from(hemisphere_in_volumes) << 1 | u32::from(has_models) << 2;
            params.env_map_scale = premultiplied(lighting.env_map_scale, 1.0);
            params.env_map_saturate = lighting.env_map_saturate;
            fill_wet(&mut params, lighting, features.post_effects && settings.Viewport_Post_Wet);

            let cubes = settings.Viewport_Map_DrawParam_Env_Lighting.then_some(input.cube_texture);
            let sets = std::iter::once(lighting).chain(input.part_lighting).take(LightingSet::MAX);
            lighting_sets.extend(sets.map(|lighting| LightingSet::of_map(lighting, exposure, camera_yaw, cubes)));
        } else {
            lighting_sets.push(LightingSet::of_sun(sun.direction, own_sun));
        }
        let density = lighting.map_or(1.0, |lighting| lighting.shadow.density.clamp(0.0, 1.0));
        params.shadow_strength = settings.Viewport_Shadow_Strength.clamp(0.0, 1.0) * density;

        let side = |side: i32| side.max(1) as u32;
        Self {
            input,
            features,
            lighting,
            params,
            projection: view.projection,
            lighting_sets,
            sun,
            is_orthographic,
            background: background(settings, lighting),
            size: [side(view.rect.width), side(view.rect.height)],
            can_glow: false,
            depth: DepthStatus::default(),
        }
    }

    /// Whether the sun casts shadows, and how
    pub fn shadows(&self) -> Option<ShadowRequest> {
        let is_on = self.input.settings.Viewport_Shadows && self.sun.intensity > 0.0;
        (is_on && self.features.has_full_lighting()).then(|| {
            let settings = self.lighting.map_or_else(ShadowSettings::default, |lighting| lighting.shadow);
            ShadowRequest {
                direction: settings.light_angle.map_or(self.sun.direction, angle_to_direction),
                settings,
                focus_distance: self.is_orthographic.then_some(self.input.focus_distance),
            }
        })
    }

    /// Whether surfaces are wet, and only where the rain reaches them
    pub fn needs_rain_map(&self) -> bool {
        let is_wet = self.params.wet_albedo.w > 0.0 || self.params.wet_shininess.y > 0.0;
        is_wet && self.input.settings.Viewport_Post_Wet_Rain_Mask
    }

    /// Displacement from the steady projection to this frame's depth buffer, in normalized device coordinates.
    pub(super) fn jitter_offset(&self) -> [f32; 2] {
        let original = self.projection;
        let projection = self.params.projection;
        if original.m34.abs() > 1e-6 {
            [(projection.m31 - original.m31) / original.m34, (projection.m32 - original.m32) / original.m34]
        } else {
            [projection.m41 - original.m41, projection.m42 - original.m42]
        }
    }

    /// Moves the picture by a part of a pixel, for the temporal anti-aliasing. `number` counts the frames.
    pub(super) fn jitter(&mut self, number: u64) {
        let settings = self.lighting.map(|lighting| lighting.post_effects.anti_alias).unwrap_or_default();
        let by = jitter(number, settings.jitter_count);
        self.params.projection = jittered(&self.projection, by, self.size);
    }
}

/// How meshes and the selection look, which the light doesn't change
fn fill_look(params: &mut SceneParams, input: &FrameInput, features: &Features) {
    let settings = input.settings;
    let tint = if settings.Viewport_Enable_Texturing {
        settings.Viewport_Selection_Tint_Color
    } else {
        settings.Viewport_Untextured_Selection_Tint_Color
    };
    params.selection_color = vector(tint).extend(settings.Viewport_Selection_Tint_Strength);
    params.outline_color = vector(settings.Viewport_Selection_Outline_Color).extend(1.0);
    params.enable_dithering = settings.Viewport_Enable_Selection_Dithering.into();
    params.enable_tinting = settings.Viewport_Enable_Selection_Tint.into();
    params.dither_opacity = settings.Viewport_Selection_Dither_Opacity;
    params.simple_flver_brightness = settings.Viewport_Flat_Model_Brightness;
    params.simple_flver_saturation = settings.Viewport_Flat_Model_Saturation;

    params.material_time = input.material_time;
    params.wind_period = MaterialClock::WIND_PERIOD;
    params.material_features = MaterialFeatures::new(settings, features.is_game).bits();
    params.wind = MaterialClock::wind(settings);

    params.collision_opacity = settings.Viewport_Collision_Opacity.clamp(0.0, 1.0);
    params.nav_volume_slice_height = input.nav_volume_slice.height;
    params.nav_volume_slice_flags = input.nav_volume_slice.flags;

    if settings.Viewport_Camera_Clip_Enabled {
        params.camera_clip.x = settings.Viewport_Camera_Clip_Radius;
    }
    params.wireframe_color =
        vector(settings.Viewport_Wireframe_Line_Color).extend(settings.Viewport_Wireframe_Line_Opacity.clamp(0.0, 1.0));
    params.wireframe_params.x = settings.Viewport_Wireframe_Line_Width.clamp(0.5, 8.0);
    params.wireframe_params.y = if settings.Viewport_Wireframe_Only { 1.0 } else { 0.0 };

    params.lighting_debug_view = match settings.Viewport_Texturing_Mode {
        _ if features.is_game => settings.Viewport_Lighting_Debug_View.clamp(0, 3) as u32,
        1 => 5,
        _ => 4,
    };
}

/// The lights besides the sun. Editor mode has none.
fn fill_lights(params: &mut SceneParams, input: &FrameInput, features: &Features) {
    let settings = input.settings;
    params.direct_light_mult = settings.Viewport_Scene_Direct_Light_Mult;
    params.indirect_light_mult = settings.Viewport_Scene_Indirect_Light_Mult;
    params.scene_brightness = settings.Viewport_Scene_Brightness;
    params.lightmap_start = input.tables.lightmaps;
    if !features.is_game {
        return;
    }
    let camera_light = SceneLight {
        is_enabled: settings.Viewport_Camera_Light,
        position: input.view.position,
        color: vector(settings.Viewport_Camera_Light_Color),
        intensity: settings.Viewport_Camera_Light_Intensity,
        range: settings.Viewport_Camera_Light_Range,
        ..Default::default()
    };
    let lights = std::iter::once(&camera_light).chain(input.lights).filter(|light| light.is_enabled);
    for (record, light) in params.lights.iter_mut().zip(lights.take(MAX_LIGHTS)) {
        *record = light.record();
        params.light_count += 1;
    }
    let of_map = input.tables.lights.unwrap_or_default();
    (params.map_light_start, params.map_light_count) = (of_map.start, of_map.count);
}

/// The light volumes. A map's exposure is also theirs, since both are in the units of the game.
fn fill_volumes(params: &mut SceneParams, input: &FrameInput, features: &Features, map_exposure: Option<f32>) {
    let settings = input.settings;
    let volumes = input.tables.volumes;
    let is_on = settings.Viewport_GI_Enable && features.has_full_lighting();
    let entries = volumes.filter(|_| is_on).map(|volumes| volumes.entries).unwrap_or_default();
    (params.irradiance_volume_start, params.irradiance_volume_count) = (entries.start, entries.count);
    let own = volumes.filter(|_| settings.Viewport_GI_Auto_Exposure).map_or(1.0, |volumes| volumes.auto_exposure);
    params.irradiance_volume_exposure = settings.Viewport_GI_Intensity * map_exposure.unwrap_or(own);
    params.irradiance_volume_flags = settings.Viewport_GI_Normalize_Reflections.into();
}

fn fill_wet(params: &mut SceneParams, lighting: &MapLighting, is_on: bool) {
    let wet = &lighting.post_effects.wet;
    let wetness = if is_on { wet.wetness.clamp(0.0, 1.0) } else { 0.0 };
    params.wet_albedo = wet.override_albedo.xyz().extend(wet.albedo_rate.clamp(0.0, 1.0) * wetness);
    params.wet_shininess = Vector4::new(wet.override_shininess, wet.shininess_rate.clamp(0.0, 1.0) * wetness, 0.0, 0.0);
}

fn background(settings: &ViewportSettings, lighting: Option<&MapLighting>) -> [f32; 3] {
    let color = match lighting.filter(|_| settings.Viewport_Map_Lighting_Background) {
        Some(lighting) => {
            let exposure = lighting.exposure * settings.Viewport_Map_Lighting_Exposure_Scale;
            premultiplied(lighting.background_color, exposure).xyz().max(Vector3::ZERO)
        }
        // It is chosen as it is shown, which is the square root of the light
        None => vector(settings.Viewport_Bg_Color) * vector(settings.Viewport_Bg_Color),
    };
    [color.x, color.y, color.z]
}

fn vector(sb_settings::Vector3 { x, y, z }: sb_settings::Vector3) -> Vector3 {
    Vector3::new(x, y, z)
}

/// Which way the camera looks, on the scale of [`DirectionalLight::angle`](super::DirectionalLight::angle)
fn camera_yaw(view: &Matrix4x4) -> f32 {
    let Some(camera) = view.invert() else { return 0.0 };
    let forward = (-Vector3::UNIT_Z).transform_normal(&camera);
    forward.x.atan2(forward.z)
}

/// From -0.5 to 0.5 of a pixel: the Halton sequence of 2 and 3, which begins again after `count` frames
fn jitter(number: u64, count: i32) -> Vector2 {
    let index = (number % count.max(1) as u64) as u32 + 1;
    let halton = |radix: u32| {
        let (mut result, mut fraction, mut index) = (0.0, 1.0 / radix as f32, index);
        while index > 0 {
            result += (index % radix) as f32 * fraction;
            index /= radix;
            fraction /= radix as f32;
        }
        result
    };
    Vector2::new(halton(2) - 0.5, halton(3) - 0.5)
}

/// `projection` with everything moved by so many pixels
fn jittered(projection: &Matrix4x4, by: Vector2, size: [u32; 2]) -> Matrix4x4 {
    let (x, y) = (by.x * 2.0 / size[0] as f32, by.y * 2.0 / size[1] as f32);
    let mut result = *projection;
    // x and y are divided by w, which is the depth times m34. An orthographic projection keeps w at 1.
    if projection.m34.abs() > 1e-6 {
        result.m31 += x * projection.m34;
        result.m32 += y * projection.m34;
    } else {
        result.m41 += x;
        result.m42 += y;
    }
    result
}
