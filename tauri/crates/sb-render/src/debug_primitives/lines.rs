//! Dynamic wire overlays used by the projectile and cutscene viewports.
//! Replacement batches are uploaded hidden. The preceding frame stays
//! visible until the replacement has been in the scene for two frames.
use std::collections::BTreeMap;
use std::f32::consts::TAU;

use sb_contract::{AppError, Result};
use sb_io::{Matrix4x4, Vector3, Vector4};

use super::{Primitive, PrimitiveLook, PrimitiveProxy, Shape};
use crate::viewport_host::Stage;

const MAX_LINES: usize = 16_000;

#[derive(Default)]
pub struct Lines(BTreeMap<[u8; 4], Vec<[Vector3; 2]>>);

impl Lines {
    /// Append one local overlay to a world-space batch, keeping the colors
    /// and earlier instances. Projectile tracks are local to their emitter.
    pub fn extend_transformed(&mut self, source: Lines, world: &Matrix4x4) {
        for (color, segments) in source.0 {
            self.batch(color).extend(segments.into_iter().map(|pair| pair.map(|point| point.transform(world))));
        }
    }

    pub fn batch(&mut self, color: [u8; 4]) -> &mut Vec<[Vector3; 2]> {
        self.0.entry(color).or_default()
    }

    pub fn color(v: Vector4, intensity: f32) -> [u8; 4] {
        [v.x * intensity, v.y * intensity, v.z * intensity, v.w].map(|n| (n.clamp(0., 1.) * 255.) as u8)
    }

    pub fn circle(
        lines: &mut Vec<[Vector3; 2]>,
        center: Vector3,
        a: Vector3,
        b: Vector3,
        radius: f32,
        segments: usize,
    ) {
        let mut prior = center + a * radius;
        for i in 1..=segments {
            let angle = TAU * i as f32 / segments as f32;
            let next = center + (a * angle.cos() + b * angle.sin()) * radius;
            lines.push([prior, next]);
            prior = next;
        }
    }

    pub fn sphere(lines: &mut Vec<[Vector3; 2]>, center: Vector3, radius: f32, segments: usize) {
        let (x, y, z) = (Vector3::UNIT_X, Vector3::UNIT_Y, Vector3::UNIT_Z);
        for (a, b) in [(x, y), (y, z), (z, x)] {
            Self::circle(lines, center, a, b, radius, segments);
        }
    }

    pub fn box_edges(lines: &mut Vec<[Vector3; 2]>, min: Vector3, max: Vector3) {
        for (i, x) in [min.x, max.x].into_iter().enumerate() {
            let y = [min.y, max.y][i];
            for (j, z) in [min.z, max.z].into_iter().enumerate() {
                let y2 = [min.y, max.y][j];
                lines.push([Vector3::new(min.x, y, z), Vector3::new(max.x, y, z)]);
                lines.push([Vector3::new(x, min.y, z), Vector3::new(x, max.y, z)]);
                lines.push([Vector3::new(x, y2, min.z), Vector3::new(x, y2, max.z)]);
            }
        }
    }
}

#[derive(Default)]
pub struct BufferedLines {
    shown: Vec<PrimitiveProxy>,
    pending: Option<Vec<PrimitiveProxy>>,
    overlap: u8,
}

impl BufferedLines {
    pub fn is_updating(&self) -> bool {
        self.pending.is_some()
    }

    pub fn show(&mut self, stage: &Stage, lines: Lines, on_top: bool) -> Result<()> {
        let scene = if on_top { &stage.overlay } else { &stage.scene };
        let mut prepared = Vec::new();
        for (color, parts) in lines.0 {
            for chunk in parts.chunks(MAX_LINES) {
                let primitive = Primitive::new(&stage.card.resources, &Shape::lines(chunk.iter().copied()))
                    .map_err(|error| AppError::refused(error.to_string()))?;
                let look = PrimitiveLook { can_be_clicked: false, visible: false, ..PrimitiveLook::new(color) };
                prepared.push(PrimitiveProxy::new(scene, &primitive, look));
            }
        }
        self.pending = Some(prepared);
        self.overlap = 0;
        Ok(())
    }

    /// Call once per frame. True means the owner should request another.
    pub fn update(&mut self) -> bool {
        let Some(next) = &self.pending else { return false };
        if self.overlap >= 2 || next.is_empty() {
            self.shown = self.pending.take().unwrap();
            self.overlap = 0;
            return false;
        }
        if self.overlap != 0 || next.iter().all(PrimitiveProxy::is_there) {
            if self.overlap == 0 {
                for proxy in next {
                    proxy.change(|look| look.visible = true);
                }
            }
            self.overlap += 1;
        }
        true
    }

    pub fn clear(&mut self) {
        *self = Self::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_paths_append_in_world_space_by_color() {
        let red = [255, 0, 0, 255];
        let blue = [0, 0, 255, 255];
        let mut scene = Lines::default();
        scene.batch(red).push([Vector3::ZERO, Vector3::UNIT_Z]);
        let mut shot = Lines::default();
        shot.batch(red).push([Vector3::UNIT_Y, Vector3::UNIT_X]);
        shot.batch(blue).push([Vector3::ZERO, Vector3::ONE]);
        let offset = Vector3::new(5., 2., -3.);
        scene.extend_transformed(shot, &Matrix4x4::from_translation(offset));
        assert_eq!(scene.batch(red)[0], [Vector3::ZERO, Vector3::UNIT_Z]);
        assert_eq!(scene.batch(red)[1], [Vector3::UNIT_Y + offset, Vector3::UNIT_X + offset]);
        assert_eq!(scene.batch(blue)[0], [offset, Vector3::ONE + offset]);
    }

    #[test]
    fn wireframes_close_and_dim_without_changing_alpha() {
        let mut lines = Vec::new();
        Lines::box_edges(&mut lines, Vector3::ZERO, Vector3::ONE);
        assert_eq!(lines.len(), 12);
        assert!(lines.iter().all(|[a, b]| (*b - *a).length() == 1.));
        lines.clear();
        Lines::sphere(&mut lines, Vector3::ZERO, 2., 16);
        assert_eq!(lines.len(), 48);
        for circle in lines.chunks(16) {
            assert!((circle[0][0] - circle[15][1]).length() < 1e-5);
            assert!(circle.iter().flatten().all(|p| (p.length() - 2.).abs() < 1e-5));
        }
        assert_eq!(Lines::color(Vector4::new(1., 0.5, 0., 1.), 0.5), [127, 63, 0, 255]);
    }
}
