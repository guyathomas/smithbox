use crate::util::{assert_zeros, count, file_enum, len32, to_i32};
use sb_io::{Color, Error, Reader, Result, SoulsFile, Vector3, Writer};
use serde::{Deserialize, Serialize};
use std::hash::{BuildHasher, RandomState};
use std::time::{SystemTime, UNIX_EPOCH};

/// A collection of light sources in a map, used from BB onwards. Extension: .btl
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Btl {
    pub version: i32,
    /// The size of each light, which decides the fields they have.
    pub light_size: i32,
    /// Whether offsets are 64-bit; follows from the light size when reading.
    pub long_offsets: bool,
    pub lights: Vec<Light>,
}

file_enum! {
    LightType: u32 {
        /// Omnidirectional light.
        Point = 0,
        /// Cone of light.
        Spot = 1,
        /// Light at a constant angle.
        Directional = 2,
    }
}

/// A light source.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Light {
    pub name: String,
    pub r#type: LightType,
    pub position: Vector3,
    /// In radians.
    pub rotation: Vector3,
    /// Distance the light shines.
    pub radius: f32,
    /// The alpha isn't stored.
    pub diffuse_color: Color,
    pub diffuse_power: f32,
    /// The alpha isn't stored.
    pub specular_color: Color,
    pub specular_power: f32,
    pub cast_shadows: bool,
    pub shadow_color: Color,
    pub flicker_interval_min: f32,
    pub flicker_interval_max: f32,
    pub flicker_brightness_mult: f32,
    pub vertical_fov: f32,
    pub horizontal_fov: f32,
    pub near_distance: f32,
    pub event_id: i32,
    pub translucency_intensity: f32,
    pub translucency_power: f32,
    /// Depth bias of the light's shadow map in the range of -7 to 7. Offsets the depth of shadows cast by this light.
    pub shadow_depth_bias: i8,
    /// Unknown. Likely inverts the face culling test for the shadow pass.
    pub shadow_model_cull_flip: bool,
    pub source_radius: f32,
    pub shadow_intensity: f32,
    pub bakes_irradiance_volume_direct: bool,
    pub bakes_irradiance_volume_indirect: bool,
    pub caches_shadow: bool,
    pub bakes_shadow: bool,
    pub view_distance: f32,
    /// Not present before Sekiro, like the fields after it up to `unk_e5`.
    pub irradiance_volume_direct_scale: f32,
    pub irradiance_volume_indirect_scale: f32,
    pub scattering_scale: f32,
    pub scattering_flicker_influence: f32,
    /// Scattering anisotropy in volumetric fog, -1 to 1.
    pub scattering_g: f32,
    /// Whether `scattering_g` replaces the fog's own anisotropy for this light.
    pub overrides_scattering_g: bool,
    pub anti_exposure_rate: f32,
    /// The lowest shadow quality level this light casts shadows at. Only read in version 18 (ER, AC6); always 1 or 5
    /// there, 0 in Sekiro's version 16.
    pub shadow_spec_level: u8,
    /// Unknown. Only read in version 19 (NR). Always 0 in retail files.
    pub unk_e5: i8,
    /// Whether `projection_texture_name` is used. Spot lights only. Never set in retail files.
    pub uses_projection_texture: bool,
    /// Name of a texture projected by a spot light. Never set in retail files.
    pub projection_texture_name: String,
    /// Not read by DS3, Sekiro, ER, NR or AC6; always true in retail files.
    pub unk1c: bool,
    pub unk30: f32,
    pub unk34: f32,
    /// Not read by DS3, Sekiro, ER, NR or AC6; always 4 from Sekiro on (DS3: 4, 2, or 0 on directional lights).
    pub unk50: i32,
    pub unk54: f32,
    pub unk5c: i32,
    pub unk64: [u8; 4],
    pub unk68: f32,
    pub unk70: f32,
    pub unk84: [u8; 4],
    pub unk88: f32,
    pub unk90: f32,
    /// Which of two banks of light kinds the light is drawn with: 0 is standard, 1 is probably the legacy lighting
    /// path. Usually 1 in DS3, always 0 from Sekiro on; not read from ER on.
    pub lighting_model: u8,
    /// Unknown. When nonzero, sets a bit of the runtime light's mask.
    pub unk_a1: u8,
    /// Only present in version 15 (2 files in ER, which doesn't read it).
    pub unk_e8: i32,
    /// Only present in version 15 (2 files in ER, which doesn't read it).
    pub unk_ec: i32,
    /// The first part of the unique ID: when the light was created, as a Unix time in seconds.
    pub unique_id_time: u32,
    /// The other parts look random.
    pub unique_id_part1: u32,
    pub unique_id_part2: u32,
    pub unique_id_part3: u32,
}

