//! The light probes of Dark Souls III and Bloodborne, which light a map as a volume does. C#: `LightProbeGridBank`.

use std::sync::Arc;

use sb_io::{Matrix4x4, Vector3, Vector4};
use sb_mapfiles::btpb::Group;
use sb_render::lighting::LightVolumeRecord;
use sb_render::textures::TextureData;

use super::volumes::world_bounds;

/// 1024 is 1
const SCALE: f32 = 1.0 / 1024.0;

/// Validate untrusted BTPB dimensions before allocating any of the four volumes.
/// Each texture dimension must also fit the renderer's volume format.
pub(crate) fn grid_cells(group: &Group) -> Option<usize> {
    const MAX_CELLS: usize = 16 * 1024 * 1024;
    let origin = group.unk28;
    let spacing = [group.unk1c, group.unk20, group.unk24];
    if group.probes.is_empty()
        || ![origin.x, origin.y, origin.z].into_iter().all(f32::is_finite)
        || !spacing.into_iter().all(|n| n.is_finite() && n > 0.0)
    {
        return None;
    }
    [group.unk10, group.unk14, group.unk18].into_iter().try_fold(1usize, |cells, n| {
        let n = usize::try_from(n).ok().filter(|n| (1..=65_536).contains(n))?;
        cells.checked_mul(n).filter(|cells| *cells <= MAX_CELLS)
    })
}

/// A grid of probes of a map
#[derive(Debug, Clone, PartialEq)]
pub struct ProbeGrid {
    pub world: Matrix4x4,
    pub(super) group: Arc<Group>,
    cells: usize,
}

impl ProbeGrid {
    /// `None` for a group that isn't a grid
    pub fn new(world: Matrix4x4, group: Arc<Group>) -> Option<Self> {
        Some(Self { cells: grid_cells(&group)?, world, group })
    }

    fn counts(&self) -> [u32; 3] {
        [self.group.unk10, self.group.unk14, self.group.unk18].map(i32::unsigned_abs)
    }

    fn spacing(&self) -> Vector3 {
        Vector3::new(self.group.unk1c, self.group.unk20, self.group.unk24)
    }

    fn smallest_spacing(&self) -> f32 {
        let Vector3 { x, y, z } = self.spacing();
        x.min(y).min(z)
    }

    /// As [`VolumeBox::order`](super::volumes::VolumeBox::order): coarse ones first
    pub fn order(&self) -> (i32, f32) {
        (0, self.smallest_spacing())
    }

    /// The light in the directions x, y and z, and that from everywhere with how much of the sun there is
    pub fn textures(&self) -> [TextureData; 4] {
        let [width, height, depth] = self.counts();
        let empty = vec![[0.0; 4]; self.cells];
        let mut parts = [empty.clone(), empty.clone(), empty.clone(), empty];
        for probe in &self.group.probes {
            // By where they are, whatever order they are in
            let cell = (probe.position - self.group.unk28) / self.spacing();
            let index = |at: f32, count: u32| {
                let at = at.round_ties_even();
                (at >= 0.0 && at < count as f32).then_some(at as usize)
            };
            let Some(((x, y), z)) = index(cell.x, width).zip(index(cell.y, height)).zip(index(cell.z, depth)) else {
                continue;
            };
            let at = (z * height as usize + y) * width as usize + x;
            let color =
                |band: usize| std::array::from_fn(|part| f32::from(probe.coefficients[band * 3 + part]) * SCALE);
            let [r, g, b]: [f32; 3] = color(0);
            parts[3][at] = [r, g, b, (f32::from(probe.light_mask) * SCALE).clamp(0.0, 1.0)];
            for (part, band) in [(1, 1), (2, 2), (0, 3)] {
                let [r, g, b]: [f32; 3] = color(band);
                parts[part][at] = [r, g, b, 0.0];
            }
        }
        parts.map(|colors| TextureData::volume([width, height, depth], &colors))
    }

    /// `number` is only to look at. `color` is the factor that the GPARAM has for the probes.
    pub fn record(&self, number: usize, textures: [u32; 4], color: Vector3) -> Option<LightVolumeRecord> {
        let [x, y, z] = self.counts().map(|count| count as f32);
        let (origin, spacing) = (self.group.unk28, self.spacing());
        // Half a cell around them
        let min = origin - spacing * 0.5;
        let max = origin + spacing * (Vector3::new(x, y, z) - Vector3::splat(0.5));
        let (center, half) = ((min + max) * 0.5, (max - min) * 0.5);
        let (bounds_min, bounds_max) = world_bounds(min, max, &self.world);
        let color = color.extend(1.0);
        Some(LightVolumeRecord {
            bounds_min,
            bounds_max,
            world_to_local: self.world.invert()?
                * Matrix4x4::from_translation(-center)
                * Matrix4x4::from_scale(Vector3::ONE / half.max(Vector3::splat(1e-3))),
            extents_fade: half.extend(1.0 / self.smallest_spacing().max(0.1)),
            voxel_counts_scale: Vector4::new(x, y, z, 1.0),
            bake0: textures,
            bake1: textures,
            // They have no average light, and the shaders look for the factor here
            sh_luminance0: color,
            sh_luminance1: color,
            info: Vector4::new(number as f32, 0.0, 0.0, 0.0),
            params: Vector4::new(1.0, 1.0, 0.0, 0.0),
            ..LightVolumeRecord::EMPTY
        })
    }
}
