use crate::util::assert_zeros;
use sb_io::{Color, Reader, Result, Vector3, Writer};
use serde::{Deserialize, Serialize};

/// "Dummy polygons" used for hit detection, particle effect locations, and much more.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Dummy {
    pub position: Vector3,
    pub forward: Vector3,
    pub upward: Vector3,
    /// The type of dummy point (hitbox, sfx, etc).
    pub reference_id: i16,
    /// Bone the point is initially transformed to before binding to the attach bone.
    pub parent_bone_index: i16,
    /// Bone the point follows physically.
    pub attach_bone_index: i16,
    pub color: Color,
    pub follow_attach_bone: bool,
    /// If false, the upward vector is not used.
    pub use_upward_vector: bool,
    /// Only used in Sekiro.
    pub unk30: i32,
    /// Only used in Sekiro.
    pub unk34: i32,
}

impl Default for Dummy {
    fn default() -> Self {
        Self {
            position: Vector3::default(),
            forward: Vector3::default(),
            upward: Vector3::default(),
            reference_id: 0,
            parent_bone_index: -1,
            attach_bone_index: -1,
            color: Color::default(),
            follow_attach_bone: false,
            use_upward_vector: false,
            unk30: 0,
            unk34: 0,
        }
    }
}

impl Dummy {
    pub(crate) fn read(br: &mut Reader, version: i32) -> Result<Self> {
        let position = br.read_vector3()?;
        // Not certain about the ordering of RGB here
        let color = if version == 0x20010 { br.read_bgra()? } else { br.read_argb()? };
        let forward = br.read_vector3()?;
        let reference_id = br.read_i16()?;
        let parent_bone_index = br.read_i16()?;
        let upward = br.read_vector3()?;
        let dummy = Self {
            position,
            forward,
            upward,
            reference_id,
            parent_bone_index,
            attach_bone_index: br.read_i16()?,
            color,
            follow_attach_bone: br.read_bool()?,
            use_upward_vector: br.read_bool()?,
            unk30: br.read_i32()?,
            unk34: br.read_i32()?,
        };
        assert_zeros(br, 2)?;
        Ok(dummy)
    }

    pub(crate) fn write(&self, bw: &mut Writer, version: i32) {
        bw.write_vector3(self.position);
        if version == 0x20010 {
            bw.write_bgra(self.color);
        } else {
            bw.write_argb(self.color);
        }
        bw.write_vector3(self.forward);
        bw.write_i16(self.reference_id);
        bw.write_i16(self.parent_bone_index);
        bw.write_vector3(self.upward);
        bw.write_i16(self.attach_bone_index);
        bw.write_bool(self.follow_attach_bone);
        bw.write_bool(self.use_upward_vector);
        bw.write_i32s(&[self.unk30, self.unk34, 0, 0]);
    }
}
