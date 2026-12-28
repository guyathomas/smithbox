//! The domes and tubes share four pieces of immutable geometry across
//! every event. A sphere uses the same two domes with a hidden tube.
use super::anchors::Posed;
use super::resolve::{Kind, Throw, Visual};
use super::{Clock, Take};
use sb_contract::{AppError, Result};
use sb_io::{Matrix4x4 as M, Vector3 as V};
use sb_render::debug_primitives::{CapsulePart, Primitive, PrimitiveLook, PrimitiveProxy, Shape};
use sb_render::scene_core::DrawOrder;
use sb_render::viewport_host::Stage;
use sb_settings::settings::TimeActEditorSettings as Options;
use std::{
    collections::{HashMap, HashSet},
    f32::consts::PI,
    sync::Arc,
};

const MAX_SHAPES: usize = 64;
const SEGMENTS: usize = 16;

fn color(kind: Kind, alpha: u8) -> [u8; 4] {
    match kind {
        Kind::Attack => [255, 0, 0, alpha],
        Kind::Bullet => [255, 255, 0, alpha],
        Kind::Effect => [255, 165, 0, alpha],
        Kind::Magic => [186, 85, 211, alpha],
        Kind::Sound => [0, 191, 255, alpha],
        Kind::Throw => [255, 0, 255, alpha],
    }
}

fn towards(direction: V) -> M {
    let dot = V::UNIT_Y.dot(direction);
    if dot < -0.9999 {
        return M::from_rotation_x(PI);
    }
    let axis = V::UNIT_Y.cross(direction);
    if axis.length_squared() < 1e-8 {
        M::IDENTITY
    } else {
        M::from_axis_angle(axis.normalize(), dot.clamp(-1., 1.).acos())
    }
}

fn transforms(start: V, end: V, radius: f32) -> [Option<M>; 3] {
    let length = start.distance(end);
    let direction = if length > 0. { (end - start) / length } else { V::UNIT_Y };
    let scale = M::from_scale(V::splat(radius));
    let to = towards(direction);
    [
        Some(scale * towards(-direction) * M::from_translation(start)),
        Some(scale * to * M::from_translation(end)),
        (length > 0.).then(|| M::from_scale(V::new(radius, length, radius)) * to * M::from_translation(start)),
    ]
}

struct Geometry {
    shapes: [Arc<Primitive>; 4],
}

impl Geometry {
    fn new(stage: &Stage) -> Result<Self> {
        let build = |shape| Primitive::new(&stage.card.resources, &shape).map_err(|e| AppError::refused(e.to_string()));
        Ok(Self {
            shapes: [
                build(Shape::solid_capsule(CapsulePart::Dome))?,
                build(Shape::solid_capsule(CapsulePart::Tube))?,
                build(Shape::wire_capsule(CapsulePart::Dome))?,
                build(Shape::wire_capsule(CapsulePart::Tube))?,
            ],
        })
    }
    fn create(&self, stage: &Stage) -> Capsule {
        Capsule([0, 0, 1, 2, 2, 3].map(|i| {
            let look = PrimitiveLook {
                visible: false,
                can_be_clicked: false,
                order: DrawOrder::Transparent,
                ..PrimitiveLook::default()
            };
            PrimitiveProxy::new(&stage.overlay, &self.shapes[i], look)
        }))
    }
}

fn update(proxy: &PrimitiveProxy, world: Option<M>, color: [u8; 4]) {
    let previous = proxy.look();
    let Some(world) = world else {
        if previous.visible {
            proxy.change(|l| l.visible = false)
        }
        return;
    };
    if !previous.visible || previous.world != world || previous.material.color != color {
        proxy.change(|l| {
            l.visible = true;
            l.world = world;
            l.material.color = color
        })
    }
}

struct Capsule([PrimitiveProxy; 6]);

impl Capsule {
    fn draw(&self, start: V, end: V, radius: f32, kind: Kind) {
        let worlds = transforms(start, end, radius);
        for (index, piece) in self.0.iter().enumerate() {
            update(piece, worlds[index % 3], color(kind, if index < 3 { 70 } else { 220 }));
        }
    }
    fn hide(&self) {
        for piece in &self.0 {
            update(piece, None, [0; 4])
        }
    }
}

fn wedge(radius: f32, angle: f32, upper: f32, lower: f32) -> Vec<[V; 2]> {
    let half = angle.clamp(0., 180.) * PI / 180.;
    let at = |a: f32, y: f32| V::new(a.sin() * radius, y, a.cos() * radius);
    let mut lines = vec![];
    for height in [-lower, upper] {
        let point = |i| at(-half + 2. * half * i as f32 / SEGMENTS as f32, height);
        for i in 0..SEGMENTS {
            lines.push([point(i), point(i + 1)])
        }
        if angle < 180. {
            for a in [-half, half] {
                lines.push([V::UNIT_Y * height, at(a, height)])
            }
        }
    }
    for a in [-half, half, 0.] {
        lines.push([at(a, -lower), at(a, upper)])
    }
    lines.push([-V::UNIT_Y * lower, V::UNIT_Y * upper]);
    lines.push([V::ZERO, at(0., 0.)]);
    lines
}