impl Default for Btl {
    fn default() -> Self {
        Self { version: 16, light_size: 0xE8, long_offsets: true, lights: Vec::new() }
    }
}

const WHITE: Color = Color { r: 255, g: 255, b: 255, a: 255 };

impl Default for Light {
    /// A light with a new unique ID.
    fn default() -> Self {
        let mut light = Self {
            name: String::new(),
            r#type: LightType::Point,
            position: Vector3::default(),
            rotation: Vector3::default(),
            radius: 10.0,
            diffuse_color: WHITE,
            diffuse_power: 1.0,
            specular_color: WHITE,
            specular_power: 1.0,
            cast_shadows: false,
            shadow_color: Color { r: 0, g: 0, b: 0, a: 100 },
            flicker_interval_min: 0.0,
            flicker_interval_max: 0.0,
            flicker_brightness_mult: 1.0,
            vertical_fov: 0.0,
            horizontal_fov: 0.0,
            near_distance: 0.0,
            event_id: -1,
            translucency_intensity: 1.0,
            translucency_power: 1.0,
            shadow_depth_bias: 2,
            shadow_model_cull_flip: true,
            source_radius: 1.0,
            shadow_intensity: 0.0,
            bakes_irradiance_volume_direct: false,
            bakes_irradiance_volume_indirect: false,
            caches_shadow: false,
            bakes_shadow: false,
            view_distance: 0.0,
            irradiance_volume_direct_scale: 0.0,
            irradiance_volume_indirect_scale: 0.0,
            scattering_scale: 0.0,
            scattering_flicker_influence: 0.0,
            scattering_g: 0.0,
            overrides_scattering_g: false,
            anti_exposure_rate: 0.0,
            shadow_spec_level: 0,
            unk_e5: 0,
            uses_projection_texture: false,
            projection_texture_name: String::new(),
            unk1c: true,
            unk30: 0.0,
            unk34: 0.0,
            unk50: 4,
            unk54: 0.0,
            unk5c: -1,
            unk64: [0, 0, 0, 1],
            unk68: 0.0,
            unk70: 0.0,
            unk84: [0; 4],
            unk88: 0.0,
            unk90: 0.0,
            lighting_model: 0,
            unk_a1: 0,
            unk_e8: 0,
            unk_ec: 0,
            unique_id_time: 0,
            unique_id_part1: 0,
            unique_id_part2: 0,
            unique_id_part3: 0,
        };
        light.regenerate_unique_id();
        light
    }
}

impl SoulsFile for Btl {
    /// Nothing in the file identifies it.
    fn matches(_br: &mut Reader) -> Result<bool> {
        Err(Error::unsupported("BTL files can only be told by their extension"))
    }

    fn read_from(br: &mut Reader) -> Result<Self> {
        br.big_endian = false;
        br.assert_i32(&[2])?;
        let version = br.assert_i32(&[1, 2, 5, 6, 15, 16, 18, 19])?;
        let light_count = count(br.read_i32()?)?;
        let names_length = br.read_i32()?;
        br.assert_i32(&[0])?;
        let light_size = br.assert_i32(&[0xC0, 0xC8, 0xE8, 0xF0])?;
        br.assert_pattern(0x24, 0)?;
        let long_offsets = light_size != 0xC0;
        br.varint_long = long_offsets;

        let names_start = br.position();
        br.skip(names_length.into());
        let lights = (0..light_count).map(|_| Light::read(br, names_start, light_size)).collect::<Result<_>>()?;
        Ok(Self { version, light_size, long_offsets, lights })
    }

