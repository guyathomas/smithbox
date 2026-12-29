//! The cutting box has its own viewport target. Counts and cuts share the
//! exact same placement, affected files and unit-box transform.
use super::{
    brush::{Cast, Mode},
    data::{stale, Work},
    display::{self, Tab},
    finite, point, session,
    write::{self, Replacement},
    xyz, Claim, Session, View,
};
use ed_map::{
    entities::Places,
    havok_banks::Layer,
    scene::{self, Overlay},
    session::{MapSession, MapViews},
};
use sb_collision::{shapes::Mesh, subtract};
use sb_contract::{AppError, Project, Result, TaskContext};
use sb_io::{Matrix4x4, Quaternion, Vector3};
use sb_settings::{GizmosMode, GizmosSpace};
use sb_viewport::{BoundingBox, Drag, GizmoChoice, GizmoTarget, Transform};
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, sync::Arc};
use ts_rs::TS;

pub const BOX: &str = "collision/box";

#[derive(Clone, Debug, Serialize, Deserialize, TS, PartialEq)]
pub struct Cutter {
    pub position: Option<[f32; 3]>,
    pub angles: [f32; 3],
    pub size: [f32; 3],
    pub layers: Vec<Layer>,
    pub gizmo: bool,
}

impl Default for Cutter {
    fn default() -> Self {
        Self { position: None, angles: [0.; 3], size: [4.; 3], layers: vec![Layer::High, Layer::Low], gizmo: true }
    }
}

fn angles(q: Quaternion) -> [f32; 3] {
    let m = Matrix4x4::from_quaternion(q.normalize());
    let pitch = (-m.m32).clamp(-1., 1.).asin();
    let (yaw, roll) =
        if pitch.cos().abs() > 1e-4 { (m.m31.atan2(m.m33), m.m12.atan2(m.m22)) } else { ((-m.m13).atan2(m.m11), 0.) };
    [pitch, yaw, roll].map(f32::to_degrees)
}

impl Cutter {
    pub fn transform(&self) -> Result<Option<Transform>> {
        let scale = point(self.size)?;
        if self.size.into_iter().any(|v| v < 0.01) {
            return Err(AppError::invalid("The cutting box must be at least 0.01 m on each axis"));
        }
        let a = point(self.angles)? * (std::f32::consts::PI / 180.);
        let rotation = Quaternion::from_yaw_pitch_roll(a.y, a.x, a.z);
        let Some(p) = self.position else { return Ok(None) };
        let transform = Transform::new(point(p)?, rotation, scale);
        let valid = transform
            .world_matrix()
            .invert()
            .is_some_and(|m| m.rows().iter().all(|r| finite(r.xyz()) && r.w.is_finite()));
        if !valid {
            return Err(AppError::invalid("Invalid subtract placement"));
        }
        Ok(Some(transform))
    }

    pub fn draw(&self) -> Result<Overlay> {
        let mut out = Overlay::default();
        let Some(transform) = self.transform()? else { return Ok(out) };
        let world = transform.world_matrix();
        let at = |i: usize| {
            let side = |bit| if i & bit == 0 { -0.5 } else { 0.5 };
            Vector3::new(side(1), side(2), side(4)).transform(&world)
        };
        for (a, b, c) in [(1, 2, 4), (2, 4, 1), (4, 1, 2)] {
            for origin in [0, c] {
                let mut corners = [origin, origin + a, origin + a + b, origin + b].map(at);
                if origin == 0 {
                    corners.reverse();
                }
                let [p, q, r, s] = corners;
                let fill = [255, 69, 0, 51];
                out.triangles.extend([([p, q, r], fill), ([p, r, s], fill)]);
            }
            for start in [0, b, c, b + c] {
                out.front_lines.push((at(start), at(start + a), [255, 69, 0, 255]));
            }
        }
        Ok(out)
    }
}

impl Session {
    pub fn has_box_gizmo(&self) -> bool {
        self.display.tab == Tab::Subtract
            && self.display.mode != Mode::Subtract
            && self.cutter.position.is_some()
            && self.cutter.gizmo
    }

