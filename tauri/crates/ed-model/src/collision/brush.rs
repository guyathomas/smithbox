//! A stroke is private until mouse-up. Picking, dragging, falloff, and the
//! smooth plane use the visible world-space model, including its turntable.
use super::{
    files::stale,
    work::{LayerData, Pick},
};
use sb_collision::brush::{fit, Hit, Moves, Paint, Placement};
use sb_contract::{AppError, Result};
use sb_io::{Matrix4x4, Vector3};
use sb_settings::{settings::CollisionBrushMode, Settings};
use sb_viewport::Ray;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use ts_rs::TS;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum Mode {
    Off,
    Edit,
    Select,
    Pick,
    Paint,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Brush {
    Raise,
    Lower,
    Drag,
    Smooth,
    Paint,
}

#[derive(Clone, Copy, Debug)]
pub struct Options {
    pub brush: Brush,
    pub radius: f32,
    pub step: f32,
    pub strength: f32,
    pub material: u32,
    pub limit: f32,
}
impl Options {
    pub fn of(settings: &Settings, mode: Mode) -> Self {
        let cfg = &settings.map_editor;
        let brush = if mode == Mode::Paint {
            Brush::Paint
        } else {
            match cfg.MapEditor_CollisionEditor_Brush_Mode {
                CollisionBrushMode::Lower => Brush::Lower,
                CollisionBrushMode::Drag => Brush::Drag,
                CollisionBrushMode::Smooth => Brush::Smooth,
                _ => Brush::Raise,
            }
        };
        Self {
            brush,
            radius: if mode == Mode::Paint {
                cfg.MapEditor_CollisionEditor_Paint_Radius.max(0.)
            } else {
                cfg.MapEditor_CollisionEditor_Brush_Radius.max(0.01)
            },
            step: cfg.MapEditor_CollisionEditor_Step.max(0.001),
            strength: cfg.MapEditor_CollisionEditor_Smooth_Strength.clamp(0., 1.),
            material: cfg.MapEditor_CollisionEditor_Paint_Material.max(0) as u32,
            limit: cfg.MapEditor_CollisionEditor_Paint_Facing_Limit.clamp(0., 180.),
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Hover {
    pub pick: Pick,
    pub hit: Hit,
}
type Targets = Vec<(usize, Moves)>;
impl LayerData {
    pub fn cast(&self, world: &Matrix4x4, ray: Ray) -> Option<Hover> {
        self.bodies
            .iter()
            .enumerate()
            .filter_map(|(i, b)| {
                let hit = Placement::new(b, world)?.ray_cast(b, ray.origin, ray.direction)?;
                Some(Hover { pick: Pick { layer: self.layer, body: i, triangle: hit.triangle }, hit })
            })
            .min_by(|a, b| a.hit.distance.total_cmp(&b.hit.distance))
    }
    pub fn moves(&self, world: &Matrix4x4, hover: Hover, radius: f32) -> Targets {
        self.bodies
            .iter()
            .enumerate()
            .filter_map(|(i, b)| {
                let fallback = (hover.pick.body == i).then_some(hover.hit.vertex);
                Some((i, Placement::new(b, world)?.moves(b, hover.hit.point, radius, fallback)?))
            })
            .collect()
    }
    fn translate(&mut self, targets: &Targets, delta: Vector3) -> Result<()> {
        for (index, moves) in targets {
            moves.translate(Arc::make_mut(&mut self.bodies[*index]), delta)?;
        }
        Ok(())
    }
    fn smooth(&mut self, targets: &Targets, strength: f32) -> Result<()> {
        if let Some(plane) = fit(targets.iter().map(|(i, m)| (self.bodies[*i].as_ref(), m))) {
            for (index, moves) in targets {
                moves.smooth(Arc::make_mut(&mut self.bodies[*index]), plane, strength)?;
            }
        }
        Ok(())
    }
    fn paint(&mut self, world: &Matrix4x4, hover: Hover, paint: Paint, radius: f32) {
        for (i, body) in self.bodies.iter_mut().enumerate() {
            let primary = (hover.pick.body == i).then_some(hover.pick.triangle);
            if primary.is_none() && radius <= 0. {
                continue;
            }
            if let Some(place) = Placement::new(body, world) {
                place.paint(Arc::make_mut(body), paint, primary);
            }
        }
    }
}

pub struct Gesture {
    pub options: Options,
    pub world: Matrix4x4,
    pub drag: Option<(Vector3, Targets)>,
    paint: Option<(Pick, Paint)>,
}
impl Gesture {
    pub fn new(options: Options, world: Matrix4x4) -> Self {
        Self { options, world, drag: None, paint: None }
    }
    pub fn sample(&mut self, layer: &mut LayerData, ray: Ray) -> Result<bool> {
        let opt = self.options;
        if ![
            ray.origin.x,
            ray.origin.y,
            ray.origin.z,
            ray.direction.length_squared(),
            opt.radius,
            opt.step,
            opt.strength,
            opt.limit,
        ]
        .into_iter()
        .all(f32::is_finite)
            || ray.direction.length_squared() < 1e-12
        {
            return Err(AppError::invalid("Invalid collision brush or picking ray"));
        }
        if let Some((anchor, moves)) = &mut self.drag {
            if ray.direction.y.abs() < 1e-6 {
                return Ok(false);
            }
            let t = (anchor.y - ray.origin.y) / ray.direction.y;
            if t <= 0. || !t.is_finite() {
                return Ok(false);
            }
            let mut delta = ray.origin + ray.direction * t - *anchor;
            delta.y = 0.;
            if delta.length_squared() < 1e-10 {
                return Ok(false);
            }
            layer.translate(moves, delta)?;
            *anchor += delta
        } else {
            let Some(hover) = layer.cast(&self.world, ray) else { return Ok(false) };
            if opt.brush == Brush::Paint {
                if self.paint.is_some_and(|(previous, p)| previous == hover.pick && !p.moved(hover.hit.point)) {
                    return Ok(false);
                }
                let paint = Paint::new(hover.hit, opt.material, opt.radius, opt.limit).ok_or_else(stale)?;
                self.paint = Some((hover.pick, paint));
                layer.paint(&self.world, hover, paint, opt.radius)
            } else {
                let targets = layer.moves(&self.world, hover, opt.radius);
                match opt.brush {
                    Brush::Raise => layer.translate(&targets, Vector3::UNIT_Y * opt.step)?,
                    Brush::Lower => layer.translate(&targets, Vector3::UNIT_Y * (-opt.step))?,
                    Brush::Drag => self.drag = Some((hover.hit.point, targets)),
                    Brush::Smooth => layer.smooth(&targets, opt.strength)?,
                    Brush::Paint => return Err(stale()),
                }
            }
        }
        Ok(true)
    }
}