    fn write_to(&self, bw: &mut Writer) -> Result<()> {
        bw.big_endian = false;
        bw.varint_long = self.long_offsets;
        bw.write_i32s(&[2, self.version, len32(&self.lights)?]);
        bw.reserve_i32("NamesLength")?;
        bw.write_i32s(&[0, self.light_size]);
        bw.write_pattern(0x24, 0);

        let names_start = bw.position();
        let mut write_name = |name: &str| {
            let offset = bw.position() - names_start;
            bw.write_utf16(name, true);
            // The games' files have the padding that would be right before the name after it
            if offset % 0x10 != 0 {
                bw.write_pattern((0x10 - offset % 0x10) as usize, 0);
            }
            offset
        };
        let name_offsets: Vec<i64> = self.lights.iter().map(|light| write_name(&light.name)).collect();
        // Projection texture names follow the light names; 0 means none
        let texture_offsets: Vec<i64> = self
            .lights
            .iter()
            .map(|light| match light.projection_texture_name.as_str() {
                "" => 0,
                name => write_name(name),
            })
            .collect();

        let names_length = to_i32(bw.position() - names_start)?;
        bw.fill_i32("NamesLength", names_length)?;
        for ((light, name_offset), texture_offset) in self.lights.iter().zip(name_offsets).zip(texture_offsets) {
            light.write(bw, name_offset, texture_offset, self.light_size);
        }
        Ok(())
    }
}

fn read_rgb(br: &mut Reader) -> Result<Color> {
    Ok(Color { r: br.read_u8()?, g: br.read_u8()?, b: br.read_u8()?, a: 255 })
}

fn read_4_bytes(br: &mut Reader) -> Result<[u8; 4]> {
    Ok([br.read_u8()?, br.read_u8()?, br.read_u8()?, br.read_u8()?])
}

