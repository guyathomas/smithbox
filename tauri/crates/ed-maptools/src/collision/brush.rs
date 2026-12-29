//! A stroke is evaluated against one snapshot, in world units. The exact same
//! sampling code is used for the live preview and for command replay.
use super::{
    data::{stale, Work},
    finite, point, xyz,
};
use ed_map::havok_banks::Layer;
use sb_collision::{
    brush::{fit, Hit, Moves, Paint, Placement},
    mesh::CollisionBody,
};
use sb_contract::{AppError, Result, TaskContext};
use sb_io::Vector3;
use sb_settings::{settings::CollisionBrushMode, Settings};
use sb_viewport::{BoundingBox, Ray};
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, sync::Arc};
use ts_rs::TS;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, TS)]
pub enum Mode {
    Off,
    Edit,
    Select,
    Pick,
    Paint,
    Subtract,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, TS)]
pub enum Brush {
    Raise,
    Lower,
    Smooth,
    Drag,
    Paint,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct BrushOptions {
    pub mode: Brush,
    pub step: f32,
    pub radius: f32,
    pub strength: f32,
    pub link: bool,
    pub distance: f32,
    pub material: u32,
    pub limit: f32,
}

impl BrushOptions {
    pub fn read(settings: &Settings, mode: Mode) -> Self {
        let cfg = &settings.map_editor;
        let brush = if mode == Mode::Paint {
            Brush::Paint
        } else {
            match cfg.MapEditor_CollisionEditor_Brush_Mode {
                CollisionBrushMode::Lower => Brush::Lower,
                CollisionBrushMode::Smooth => Brush::Smooth,
                CollisionBrushMode::Drag => Brush::Drag,
                _ => Brush::Raise,
            }
        };
        Self {
            mode: brush,
            step: cfg.MapEditor_CollisionEditor_Step.max(0.001),
            radius: if mode == Mode::Paint {
                cfg.MapEditor_CollisionEditor_Paint_Radius.max(0.)
            } else {
                cfg.MapEditor_CollisionEditor_Brush_Radius.max(0.01)
            },
            strength: cfg.MapEditor_CollisionEditor_Smooth_Strength.clamp(0., 1.),
            link: cfg.MapEditor_CollisionEditor_Link_Layers,
            distance: cfg.MapEditor_CollisionEditor_Link_Distance.max(0.),
            material: cfg.MapEditor_CollisionEditor_Paint_Material.max(0) as u32,
            limit: cfg.MapEditor_CollisionEditor_Paint_Facing_Limit.clamp(0., 180.),
        }
    }
    fn check(self) -> Result<()> {
        if self.radius < 0.
            || (self.mode != Brush::Paint && self.radius < 0.01)
            || self.distance < 0.
            || self.step < 0.
            || !(0.0..=1.).contains(&self.strength)
            || !(0.0..=180.).contains(&self.limit)
            || ![self.step, self.radius, self.distance].into_iter().all(f32::is_finite)
        {
            return Err(AppError::invalid("Invalid collision brush settings"));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, TS)]
pub struct Cast {
    pub origin: [f32; 3],
    pub direction: [f32; 3],
}
impl Cast {
    pub fn new(ray: Ray) -> Self {
        Self { origin: xyz(ray.origin), direction: xyz(ray.direction) }
    }
    pub fn ray(self) -> Result<Ray> {
        let origin = point(self.origin)?;
        let direction = point(self.direction)?;
        if !direction.length().is_finite() || direction.length_squared() < 1e-12 {
            return Err(AppError::invalid("Invalid picking ray"));
        }
        Ok(Ray { origin, direction: direction.normalize() })
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Pick {
    pub piece: usize,
    pub body: usize,
    pub hit: Hit,
}

#[derive(Debug, Clone)]
pub struct Move {
    pub piece: usize,
    pub body: usize,
    pub moves: Moves,
}

pub fn linked(layer: Layer) -> Option<Layer> {
    match layer {
        Layer::High => Some(Layer::Low),
        Layer::Low => Some(Layer::High),
        Layer::FallProtection => None,
    }
}

impl Work {
    pub fn cast(&self, ray: Ray, layers: &[Layer]) -> Option<Pick> {
        let mut closest = None;
        let mut distance = f32::MAX;
        for (piece, p) in self.pieces.iter().enumerate() {
            let file = &self.files[p.file];
            if !p.visible || !layers.contains(&file.layer) {
                continue;
            }
            for (body, b) in file.bodies.iter().enumerate() {
                let Some(placement) = Placement::new(b, &p.world) else { continue };
                let Some(hit) = placement.ray_cast(b, ray.origin, ray.direction) else { continue };
                if hit.distance < distance {
                    closest = Some(Pick { piece, body, hit });
                    distance = hit.distance;
                }
            }
        }
        closest
    }
    pub fn mesh(&self, piece: usize, body: usize) -> &CollisionBody {
        &self.files[self.pieces[piece].file].bodies[body]
    }
    fn mesh_mut(&mut self, piece: usize, body: usize) -> &mut CollisionBody {
        Arc::make_mut(&mut self.files[self.pieces[piece].file].bodies[body])
    }
    fn near(&self, pick: Pick, radius: f32) -> Vec<usize> {
        let mut pieces = vec![pick.piece];
        if radius <= 0. {
            return pieces;
        }
        let file = self.pieces[pick.piece].file;
        let layer = self.files[file].layer;
        let bounds = BoundingBox::around(pick.hit.point, Vector3::splat(radius));
        let mut seen = HashSet::from([file]);
        for (i, p) in self.pieces.iter().enumerate() {
            let candidate = &self.files[p.file];
            if !p.visible || candidate.layer != layer || seen.contains(&p.file) {
                continue;
            }
            let overlaps = candidate.bodies.iter().any(|b| {
                let (min, max) = b.bounds();
                BoundingBox::new(min, max).transform(&(*b.transform() * p.world)).intersects(bounds)
            });
            if overlaps {
                pieces.push(i);
                seen.insert(p.file);
            }
        }
        pieces
    }
    pub fn moves(&self, pick: Pick, options: BrushOptions) -> Vec<Move> {
        let mut movements = vec![];
        let mut partners = vec![];
        let point = pick.hit.point;
        for piece in self.near(pick, options.radius) {
            let p = &self.pieces[piece];
            let f = &self.files[p.file];
            let before = movements.len();
            for (body, b) in f.bodies.iter().enumerate() {
                let Some(placement) = Placement::new(b, &p.world) else { continue };
                let fallback = (piece == pick.piece && body == pick.body).then_some(pick.hit.vertex);
                if let Some(moves) = placement.moves(b, point, options.radius, fallback) {
                    movements.push(Move { piece, body, moves });
                }
            }
            if options.link && before < movements.len() {
                if let Some(other) = linked(f.layer) {
                    if let Some(partner) =
                        self.pieces.iter().position(|v| v.object == p.object && self.files[v.file].layer == other)
                    {
                        partners.push(partner);
                    }
                }
            }
        }
        // Only partners of bodies which actually moved should follow the brush.
        for piece in partners {
            let p = &self.pieces[piece];
            for (body, b) in self.files[p.file].bodies.iter().enumerate() {
                let Some(placement) = Placement::new(b, &p.world) else { continue };
                if let Some(moves) = placement.linked(b, point, options.radius, options.distance) {
                    movements.push(Move { piece, body, moves });
                }
            }
        }
        movements
    }

    fn translate(&mut self, moves: &[Move], delta: Vector3) -> Result<()> {
        for m in moves {
            m.moves.translate(self.mesh_mut(m.piece, m.body), delta)?;
        }
        Ok(())
    }
    fn smooth(&mut self, moves: &[Move], strength: f32) -> Result<()> {
        for layer in Layer::ALL {
            let selected =
                moves.iter().filter(|m| self.files[self.pieces[m.piece].file].layer == layer).collect::<Vec<_>>();
            let Some(plane) = fit(selected.iter().map(|m| (self.mesh(m.piece, m.body), &m.moves))) else { continue };
            for m in selected {
                m.moves.smooth(self.mesh_mut(m.piece, m.body), plane, strength)?;
            }
        }
        Ok(())
    }
    fn paint(&mut self, pick: Pick, paint: Paint, radius: f32) {
        for piece in self.near(pick, radius) {
            let p = &self.pieces[piece];
            for (body, b) in self.files[p.file].bodies.iter_mut().enumerate() {
                let primary = (piece == pick.piece && body == pick.body).then_some(pick.hit.triangle);
                if primary.is_none() && radius <= 0. {
                    continue;
                }
                let Some(placement) = Placement::new(b, &p.world) else { continue };
                placement.paint(Arc::make_mut(b), paint, primary);
            }
        }
    }
    pub fn set_material(&mut self, pick: Pick, material: u32) -> Result<()> {
        let b = self.mesh_mut(pick.piece, pick.body);
        b.materials().get(pick.hit.triangle).ok_or_else(stale)?;
        b.set_material(pick.hit.triangle, material);
        Ok(())
    }
}

#[derive(Clone, Serialize, Deserialize, TS)]
pub struct Stroke {
    pub options: BrushOptions,
    pub rays: Vec<Cast>,
}

pub struct Gesture {
    pub stroke: Stroke,
    pub drag: Option<(Vector3, Vec<Move>)>,
    paint: Option<(Pick, Paint)>,
}

impl Gesture {
    pub fn new(options: BrushOptions) -> Self {
        Self { stroke: Stroke { options, rays: vec![] }, drag: None, paint: None }
    }

    pub fn sample(&mut self, work: &mut Work, layer: Layer, cast: Cast) -> Result<bool> {
        let ray = cast.ray()?;
        let opt = self.stroke.options;
        opt.check()?;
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
            if delta.length_squared() < 1e-10 || !finite(delta) {
                return Ok(false);
            }
            work.translate(moves, delta)?;
            *anchor += delta;
        } else {
            let Some(pick) = work.cast(ray, &[layer]) else { return Ok(false) };
            match opt.mode {
                Brush::Paint => {
                    if self.paint.is_some_and(|(last, paint)| {
                        last.piece == pick.piece
                            && last.body == pick.body
                            && last.hit.triangle == pick.hit.triangle
                            && !paint.moved(pick.hit.point)
                    }) {
                        return Ok(false);
                    }
                    let paint = Paint::new(pick.hit, opt.material, opt.radius, opt.limit).ok_or_else(stale)?;
                    self.paint = Some((pick, paint));
                    work.paint(pick, paint, opt.radius);
                }
                mode => {
                    let moves = work.moves(pick, opt);
                    match mode {
                        Brush::Raise => work.translate(&moves, Vector3::UNIT_Y * opt.step)?,
                        Brush::Lower => work.translate(&moves, Vector3::UNIT_Y * (-opt.step))?,
                        Brush::Drag => self.drag = Some((pick.hit.point, moves)),
                        Brush::Smooth => work.smooth(&moves, opt.strength)?,
                        Brush::Paint => return Err(stale()),
                    }
                }
            }
        }
        self.stroke.rays.push(cast);
        Ok(true)
    }
}

pub fn replay(cx: &TaskContext, work: &Work, layer: Layer, stroke: Stroke) -> Result<Work> {
    let mut draft = work.clone();
    let mut gesture = Gesture::new(stroke.options);
    for cast in stroke.rays {
        cx.check()?;
        if !gesture.sample(&mut draft, layer, cast)? {
            return Err(stale());
        }
    }
    Ok(draft)
}
