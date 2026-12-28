//! Sparse BTPB probes become four filterable first-order spherical harmonic volumes.
use std::sync::Arc;

use sb_io::{Matrix4x4, Vector3, Vector4};
use sb_mapfiles::btpb::Group;
use sb_render::lighting::LightVolumeRecord;
use sb_render::textures::{TextureSlot, TextureTables};
use sb_viewport::BoundingBox;

use super::Ranked;

const COEFFICIENT_SCALE: f32 = 1.0 / 1024.0;

struct Dimensions {
    size: [i32; 3],
    cells: usize,
    origin: Vector3,
    spacing: Vector3,
}

fn finite(v: Vector3) -> bool {
    v.x.is_finite() && v.y.is_finite() && v.z.is_finite()
}

impl Dimensions {
    fn read(g: &Group) -> Option<Self> {
        let size = [g.unk10, g.unk14, g.unk18];
        let spacing = Vector3::new(g.unk1c, g.unk20, g.unk24);
        let cells = crate::lighting::probes::grid_cells(g)?;
        Some(Self { size, cells, origin: g.unk28, spacing })
    }

    fn index(&self, p: Vector3) -> Option<usize> {
        let cell = (p - self.origin) / self.spacing;
        if !finite(cell) {
            return None;
        }
        let [x, y, z] = [cell.x, cell.y, cell.z].map(|n| n.round_ties_even() as i32);
        let [nx, ny, nz] = self.size;
        ((0..nx).contains(&x) && (0..ny).contains(&y) && (0..nz).contains(&z)).then(|| ((z * ny + y) * nx + x) as usize)
    }

    fn samples(&self, group: &Group, axis: usize) -> Option<Vec<[f32; 4]>> {
        let mut pixels = Vec::new();
        pixels.try_reserve_exact(self.cells).ok()?;
        pixels.resize(self.cells, [0.0; 4]);
        let start = [9, 3, 6, 0][axis];
        for p in &group.probes {
            if let Some(index) = self.index(p.position) {
                let pixel = &mut pixels[index];
                for (dst, &c) in pixel[..3].iter_mut().zip(&p.coefficients[start..]) {
                    *dst = f32::from(c) * COEFFICIENT_SCALE;
                }
                if axis == 3 {
                    pixel[3] = (f32::from(p.light_mask) * COEFFICIENT_SCALE).clamp(0., 1.);
                }
            }
        }
        Some(pixels)
    }

    fn entry(&self, world: &Matrix4x4, index: usize, sh: Vector3, slots: [u32; 4]) -> Option<Ranked> {
        let [x, y, z] = self.size.map(|v| v as f32);
        let counts = Vector3::new(x, y, z);
        let spacing = self.spacing;
        let min = self.origin - spacing * 0.5;
        let max = self.origin + spacing * (counts - Vector3::splat(0.5));
        let bounds = BoundingBox::new(min, max).transform(world);
        let half = (max - min) * 0.5;
        let center = (max + min) * 0.5;
        let size = spacing.x.min(spacing.y).min(spacing.z);
        let mut record = LightVolumeRecord::EMPTY;
        record.world_to_local = world.invert()?
            * Matrix4x4::from_translation(-center)
            * Matrix4x4::from_scale(Vector3::ONE / half.max(Vector3::splat(0.001)));
        record.extents_fade = half.extend(size.max(0.1).recip());
        record.voxel_counts_scale = counts.extend(1.);
        record.bake0 = slots;
        record.bake1 = slots;
        record.sh_luminance0 = sh.extend(1.);
        record.sh_luminance1 = record.sh_luminance0;
        record.info = Vector4::new(index as f32, 0., 0., 0.);
        record.params = Vector4::new(1., 1., 0., 0.);
        record.bounds_min = bounds.min.extend(0.);
        record.bounds_max = bounds.max.extend(0.);
        Some(Ranked { record, priority: 0, size })
    }
}

pub(super) struct Grid {
    dimensions: Dimensions,
    slots: [TextureSlot; 4],
    _group: Arc<Group>,
}

impl Grid {
    pub fn load(tables: &Arc<TextureTables>, group: Arc<Group>) -> Option<Self> {
        let dimensions = Dimensions::read(&group)?;
        let mut slots = Vec::with_capacity(4);
        for axis in 0..4 {
            let pixels = dimensions.samples(&group, axis)?;
            let slot = tables
                .upload_grid("BTPB probes", dimensions.size, &pixels)
                .map_err(|error| tracing::warn!("Couldn't upload light probe texture: {error}"))
                .ok()?;
            slots.push(slot);
        }
        Some(Self { dimensions, slots: slots.try_into().ok()?, _group: group })
    }

    pub fn entry(&self, world: &Matrix4x4, index: usize, sh: Vector3) -> Option<Ranked> {
        self.dimensions.entry(world, index, sh, self.slots.each_ref().map(|s| u32::from(s.index())))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sb_mapfiles::btpb::Probe;

    #[test]
    fn probes_pack_coefficients_in_xyzw_order_and_place_origins_at_voxel_centers() {
        let probe = Probe {
            coefficients: std::array::from_fn(|i| (i as i16 - 4) * 1024),
            light_mask: 2048,
            position: Vector3::new(4., 4., 6.),
            ..Default::default()
        };
        let mut group = Group {
            unk10: 3,
            unk14: 2,
            unk18: 2,
            unk1c: 2.,
            unk20: 4.,
            unk24: 6.,
            probes: vec![probe],
            ..Default::default()
        };
        let d = Dimensions::read(&group).unwrap();
        assert_eq!(d.samples(&group, 0).unwrap()[11], [5., 6., 7., 0.]);
        assert_eq!(d.samples(&group, 3).unwrap()[11], [-4., -3., -2., 1.]);
        let entry =
            d.entry(&Matrix4x4::from_translation(Vector3::UNIT_X), 5, Vector3::ONE, [0, 1, 2, 3]).unwrap().record;
        assert_eq!(entry.bounds_min, Vector4::new(0., -2., -3., 0.));
        assert_eq!(entry.bounds_max, Vector4::new(6., 6., 9., 0.));
        assert_eq!(Vector3::new(3., 2., 3.).transform(&entry.world_to_local), Vector3::ZERO);
        group.unk18 = i32::MAX;
        assert!(Dimensions::read(&group).is_none());
    }
}
