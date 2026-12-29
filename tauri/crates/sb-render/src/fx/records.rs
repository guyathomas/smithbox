use sb_io::{Matrix4x4, Vector2, Vector3, Vector4};

use crate::scene_pipeline::Record;

/// A batch's constants. Models use only the first texture and the atlas, blend, lit and brightness fields.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Material {
    pub textures: [u32; 3],
    pub layers: u32,
    pub columns: u32,
    pub total_frames: u32,
    pub flags: u32,
    pub orientation: u32,
    pub blend: u32,
    pub opacity_mode: u32,
    /// Distortion mode in bits 0..4, shape in 4..8, blur iterations in 8..16.
    pub screen_params: u32,
    pub brightness: f32,
    pub depth_fade: f32,
}

impl Material {
    pub const INTERPOLATE: u32 = 1;
    pub const DEPTH_BLEND: u32 = 2;
    pub const PREMULTIPLY: u32 = 4;
    pub const MULTI_TEXTURE: u32 = 8;
    pub const ROTATE_BEFORE_SCALE: u32 = 16;
    pub const SOLID: u32 = 32;
    pub const DISTORTION: u32 = 64;
    pub const RADIAL_BLUR: u32 = 128;
    pub const LENS_FLARE: u32 = 256;
    /// For particles with model geometry only.
    pub const LIT: u32 = 1;
}

impl Default for Material {
    fn default() -> Self {
        Self {
            textures: [0; 3],
            layers: 1,
            columns: 1,
            total_frames: 1,
            flags: 0,
            orientation: 0,
            blend: 2,
            opacity_mode: 0,
            screen_params: 0,
            brightness: 1.0,
            depth_fade: 0.0,
        }
    }
}

impl Record for Material {
    const SIZE: u64 = 64;

    fn write(&self, bytes: &mut Vec<u8>) {
        self.textures.write(bytes);
        self.layers.write(bytes);
        [self.columns, self.total_frames, self.flags, self.orientation].write(bytes);
        // The copied scene colour is bound on the view in wgpu.
        [self.blend, self.opacity_mode, 0, self.screen_params].write(bytes);
        [self.brightness, self.depth_fade, 0., 0.].write(bytes);
    }
}

/// Two contiguous instance records. Rows 0..6 are centre/roll, size/frame, colour,
/// tilt/thresholds/depth offset, UV layers one and two. Rows 6..12 are the third UV
/// layer, three layer colours, and the node's right and up directions. Segments and
/// lens flares reuse these rows with the meanings in FxQuad.wgsl.
#[derive(Clone, Copy, Debug)]
pub struct Billboard {
    pub rows: [Vector4; 12],
}

impl Billboard {
    pub const SIZE: u64 = 192;

    pub fn new(centre: Vector3, size: Vector2, color: Vector4) -> Self {
        let uv = Vector4::new(0., 0., 1., 1.);
        Self {
            rows: [
                Vector4::new(centre.x, centre.y, centre.z, 0.),
                Vector4::new(size.x, size.y, 0., 0.),
                color,
                Vector4::ZERO,
                uv,
                uv,
                uv,
                Vector4::ONE,
                Vector4::ONE,
                Vector4::ONE,
                Vector4::UNIT_X,
                Vector4::UNIT_Y,
            ],
        }
    }

    /// Pack the two UNORM thresholds without converting the resulting bits to a numeric value.
    pub fn set_thresholds(&mut self, alpha: f32, fade: f32) {
        let pack = |x: f32| (x.clamp(0., 1.) * 65535.).round_ties_even() as u32;
        self.rows[3].z = f32::from_bits(pack(alpha) | (pack(fade) << 16));
    }

    pub(super) fn write(&self, bytes: &mut Vec<u8>, material: u32) {
        let offset = bytes.len() + 28;
        self.rows.write(bytes);
        bytes[offset..offset + 4].copy_from_slice(&material.to_le_bytes());
    }
}

/// An instance of a mesh. The world matrix already includes its local transform.
#[derive(Clone, Copy, Debug)]
pub struct ModelParticle {
    pub world: Matrix4x4,
    pub color: Vector4,
    pub uv_offset: Vector2,
    pub frame: f32,
}

impl ModelParticle {
    pub const SIZE: u64 = 96;

    pub(super) fn write(&self, bytes: &mut Vec<u8>, material: u32) {
        self.world.write(bytes);
        self.color.write(bytes);
        [self.uv_offset.x, self.uv_offset.y, self.frame].write(bytes);
        material.write(bytes);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn indices_and_unorm_thresholds_keep_the_exact_integer_bits() {
        let mut b = Billboard::new(Vector3::ZERO, Vector2::ONE, Vector4::ONE);
        b.set_thresholds(0.5, 2.);
        let mut bytes = Vec::new();
        b.write(&mut bytes, 1);
        b.write(&mut bytes, u32::MAX);
        assert_eq!(bytes.len() as u64, 2 * Billboard::SIZE);
        assert_eq!(&bytes[28..32], &1u32.to_le_bytes());
        assert_eq!(&bytes[56..60], &0xffff_8000u32.to_le_bytes());
        assert_eq!(&bytes[220..224], &u32::MAX.to_le_bytes());
        let p = ModelParticle { world: Matrix4x4::IDENTITY, color: Vector4::ONE, uv_offset: Vector2::ZERO, frame: 4.5 };
        bytes.clear();
        p.write(&mut bytes, 2);
        assert_eq!(bytes.len() as u64, ModelParticle::SIZE);
        assert_eq!(&bytes[88..92], &4.5f32.to_le_bytes());
        assert_eq!(&bytes[92..96], &2u32.to_le_bytes());
        let material = Material { textures: [4, 5, 6], screen_params: 0x315, ..Material::default() }.to_bytes();
        assert_eq!(material.len() as u64, Material::SIZE);
        assert_eq!(&material[44..48], &0x315u32.to_le_bytes());
        assert_eq!(&material[48..52], &1f32.to_le_bytes());
    }
}