    pub fn box_overlay(&self, project: &Project) -> Result<()> {
        let overlay = if self.display.tab == Tab::Subtract { self.cutter.draw()? } else { Overlay::default() };
        display::set(project, self.work.stamp.view, BOX, overlay)
    }

    pub fn box_target(&self, choice: GizmoChoice) -> scene::Handles {
        if !self.has_box_gizmo() {
            return scene::Handles::Objects;
        }
        let Ok(Some(mut place)) = self.cutter.transform() else { return scene::Handles::Hidden };
        if choice.space == GizmosSpace::World {
            place.rotation = Quaternion::IDENTITY;
        }
        scene::Handles::Tool(GizmoTarget {
            what: scene::ToolTarget { owner: BOX, version: u64::from(self.version) },
            place,
            can_be_scaled: true,
        })
    }

    pub fn moved_box(&self, drag: &Drag<scene::ToolTarget>) -> Option<Cutter> {
        if !self.has_box_gizmo() || drag.what.version != u64::from(self.version) {
            return None;
        }
        let start = self.cutter.transform().ok()??;
        let mut next = self.cutter.clone();
        match drag.mode {
            GizmosMode::Translate => {
                next.position = Some(xyz(start.position + (drag.to.position - drag.from.position)))
            }
            GizmosMode::Rotate => {
                next.angles = angles(drag.to.rotation * drag.from.rotation.inverse() * start.rotation)
            }
            GizmosMode::Scale => next.size = xyz(drag.to.scale.max(Vector3::splat(0.01))),
            _ => return None,
        }
        next.transform().ok()?;
        Some(next)
    }

    pub fn place_box(&mut self, cx: &TaskContext, ray: Option<Cast>) -> Result<()> {
        let view = self.work.stamp.view;
        if self.display.tab != Tab::Subtract {
            return Err(stale());
        }
        let p = if let Some(ray) = ray {
            if self.display.mode != Mode::Subtract {
                return Err(stale());
            }
            let visible =
                self.cutter.layers.iter().copied().filter(|l| self.work.stamp.layers.contains(l)).collect::<Vec<_>>();
            let Some(pick) = self.work.cast(ray.ray()?, &visible) else { return Ok(()) };
            pick.hit.point
        } else {
            cx.read(|project| {
                let views = project.parts.get::<MapViews>()?;
                let &object = views
                    .get(view)?
                    .objects()
                    .first()
                    .ok_or_else(|| AppError::refused("Select an object to place the cutting box"))?;
                let map = project.parts.get::<MapSession>()?.map_of(object)?;
                Ok(Places::of(project, map).world_matrix(object)?.translation())
            })?
        };
        self.cutter.position = Some(xyz(p));
        self.cutter.gizmo = true;
        self.display.mode = Mode::Off;
        Ok(())
    }
}

#[derive(Serialize, TS)]
pub struct Impact {
    version: u32,
    targets: Vec<Affected>,
    blocked: Vec<String>,
}
#[derive(Serialize, TS)]
struct Affected {
    file: String,
    removed: usize,
    cut: usize,
    shared: usize,
}
struct Body {
    body: usize,
    to_box: Matrix4x4,
}
struct Target {
    file: usize,
    bodies: Vec<Body>,
}

