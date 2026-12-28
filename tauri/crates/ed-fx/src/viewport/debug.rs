//! FX viewport overlays. Each layer is one draw, independent of the number
//! of emitters or particles, and is excluded from clean captures.
use std::collections::{BTreeMap, HashSet};

use sb_contract::{AppError, Result};
use sb_fxmodel::fx_model::ItemId;
use sb_fxmodel::fx_runtime::{FxEffectDef, FxEffectInstance};
use sb_io::{Matrix4x4, Vector3};
use sb_render::debug_primitives::{Primitive, PrimitiveLook, PrimitiveProxy, Shape};
use sb_render::scene_pipeline::{LightKind, SceneLight};
use sb_render::viewport_host::Stage;
use sb_settings::RenderFilter;
use sb_viewport::BoundingBox;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Layer {
    Shapes,
    Selected,
    AxisX,
    AxisY,
    AxisZ,
    Directions,
    Proxies,
    Particles,
    Lights,
}

impl Layer {
    fn color(self) -> [u8; 4] {
        match self {
            Self::Shapes => [76, 204, 255, 255],
            Self::Selected => [255, 229, 51, 255],
            Self::AxisX => [242, 63, 63, 255],
            Self::AxisY => [76, 229, 76, 255],
            Self::AxisZ => [76, 114, 255, 255],
            Self::Directions => [255, 140, 38, 255],
            Self::Proxies => [255, 89, 255, 255],
            Self::Particles => [255; 4],
            Self::Lights => [255, 204, 89, 255],
        }
    }
}

#[derive(Default)]
pub(super) struct Lines {
    pub layers: BTreeMap<Layer, Vec<[Vector3; 2]>>,
}

const X: Vector3 = Vector3::UNIT_X;
const Y: Vector3 = Vector3::UNIT_Y;
const Z: Vector3 = Vector3::UNIT_Z;

impl Lines {
    pub fn add(&mut self, layer: Layer, a: Vector3, b: Vector3) {
        if a.length_squared().is_finite() && b.length_squared().is_finite() {
            self.layers.entry(layer).or_default().push([a, b]);
        }
    }
    pub fn cross(&mut self, layer: Layer, world: &Matrix4x4, size: f32) {
        for axis in [X, Y, Z] {
            self.add(layer, (-axis * size).transform(world), (axis * size).transform(world));
        }
    }
    pub fn cube(&mut self, layer: Layer, world: &Matrix4x4, bounds: BoundingBox) {
        let [a, b] = [bounds.min, bounds.max];
        let c = |i: i32| {
            Vector3::new(
                if i & 1 != 0 { b.x } else { a.x },
                if i & 2 != 0 { b.y } else { a.y },
                if i & 4 != 0 { b.z } else { a.z },
            )
            .transform(world)
        };
        for i in 0..8 {
            for bit in [1, 2, 4] {
                if i & bit == 0 {
                    self.add(layer, c(i), c(i | bit));
                }
            }
        }
    }

    pub fn circle(&mut self, layer: Layer, world: &Matrix4x4, center: Vector3, u: Vector3, v: Vector3, radius: f32) {
        if radius <= 0. && layer != Layer::Lights {
            self.cross(layer, &(Matrix4x4::from_translation(center) * *world), 0.05);
            return;
        }
        let mut prev = (center + u * radius).transform(world);
        for i in 1..=32 {
            let theta = std::f32::consts::TAU * i as f32 / 32.;
            let next = (center + (u * theta.cos() + v * theta.sin()) * radius).transform(world);
            self.add(layer, prev, next);
            prev = next;
        }
    }

    pub fn bounds(&self) -> BoundingBox {
        BoundingBox::from_points(self.layers.values().flatten().flatten().copied()).unwrap_or_default()
    }
    pub fn draw(self, stage: &Stage) -> Result<Vec<PrimitiveProxy>> {
        self.layers
            .into_iter()
            .map(|(layer, lines)| {
                let primitive = Primitive::new(&stage.card.resources, &Shape::lines(lines))
                    .map_err(|e| AppError::refused(e.to_string()))?;
                let look = PrimitiveLook {
                    can_be_clicked: false,
                    filter: RenderFilter::Debug,
                    ..PrimitiveLook::new(layer.color())
                };
                Ok(PrimitiveProxy::new(
                    if layer == Layer::Selected { &stage.overlay } else { &stage.scene },
                    &primitive,
                    look,
                ))
            })
            .collect()
    }
}

