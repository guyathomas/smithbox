use sb_io::{Vector3, Vector4};

use super::record::record;
use super::{angle_to_direction, DirectionalLight, EnvLighting, MapLighting};

/// Finds a loaded cube by its name
pub type CubeTextures<'a> = &'a dyn Fn(&str) -> Option<u32>;

record! {
    /// A [`DirectionalLight`] with the exposure in its intensity
    pub struct DirectionalLightRecord {
        /// xyz: the direction it travels in
        pub direction: Vector4,
        /// rgb: its colour, a: its intensity
        pub color: Vector4,
        /// Of its highlights
        pub specular_color: Vector4,
    }
}

impl DirectionalLightRecord {
    const NONE: Self = Self { direction: Vector4::ZERO, color: Vector4::ZERO, specular_color: Vector4::ZERO };
}

record! {
    /// One lighting as shaders read it, in `lightingSets` of `SceneLighting.wgsl`. The first is that of the view. The others
    /// are for parts of a map with a lighting of their own, in Demon's Souls.
    pub struct LightingSet {
        pub sun: DirectionalLightRecord,
        /// The light from above, with its intensity and exposure in the colour
        pub hemi_up: Vector4,
        pub hemi_down: Vector4,
        /// For characters: the sun, Light1, LocalLight1 and LocalLight2 of their own
        pub model_lights: [DirectionalLightRecord; 4],
        pub model_hemi_up: Vector4,
        pub model_hemi_down: Vector4,
        /// rgb: scales the cubes, w: 1 if there are any
        pub env_diffuse_scale: Vector4,
        pub env_specular_scale: Vector4,
        /// In the table of cubes, or [`LightingSet::NO_TEXTURE`]
        pub env_diffuse_texture: u32,
        pub env_specular_textures: [u32; 4],
        _env: [u32; 3],
    }
}

impl LightingSet {
    /// More than these are left out
    pub const MAX: usize = 128;

    /// A cube that isn't loaded, which shaders leave out
    pub const NO_TEXTURE: u32 = u32::MAX;

    /// Lit by a sun alone
    pub fn of_sun(direction: Vector3, color: Vector4) -> Self {
        Self {
            sun: DirectionalLightRecord { direction: direction.extend(0.0), color, specular_color: color },
            hemi_up: Vector4::ZERO,
            hemi_down: Vector4::ZERO,
            model_lights: [DirectionalLightRecord::NONE; 4],
            model_hemi_up: Vector4::ZERO,
            model_hemi_down: Vector4::ZERO,
            env_diffuse_scale: Vector4::ZERO,
            env_specular_scale: Vector4::ZERO,
            env_diffuse_texture: Self::NO_TEXTURE,
            env_specular_textures: [Self::NO_TEXTURE; 4],
            _env: [0; 3],
        }
    }

    /// The lighting of a map. With `camera_yaw` also that of its characters, where Light1 can turn with the camera.
    /// `cube_texture` finds the loaded cube with a name, and is `None` when they are switched off.
    pub fn of_map(
        lighting: &MapLighting,
        exposure: f32,
        camera_yaw: Option<f32>,
        cube_texture: Option<CubeTextures>,
    ) -> Self {
        let sun = &lighting.sun;
        let mut set = Self::of_sun(sun.direction(), with_intensity(sun.diffuse, exposure));
        // The switch isn't asked for here, as in the C#: the sun of a map is always on
        set.sun.specular_color = with_intensity(sun.specular, exposure);
        set.hemi_up = premultiplied(lighting.hemi_up, exposure);
        set.hemi_down = premultiplied(lighting.hemi_down, exposure);
        if let Some(camera_yaw) = camera_yaw {
            let models = lighting.models.as_deref().unwrap_or(lighting);
            let lights = [&models.sun, &models.light1, &models.local_light1, &models.local_light2];
            set.model_lights = lights.map(|light| directional(light, exposure, camera_yaw));
            set.model_hemi_up = premultiplied(models.hemi_up, exposure);
            set.model_hemi_down = premultiplied(models.hemi_down, exposure);
        }
        if let Some(cube_texture) = cube_texture.filter(|_| lighting.env.is_enabled) {
            set.set_env(&lighting.env, exposure, cube_texture);
        }
        set
    }

    fn set_env(&mut self, env: &EnvLighting, exposure: f32, cube_texture: CubeTextures) {
        let find = |name: &Option<String>| {
            let name = name.as_deref().filter(|name| !name.is_empty());
            name.and_then(cube_texture).unwrap_or(Self::NO_TEXTURE)
        };
        self.env_diffuse_scale = premultiplied(env.diffuse_color, exposure);
        self.env_specular_scale = premultiplied(env.specular_color, exposure);
        self.env_diffuse_texture = find(&env.diffuse_texture);
        self.env_specular_textures = env.specular_textures.each_ref().map(find);
    }
}

fn directional(light: &DirectionalLight, exposure: f32, camera_yaw: f32) -> DirectionalLightRecord {
    let exposure = if light.is_enabled { exposure } else { 0.0 };
    let mut angle = light.angle;
    if light.follows_camera {
        angle.y += camera_yaw;
    }
    DirectionalLightRecord {
        direction: angle_to_direction(angle).extend(0.0),
        color: with_intensity(light.diffuse, exposure),
        specular_color: with_intensity(light.specular, exposure),
    }
}

fn with_intensity(color: Vector4, exposure: f32) -> Vector4 {
    color.xyz().extend(color.w * exposure)
}

/// The intensity goes into the colour, and w is 1
pub(super) fn premultiplied(color: Vector4, exposure: f32) -> Vector4 {
    (color.xyz() * color.w * exposure).extend(1.0)
}
