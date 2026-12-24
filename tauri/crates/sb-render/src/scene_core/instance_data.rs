use sb_io::Matrix4x4;

/// One drawn instance, as shaders read it with `InstanceData.wgsl`
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InstanceData {
    pub world: Matrix4x4,
    /// Its place in the materials, with [`InstanceData::NO_SHADOW_MATERIAL`] or without
    pub material: u32,
    /// Its place in the bones, for a mesh that is animated
    pub first_bone: u32,
    /// How an animated mesh finds its bones: 1 for one that moves as a whole, or the highest bit. For others the lightmap
    /// with [`InstanceData::LIGHTMAP`], or 0.
    pub skin: u32,
    /// [`RenderableId::entity`](super::RenderableId::entity)
    pub entity: u32,
    /// Which of the view's lightings lights it. 0 is the view's own.
    pub lighting_set: u32,
    /// 1 - opacity
    pub fade: f32,
    /// Made with [`InstanceData::pack_tint`]
    pub tint: [u32; 2],
}

impl InstanceData {
    pub const SIZE: u64 = 96;

    /// In `material`: its shadows are left out
    pub const NO_SHADOW_MATERIAL: u32 = 0x8000_0000;
    /// In `skin`: the low bits are a lightmap
    pub const LIGHTMAP: u32 = 0x4000_0000;
    /// With [`InstanceData::LIGHTMAP`]: there should be one, but none was found. Only the views for debugging show it.
    pub const MISSING_LIGHTMAP: u32 = 0x3FFF_FFFF;
    /// The bits of `skin` that say what it holds
    pub const SKIN_KIND: u32 = 0xC000_0000;

    /// Fully opaque, without a tint, bones or a material of its own
    pub fn new(world: Matrix4x4) -> Self {
        Self { world, material: 0, first_bone: 0, skin: 0, entity: 0, lighting_set: 0, fade: 0.0, tint: [0; 2] }
    }

    pub fn to_bytes(&self) -> [u8; Self::SIZE as usize] {
        let mut bytes = [0; Self::SIZE as usize];
        let world = self.world.rows().into_iter().flat_map(|row| [row.x, row.y, row.z, row.w]).map(f32::to_bits);
        let numbers = [self.material, self.first_bone, self.skin, self.entity, self.lighting_set, self.fade.to_bits()];
        for (to, word) in bytes.as_chunks_mut().0.iter_mut().zip(world.chain(numbers).chain(self.tint)) {
            *to = word.to_le_bytes();
        }
        bytes
    }

    /// A colour that the albedo and its alpha are multiplied by, as four half floats
    pub fn pack_tint(tint: [f32; 4]) -> [u32; 2] {
        let [r, g, b, a] = tint.map(|value| u32::from(half(value)));
        match [r | g << 16, b | a << 16] {
            // This would mean no tint, so the lowest bit of the blue keeps it black
            [0, 0] => [0, 1],
            packed => packed,
        }
    }
}

/// The nearest 16-bit float, and of two that are as near the even one
fn half(value: f32) -> u16 {
    let bits = value.to_bits();
    let sign = (bits >> 16) as u16 & 0x8000;
    let (exponent, fraction) = ((bits >> 23 & 0xFF) as i32 - 112, bits & 0x7F_FFFF);
    if exponent == 0xFF - 112 && fraction != 0 {
        // NaN keeps the bits that fit
        return sign | 0x7E00 | (fraction >> 13) as u16;
    }
    // The result has 10 bits of the fraction. Below 2^-14 it has fewer, and no 1 in front of them
    let (bits, dropped) = match exponent {
        31.. => return sign | 0x7C00,
        1.. => ((exponent as u32) << 23 | fraction, 13),
        -10.. => (fraction | 1 << 23, 14 - exponent),
        _ => return sign,
    };
    let kept = bits >> dropped;
    let (rest, middle) = (bits & ((1 << dropped) - 1), 1 << (dropped - 1));
    let up = rest > middle || (rest == middle && kept & 1 == 1);
    // Rounding up from the largest fraction gives the next exponent, and at the end infinity, as it should
    sign | (kept + u32::from(up)) as u16
}