#[derive(Default)]
pub(super) struct Markers {
    pub lines: Lines,
    pub selected: Option<BoundingBox>,
    pub drawn: usize,
}

impl Markers {
    pub fn build(
        instance: &FxEffectInstance,
        hidden: &dyn Fn(&FxEffectDef, ItemId) -> bool,
        selected: Option<ItemId>,
        particles: bool,
        lights: &[SceneLight],
    ) -> Self {
        let mut shown = Self::default();
        // A proxy can point back to the same effect. Use the live node world
        // address as identity only for the duration of this read-only visit.
        let mut branch = HashSet::new();
        if let Some(selected) = selected {
            for node in instance.visible_nodes(hidden) {
                if std::ptr::eq(node.effect().def().as_ref(), instance.def().as_ref())
                    && node.def().source == Some(selected)
                {
                    branch.extend(node.descendants().map(|n| std::ptr::from_ref(n.world())));
                }
            }
        }
        let mut marked = 0;
        if particles || !branch.is_empty() {
            for p in instance.visible_particles(hidden) {
                let at = Matrix4x4::from_translation(p.position);
                if particles && shown.drawn < 20_000 {
                    shown.lines.cross(Layer::Particles, &at, 0.04);
                    shown.drawn += 1;
                }
                if branch.contains(&std::ptr::from_ref(p.node.world())) {
                    let point = BoundingBox::new(p.position, p.position);
                    shown.selected = Some(shown.selected.map_or(point, |b| b.combine(point)));
                    if marked < 5000 {
                        shown.lines.cross(Layer::Selected, &at, 0.06);
                    }
                    marked += 1;
                }
            }
        }
        if let Some(b) = shown.selected {
            let m = Vector3::splat(0.05);
            shown.lines.cube(Layer::Selected, &Matrix4x4::IDENTITY, BoundingBox::new(b.min - m, b.max + m));
        }
        for light in lights {
            let at = Matrix4x4::from_translation(light.position);
            shown.lines.cross(Layer::Lights, &at, 0.08);
            shown.lines.circle(Layer::Lights, &at, Vector3::ZERO, X, Z, light.range.min(50.));
            if light.kind == LightKind::Spot {
                shown.lines.add(Layer::Lights, light.position, light.position + light.direction * light.range.min(2.));
            }
        }
        shown
    }
}

pub(super) fn frame(bounds: BoundingBox, selected: bool) -> BoundingBox {
    let bounds = if selected { bounds } else { bounds.combine(BoundingBox::default()) };
    bounds.combine(BoundingBox::around(bounds.center(), Vector3::splat(if selected { 0.5 } else { 1. })))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn zero_radius_and_rotated_boxes_stay_frameable() {
        let mut lines = Lines::default();
        let world = Matrix4x4::from_rotation_z(std::f32::consts::FRAC_PI_2) * Matrix4x4::from_translation(X * 10.);
        lines.circle(Layer::Shapes, &world, Vector3::ZERO, X, Y, 0.);
        assert_eq!(lines.layers[&Layer::Shapes].len(), 3);
        lines.cube(Layer::Shapes, &world, BoundingBox::around(Vector3::ZERO, Vector3::new(2., 1., 0.25)));
        assert_eq!(lines.layers[&Layer::Shapes].len(), 15);
        let b = frame(lines.bounds(), false);
        assert_eq!(b.min, Vector3::new(0., -2., -1.));
        assert_eq!(b.max, Vector3::new(11., 2., 1.));
        assert_eq!(frame(BoundingBox::new(X, X), true), BoundingBox::around(X, Vector3::splat(0.5)));
    }
}
