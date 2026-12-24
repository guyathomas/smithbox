use wgpu::IndexFormat;

use super::InstancePool;

/// The place of a draw in its list. Low ones are drawn first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct RenderKey(pub u64);

const GRASS: u64 = 1 << 63;
const AFTER_PREPASS: u64 = 1 << 62;
const PIPELINE: u32 = 34;
const MAX_PIPELINE: u32 = (1 << (62 - PIPELINE)) - 1;
const INDICES_32: u64 = 1 << 33;

impl RenderKey {
    /// Everything opaque has a lower key. C#: `BackToFrontStart`.
    pub const TRANSPARENT: Self = Self((u32::MAX as u64) << 32);
    pub const SCREEN_EFFECT: Self = Self(u64::MAX - 1);
    pub const ON_TOP: Self = Self(u64::MAX);

    /// For opaque draws, whose order only matters for speed: those that can be drawn together get the same key. What costs
    /// most to change is in the highest bits, and a depth prepass comes before the meshes it is for.
    ///
    /// Bit 32 is always 0, so that no such key reaches [`RenderKey::TRANSPARENT`].
    pub fn grouped(is_prepass: bool, pool: InstancePool, pipeline: u32, format: IndexFormat, geometry: u32) -> Self {
        let grass = if pool == InstancePool::Grass { GRASS } else { 0 };
        let after_prepass = if is_prepass { 0 } else { AFTER_PREPASS };
        let pipeline = u64::from(pipeline.min(MAX_PIPELINE)) << PIPELINE;
        let indices = if format == IndexFormat::Uint32 { INDICES_32 } else { 0 };
        Self(grass | after_prepass | pipeline | indices | u64::from(geometry))
    }

    /// For transparent draws, the farthest first, in steps of a thousandth
    pub fn back_to_front(distance: f32) -> Self {
        // At least 2, so that the two highest keys stay free. As in the C#, NaN is 0
        let steps = (distance * 1000.0).clamp(2.0, 4.0e9) as u32;
        Self(Self::TRANSPARENT.0 | u64::from(u32::MAX - steps))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opaque_keys_group_what_is_drawn_together_and_stay_below_the_rest() {
        use IndexFormat::{Uint16, Uint32};
        use InstancePool::{Grass, Meshes};
        let in_order = [
            RenderKey::grouped(true, Meshes, 7, Uint32, 3),
            RenderKey::grouped(false, Meshes, 0, Uint16, 0),
            RenderKey::grouped(false, Meshes, 0, Uint16, u32::MAX),
            RenderKey::grouped(false, Meshes, 0, Uint32, 0),
            RenderKey::grouped(false, Meshes, 1, Uint16, 0),
            RenderKey::grouped(false, Meshes, u32::MAX, Uint32, u32::MAX),
            RenderKey::grouped(true, Grass, 0, Uint16, 0),
            RenderKey::grouped(false, Grass, u32::MAX, Uint32, u32::MAX),
            RenderKey::TRANSPARENT,
            RenderKey::back_to_front(f32::INFINITY),
            RenderKey::back_to_front(10.0),
            RenderKey::back_to_front(9.999),
            RenderKey::back_to_front(0.0),
            RenderKey::SCREEN_EFFECT,
            RenderKey::ON_TOP,
        ];
        assert!(in_order.is_sorted_by(|a, b| a < b), "{in_order:x?}");
    }
}