impl Light {
    /// Gives this light a new unique ID, as a light created now would get: the current time and three random parts.
    pub fn regenerate_unique_id(&mut self) {
        self.unique_id_time = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |time| time.as_secs() as u32);
        // Each new state has random keys
        let random = || RandomState::new().hash_one(0) as u32;
        self.unique_id_part1 = random();
        self.unique_id_part2 = random();
        self.unique_id_part3 = random();
    }

    fn read(br: &mut Reader, names_start: i64, light_size: i32) -> Result<Self> {
        // The parts of the ID are big-endian, so their hex reads in the same order as the file's bytes
        br.big_endian = true;
        let unique_id = [br.read_u32(), br.read_u32(), br.read_u32(), br.read_u32()];
        br.big_endian = false;
        let [unique_id_time, unique_id_part1, unique_id_part2, unique_id_part3] = unique_id;

        let name_offset = br.read_varint()?;
        let mut light = Self {
            unique_id_time: unique_id_time?,
            unique_id_part1: unique_id_part1?,
            unique_id_part2: unique_id_part2?,
            unique_id_part3: unique_id_part3?,
            name: br.get_utf16(names_start.saturating_add(name_offset))?,
            r#type: br.read_u32()?.try_into()?,
            unk1c: br.read_bool()?,
            diffuse_color: read_rgb(br)?,
            diffuse_power: br.read_f32()?,
            specular_color: read_rgb(br)?,
            cast_shadows: br.read_bool()?,
            specular_power: br.read_f32()?,
            vertical_fov: br.read_f32()?,
            unk30: br.read_f32()?,
            unk34: br.read_f32()?,
            position: br.read_vector3()?,
            rotation: br.read_vector3()?,
            unk50: br.read_i32()?,
            unk54: br.read_f32()?,
            radius: br.read_f32()?,
            unk5c: br.read_i32()?,
            ..Self::default()
        };
        assert_zeros(br, 1)?;
        light.unk64 = read_4_bytes(br)?;
        light.unk68 = br.read_f32()?;
        light.shadow_color = br.read_rgba()?;
        light.unk70 = br.read_f32()?;
        light.flicker_interval_min = br.read_f32()?;
        light.flicker_interval_max = br.read_f32()?;
        light.flicker_brightness_mult = br.read_f32()?;
        light.event_id = br.read_i32()?;
        light.unk84 = read_4_bytes(br)?;
        light.unk88 = br.read_f32()?;
        assert_zeros(br, 1)?;
        light.unk90 = br.read_f32()?;
        assert_zeros(br, 1)?;
        light.translucency_intensity = br.read_f32()?;
        light.translucency_power = br.read_f32()?;
        light.lighting_model = br.read_u8()?;
        light.unk_a1 = br.read_u8()?;
        light.shadow_depth_bias = br.read_i8()?;
        light.shadow_model_cull_flip = br.read_bool()?;
        light.source_radius = br.read_f32()?;
        light.uses_projection_texture = br.read_bool()?;
        br.assert_u8(&[0])?;
        br.assert_i16(&[0])?;
        light.shadow_intensity = br.read_f32()?;
        let texture_offset = br.read_varint()?;
        if texture_offset != 0 {
            light.projection_texture_name = br.get_utf16(names_start.saturating_add(texture_offset))?;
        }
        light.horizontal_fov = br.read_f32()?;
        light.near_distance = br.read_f32()?;
        light.bakes_irradiance_volume_direct = br.read_bool()?;
        light.bakes_irradiance_volume_indirect = br.read_bool()?;
        light.caches_shadow = br.read_bool()?;
        light.bakes_shadow = br.read_bool()?;
        light.view_distance = br.read_f32()?;

        if light_size > 0xC8 {
            light.irradiance_volume_direct_scale = br.read_f32()?;
            light.irradiance_volume_indirect_scale = br.read_f32()?;
            light.scattering_scale = br.read_f32()?;
            light.scattering_flicker_influence = br.read_f32()?;
            light.scattering_g = br.read_f32()?;
            light.overrides_scattering_g = br.assert_i32(&[0, 1])? == 1;
            light.anti_exposure_rate = br.read_f32()?;
            light.shadow_spec_level = br.read_u8()?;
            light.unk_e5 = br.read_i8()?;
            br.assert_i16(&[0])?;
        }
        if light_size > 0xE8 {
            light.unk_e8 = br.read_i32()?;
            light.unk_ec = br.read_i32()?;
        }
        Ok(light)
    }

    fn write(&self, bw: &mut Writer, name_offset: i64, texture_offset: i64, light_size: i32) {
        bw.big_endian = true;
        bw.write_u32s(&[self.unique_id_time, self.unique_id_part1, self.unique_id_part2, self.unique_id_part3]);
        bw.big_endian = false;
        let write_rgb = |bw: &mut Writer, color: Color| bw.write_bytes(&[color.r, color.g, color.b]);

        bw.write_varint(name_offset);
        bw.write_u32(self.r#type as u32);
        bw.write_bool(self.unk1c);
        write_rgb(bw, self.diffuse_color);
        bw.write_f32(self.diffuse_power);
        write_rgb(bw, self.specular_color);
        bw.write_bool(self.cast_shadows);
        bw.write_f32s(&[self.specular_power, self.vertical_fov, self.unk30, self.unk34]);
        bw.write_vector3(self.position);
        bw.write_vector3(self.rotation);
        bw.write_i32(self.unk50);
        bw.write_f32(self.unk54);
        bw.write_f32(self.radius);
        bw.write_i32(self.unk5c);
        bw.write_i32(0);
        bw.write_bytes(&self.unk64);
        bw.write_f32(self.unk68);
        bw.write_rgba(self.shadow_color);
        bw.write_f32(self.unk70);
        bw.write_f32s(&[self.flicker_interval_min, self.flicker_interval_max, self.flicker_brightness_mult]);
        bw.write_i32(self.event_id);
        bw.write_bytes(&self.unk84);
        bw.write_f32(self.unk88);
        bw.write_i32(0);
        bw.write_f32(self.unk90);
        bw.write_i32(0);
        bw.write_f32(self.translucency_intensity);
        bw.write_f32(self.translucency_power);
        bw.write_u8(self.lighting_model);
        bw.write_u8(self.unk_a1);
        bw.write_i8(self.shadow_depth_bias);
        bw.write_bool(self.shadow_model_cull_flip);
        bw.write_f32(self.source_radius);
        bw.write_bytes(&[self.uses_projection_texture.into(), 0, 0, 0]);
        bw.write_f32(self.shadow_intensity);
        bw.write_varint(texture_offset);
        bw.write_f32(self.horizontal_fov);
        bw.write_f32(self.near_distance);
        bw.write_bool(self.bakes_irradiance_volume_direct);
        bw.write_bool(self.bakes_irradiance_volume_indirect);
        bw.write_bool(self.caches_shadow);
        bw.write_bool(self.bakes_shadow);
        bw.write_f32(self.view_distance);

        if light_size > 0xC8 {
            bw.write_f32(self.irradiance_volume_direct_scale);
            bw.write_f32(self.irradiance_volume_indirect_scale);
            bw.write_f32(self.scattering_scale);
            bw.write_f32(self.scattering_flicker_influence);
            bw.write_f32(self.scattering_g);
            bw.write_i32(self.overrides_scattering_g.into());
            bw.write_f32(self.anti_exposure_rate);
            bw.write_u8(self.shadow_spec_level);
            bw.write_i8(self.unk_e5);
            bw.write_i16(0);
        }
        if light_size > 0xE8 {
            bw.write_i32(self.unk_e8);
            bw.write_i32(self.unk_ec);
        }
    }
}