fn targets(cx: &TaskContext, work: &Work, cutter: &Cutter, version: u32) -> Result<(Impact, Vec<Target>)> {
    let mut impact = Impact { version, targets: vec![], blocked: vec![] };
    let mut targets = Vec::new();
    let Some(place) = cutter.transform()? else { return Ok((impact, targets)) };
    let world = place.world_matrix();
    let inverse = world.invert().ok_or_else(stale)?;
    let bounds = BoundingBox::around(Vector3::ZERO, Vector3::splat(0.5)).transform(&world);
    let mut seen = HashSet::new();
    for piece in &work.pieces {
        cx.check()?;
        let file = &work.files[piece.file];
        if !piece.visible || !cutter.layers.contains(&file.layer) || seen.contains(&piece.file) {
            continue;
        }
        let mut affected = Affected { file: file.name.clone(), removed: 0, cut: 0, shared: 0 };
        let mut target = Target { file: piece.file, bodies: Vec::new() };
        for (body, b) in file.bodies.iter().enumerate() {
            let placed = *b.transform() * piece.world;
            let (min, max) = b.bounds();
            if !BoundingBox::new(min, max).transform(&placed).intersects(bounds) {
                continue;
            }
            let to_box = placed * inverse;
            if to_box.invert().is_none() {
                return Err(stale());
            }
            let (removed, cut) = subtract::count(b.vertices(), b.triangles(), &to_box)?;
            if removed == 0 && cut == 0 {
                continue;
            }
            target.bodies.push(Body { body, to_box });
            affected.removed += removed;
            affected.cut += cut;
        }
        if !target.bodies.is_empty() {
            seen.insert(piece.file);
            if file.dirty() {
                impact.blocked.push(file.name.clone());
            }
            affected.shared = work.pieces.iter().filter(|p| p.file == piece.file && p.object != piece.object).count();
            impact.targets.push(affected);
            targets.push(target);
        }
    }
    Ok((impact, targets))
}

pub fn preview(cx: TaskContext, args: View) -> Result<Impact> {
    let (version, work, cutter) = cx.read(|project| {
        let s = session(project, args.view).ok_or_else(stale)?;
        s.work.stamp.verify(project)?;
        Ok((s.version, Arc::clone(&s.work), s.cutter.clone()))
    })?;
    let (impact, _) = targets(&cx, &work, &cutter, version)?;
    cx.read(|p| {
        if !session(p, args.view).is_some_and(|s| s.version == version) || work.visibility_changed(p) {
            return Err(stale());
        }
        work.stamp.verify(p)
    })?;
    Ok(impact)
}

pub fn apply(cx: &TaskContext, guard: Claim, next: &Session) -> Result<Vec<String>> {
    let work = &next.work;
    if next.display.tab != Tab::Subtract {
        return Err(stale());
    }
    let (impact, targets) = targets(cx, work, &next.cutter, next.version)?;
    if !impact.blocked.is_empty() {
        return Err(AppError::refused(format!("Commit or discard pending edits to {}", impact.blocked.join(", "))));
    }
    let mut changes = vec![];
    for target in targets {
        let file = &work.files[target.file];
        let mut change = Replacement::new(file);
        for cut in target.bodies {
            cx.check()?;
            let b = &file.bodies[cut.body];
            let result = subtract::subtract(b.vertices(), b.triangles(), b.materials(), b.keys(), &cut.to_box)?;
            if !result.is_changed() {
                return Err(stale());
            }
            let mesh = Mesh { vertices: &result.vertices, triangles: &result.triangles, materials: &result.materials };
            change.rebuild(b, mesh, &result.keys, false)?;
        }
        changes.push(change);
    }
    write::save(cx, |project| {
        guard.check(project)?;
        if work.visibility_changed(project) {
            return Err(stale());
        }
        let changed = write::apply(project, &work.stamp, changes, None, |_| Ok(()))?;
        super::after_write(project, guard.view, next, false);
        Ok(changed)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn handles_round_trip_pitch_yaw_roll_even_when_the_box_is_vertical() {
        for pitch in [-90., -60., 0., 45., 90.] {
            let cut = Cutter {
                position: Some([2., 10., -9.]),
                angles: [pitch, 130., -11.],
                size: [0.8, 2.1, 5.],
                ..Cutter::default()
            };
            let Some(t) = cut.transform().unwrap() else { panic!() };
            let again = Cutter { angles: angles(t.rotation), ..cut }.transform().unwrap().unwrap();
            for axis in [Vector3::UNIT_X, Vector3::UNIT_Y, Vector3::UNIT_Z] {
                assert!(axis.transform(&t.world_matrix()).distance(axis.transform(&again.world_matrix())) < 0.003);
            }
        }
    }
}