/// ThrowParam can contain several arcs with one ID. The facing text
/// belongs to the event readout and does not affect this geometry.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Reach {
    row: i32,
    base: i32,
    dimensions: [u32; 4],
}
impl From<&Throw> for Reach {
    fn from(t: &Throw) -> Self {
        let dimensions = [t.distance, t.half_angle, t.upper, t.lower].map(|n| if n == 0. { 0 } else { n.to_bits() });
        Self { row: t.row, base: t.base_dummy, dimensions }
    }
}
/// One display per set of resolved events. A parameter change replaces it
/// so a cached throw volume can never outlive its row's dimensions.
#[derive(Default)]
pub struct Display {
    geometry: Option<Geometry>,
    shapes: Vec<Capsule>,
    throws: HashMap<Reach, PrimitiveProxy>,
}

impl Display {
    fn throw(&mut self, stage: &Stage, posed: &Posed, r: &Throw) -> Result<()> {
        let proxy = match self.throws.entry(r.into()) {
            std::collections::hash_map::Entry::Occupied(entry) => entry.into_mut(),
            std::collections::hash_map::Entry::Vacant(entry) => {
                let shape = Shape::lines(wedge(r.distance, r.half_angle, r.upper, r.lower));
                let primitive =
                    Primitive::new(&stage.card.resources, &shape).map_err(|e| AppError::refused(e.to_string()))?;
                let look = PrimitiveLook { visible: false, can_be_clicked: false, ..PrimitiveLook::default() };
                entry.insert(PrimitiveProxy::new(&stage.overlay, &primitive, look))
            }
        };
        let mut world = posed.root();
        if r.base_dummy >= 0 {
            if let Some(at) = posed.at(r.base_dummy, None).first() {
                world.set_translation(at.translation())
            }
        }
        update(proxy, Some(world), color(Kind::Throw, 255));
        Ok(())
    }

    pub fn show(
        &mut self,
        stage: &Stage,
        posed: &Posed,
        visuals: &HashMap<u32, Visual>,
        take: &Take,
        clock: &Clock,
        options: &Options,
    ) -> Result<usize> {
        let mut used = 0;
        let mut throws = HashSet::new();
        for event in &take.events.0 {
            if !event.active(clock.time) || (options.TimeActEditor_Sim_State_Info && !event.enabled(&clock.disabled)) {
                continue;
            }
            let Some(visual) = visuals.get(&event.uid) else { continue };
            let scale = if matches!(visual.kind, Kind::Sound | Kind::Effect | Kind::Magic) {
                if !options.TimeActEditor_Display_Event_Markers {
                    continue;
                }
                let progress = event.progress(clock.time, take.duration()).unwrap_or(0.);
                options.TimeActEditor_Event_Marker_Size * (1. + progress * 0.5)
            } else {
                if !options.TimeActEditor_Display_Attack_Capsules {
                    continue;
                }
                1.
            };
            for shape in &visual.shapes {
                if used >= MAX_SHAPES {
                    break;
                }
                let starts = posed.at(shape.dummy, shape.weapon);
                let ends = if shape.end >= 0 { posed.at(shape.end, shape.weapon) } else { vec![] };
                for (index, start) in starts.iter().enumerate().take(MAX_SHAPES - used) {
                    let end = ends.get(index).or_else(|| ends.last()).unwrap_or(start);
                    if used == self.shapes.len() {
                        if self.geometry.is_none() {
                            self.geometry = Some(Geometry::new(stage)?)
                        }
                        if let Some(geometry) = &self.geometry {
                            self.shapes.push(geometry.create(stage))
                        }
                    }
                    self.shapes[used].draw(start.translation(), end.translation(), shape.radius * scale, visual.kind);
                    used += 1;
                }
            }
            for range in &visual.ranges {
                if throws.insert(Reach::from(range)) {
                    self.throw(stage, posed, range)?
                }
            }
        }
        for shape in &self.shapes[used..] {
            shape.hide()
        }
        for (row, proxy) in &self.throws {
            if !throws.contains(row) {
                update(proxy, None, [0; 4])
            }
        }
        Ok(used)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn both_caps_meet_the_tube_even_when_straight_down() {
        let start = V::new(1., 2., -0.5);
        for end in [V::UNIT_X, start - V::UNIT_Y, start] {
            let [a, b, c] = transforms(start, end, 0.15);
            assert_eq!(a.unwrap().translation(), start);
            assert_eq!(b.unwrap().translation(), end);
            if end == start {
                assert!(c.is_none());
                continue;
            }
            let tube = c.unwrap();
            assert!(V::UNIT_Y.transform(&tube).distance(end) < 0.00001);
            assert!((V::UNIT_X.transform_normal(&tube).length() - 0.15).abs() < 0.00001);
        }
    }
    #[test]
    fn a_full_throw_circle_omits_the_sector_edges() {
        let full = wedge(3., 180., 1., 0.5);
        let partial = wedge(3., 60., 1., 0.5);
        assert_eq!((full.len(), partial.len()), (37, 41));
        assert_eq!(full.last(), Some(&[V::ZERO, V::UNIT_Z * 3.]));
    }
}
