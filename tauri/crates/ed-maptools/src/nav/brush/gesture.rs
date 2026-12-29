//! Pointer state on the render thread. The live marker and outline are transient.
//! A complete stroke is replayed in the task against its original revision.
use super::super::{
    data::{stale, Source},
    display::{self, point, xyz, Display, Hit, Mode},
    input::Hook,
    topology::{FaceCorner, Topology, Triangle},
    Action, Session,
};
use super::{BrushMode, BrushStroke, Movement, Work};
use crate::capture::sphere;
use ed_map::scene;
use parking_lot::{Mutex, RwLock};
use sb_contract::{Host, ProjectId, Result};
use sb_io::Vector3;
use sb_render::viewport_host::ToolFrame;
use sb_settings::{KeybindId, MousebindId, Settings};
use sb_viewport::{MouseButton, Ray};
use serde::Serialize;
use std::{sync::Arc, time::Instant};
use ts_rs::TS;

pub const CURSOR: &str = "navigation-edit-cursor";

#[derive(Clone, Copy, Serialize, TS, PartialEq)]
pub struct Hover {
    entry: usize,
    face: Option<usize>,
    vertex: Option<usize>,
    position: [f32; 3],
    vertices: usize,
    meshes: usize,
}

struct Stroke {
    record: BrushStroke,
    moves: Vec<Movement>,
    anchor: Vector3,
    last: Instant,
}
struct Frame {
    work: Arc<Work>,
    stroke: Option<Stroke>,
    sent: bool,
    dirty: bool,
}

pub struct Gesture {
    source: Arc<Source>,
    display: Display,
    draft: Option<Triangle>,
    hover: Arc<RwLock<Option<Hover>>>,
    state: Mutex<Frame>,
}

impl Gesture {
    pub fn new(session: &Session) -> Option<Self> {
        if !session.display.mode.is_edit() {
            return None;
        }
        Some(Self {
            source: session.source.clone(),
            display: session.display.clone(),
            draft: session.triangle.clone(),
            hover: session.hover.clone(),
            state: Mutex::new(Frame { work: session.work.clone()?, stroke: None, sent: false, dirty: true }),
        })
    }

    pub fn frame(&self, host: &Host, project: ProjectId, hook: &Hook, tools: &ToolFrame) -> Result<Option<Action>> {
        let mut state = self.state.lock();
        if state.sent {
            return Ok(None);
        }
        let input = &tools.input;
        let button = MousebindId::Viewport_Picking_Action;
        let down = input.is_mouse_down(button);
        let can =
            tools.can_pick && !(input.is_button_down(MouseButton::Right) || input.is_button_down(MouseButton::Middle));
        if state.stroke.is_some() && !(can && down) {
            let stroke = state.stroke.take().ok_or_else(stale)?;
            if !stroke.record.offsets.is_empty() || self.display.brush.mode != BrushMode::Drag {
                state.sent = true;
                return Ok(Some(Action::Brush { stroke: stroke.record }));
            }
        }
        if can && !down && self.display.mode == Mode::Brush && state.stroke.is_none() {
            use KeybindId::*;
            for (key, mode) in [
                (MapEditor_NavigationEditor_Raise, BrushMode::Raise),
                (MapEditor_NavigationEditor_Lower, BrushMode::Lower),
                (MapEditor_NavigationEditor_Drag, BrushMode::Drag),
                (MapEditor_NavigationEditor_Smooth, BrushMode::Smooth),
            ] {
                if input.is_pressed(key) {
                    let mut display = self.display.clone();
                    display.brush.mode = mode;
                    return Ok(Some(Action::Display { display }));
                }
            }
        }
        let settings = host.shared.get::<Settings>();
        let cursor = settings.map_editor.MapEditor_CollisionEditor_Cursor_Color;
        let vertex = settings.map_editor.MapEditor_CollisionEditor_Vertex_Color;
        let mut drawing = scene::Overlay::default();
        let mut command = None;
        let mut hover = None;
        let click = can && input.is_mouse_pressed(button);
        let drag = self.display.brush.mode == BrushMode::Drag && state.stroke.is_some();
        let hit = if drag {
            state.stroke.as_ref().and_then(|s| s.record.samples.first().copied())
        } else if can {
            state.work.hit(&self.source, &self.display, tools.ray)
        } else {
            None
        };
        match self.display.mode {
            Mode::FaceAdd => {
                let mut points = Vec::new();
                if let Some(draft) = &self.draft {
                    for corner in &draft.corners {
                        let p = point(corner.position)?;
                        points.push(p);
                        sphere(&mut drawing, p, 0.1, vertex, 100.);
                    }
                }
                if can {
                    if let Some((entry, corner)) = self.corner(&state.work, tools.ray, hit) {
                        let p = point(corner.position)?;
                        points.push(p);
                        sphere(&mut drawing, p, 0.1, cursor, 100.);
                        hover = Some(Hover {
                            entry,
                            face: hit.map(|h| h.face.face),
                            vertex: corner.vertex,
                            position: corner.position,
                            vertices: 0,
                            meshes: 0,
                        });
                        if click {
                            command = Some(Action::Topology { edit: Topology::Place { entry, corner } });
                        }
                    }
                }
                for segment in points.windows(2) {
                    drawing.lines.push((segment[0], segment[1], [255, 220, 0, 255]));
                }
                if points.len() == 3 {
                    drawing.lines.push((points[2], points[0], [255, 220, 0, 255]));
                }
            }
            Mode::FaceRemove => {
                if let Some(hit) = hit {
                    let entry = hit.face.entry;
                    let edit = &state.work.get(entry)?.edit;
                    let face = edit.face_corners(hit.face.face);
                    for (&a, &b) in face.iter().zip(face.iter().cycle().skip(1)) {
                        if let (Some(a), Some(b)) = (edit.world_vertex(a), edit.world_vertex(b)) {
                            drawing.lines.push((a, b, [255, 64, 80, 255]));
                        }
                    }
                    hover = Some(Hover {
                        entry,
                        face: Some(hit.face.face),
                        vertex: None,
                        position: hit.point,
                        vertices: face.len(),
                        meshes: 0,
                    });
                    if click {
                        command = Some(Action::Topology { edit: Topology::Remove { face: hit.face } });
                    }
                }
            }
            Mode::Brush => {
                if let Some(hit) = hit {
                    let brush = self.display.brush;
                    let p = point(hit.point)?;
                    let index =
                        state.work.get(hit.face.entry)?.edit.nearest_corner(hit.face.face, p).ok_or_else(stale)?;
                    let moves = if let Some(stroke) = state.stroke.as_ref().filter(|_| drag) {
                        stroke.moves.clone()
                    } else {
                        state.work.moves(&self.source, &self.display, hit)?
                    };
                    if click && state.stroke.is_none() {
                        let record = BrushStroke { samples: vec![hit], offsets: Vec::new() };
                        state.stroke = Some(Stroke { record, moves: moves.clone(), anchor: p, last: Instant::now() });
                        if brush.mode != BrushMode::Drag {
                            Arc::make_mut(&mut state.work).sample(brush, &moves)?;
                        }
                    } else if let Some(stroke) = state.stroke.as_mut() {
                        if drag {
                            if let Some(next) = on_plane(tools.ray, stroke.anchor.y) {
                                let mut delta = next - stroke.anchor;
                                delta.y = 0.;
                                if delta.length_squared() >= 1e-10 {
                                    stroke.anchor += delta;
                                    stroke.record.offsets.push(xyz(delta));
                                    Arc::make_mut(&mut state.work).move_by(&moves, delta)?;
                                }
                            }
                        } else if stroke.last.elapsed().as_secs_f32() >= brush.interval {
                            stroke.last = Instant::now();
                            stroke.record.samples.push(hit);
                            Arc::make_mut(&mut state.work).sample(brush, &moves)?;
                        }
                    }
                    let centre = state.stroke.as_ref().filter(|_| drag).map_or(p, |s| s.anchor);
                    let mark = state.work.get(hit.face.entry)?.edit.world_vertex(index).ok_or_else(stale)?;
                    sphere(&mut drawing, centre, brush.radius, cursor, brush.opacity);
                    sphere(&mut drawing, mark, (brush.radius * 0.6).min(0.1), vertex, 100.);
                    if state.stroke.is_some() {
                        outline(&state.work, &moves, &mut drawing)?;
                    }
                    hover = Some(Hover {
                        entry: hit.face.entry,
                        face: Some(hit.face.face),
                        vertex: Some(index),
                        position: xyz(centre),
                        vertices: moves.iter().map(|m| m.weights.len()).sum(),
                        meshes: moves.len(),
                    });
                }
            }
            _ => return Ok(None),
        }
        let publish = std::mem::take(&mut state.dirty) || state.stroke.is_some() || hover != *self.hover.read();
        if publish {
            *self.hover.write() = hover;
            host.read_project(project, |p| {
                let Some(s) = super::super::session(p, hook.view) else { return Ok(()) };
                if s.version == hook.version {
                    display::set(p, hook.view, CURSOR, drawing)?;
                }
                Ok(())
            })?;
        }
        Ok(command)
    }

    fn corner(&self, work: &Work, ray: Ray, hit: Option<Hit>) -> Option<(usize, FaceCorner)> {
        let entry = self.draft.as_ref().map(|t| t.entry).or_else(|| hit.map(|h| h.face.entry))?;
        let copy = work.get(entry).ok()?;
        let direction = ray.direction.normalize();
        let snap = self.display.brush.snap;
        let mut distance = snap;
        let mut along = f32::MAX;
        let mut best = None;
        if snap > 0. {
            for i in 0..copy.edit.vertices().len() {
                if copy.allowed.as_ref().is_some_and(|ids| !ids.contains(&i)) {
                    continue;
                }
                let world = copy.edit.world_vertex(i)?;
                let t = (world - ray.origin).dot(direction);
                if t <= 0. {
                    continue;
                }
                let d = (ray.origin + direction * t).distance(world);
                if d < distance - 1e-4 || (d <= distance + 1e-4 && t < along) {
                    best = Some((i, world));
                    distance = d;
                    along = t;
                }
            }
        }
        let surface = hit.and_then(|h| point(h.point).ok());
        if let Some((i, p)) = best.filter(|_| surface.is_none_or(|p| along <= p.distance(ray.origin) + snap)) {
            return Some((entry, FaceCorner { vertex: Some(i), position: xyz(p) }));
        }
        let position = surface.or_else(|| on_plane(ray, self.draft.as_ref()?.corners.last()?.position[1]))?;
        Some((entry, FaceCorner { vertex: None, position: xyz(position) }))
    }
}

fn on_plane(ray: Ray, y: f32) -> Option<Vector3> {
    if ray.direction.y.abs() < 1e-6 {
        return None;
    }
    let t = (y - ray.origin.y) / ray.direction.y;
    (t >= 0. && t.is_finite()).then(|| ray.origin + ray.direction * t)
}

fn outline(work: &Work, moves: &[Movement], drawing: &mut scene::Overlay) -> Result<()> {
    for movement in moves {
        let copy = work.get(movement.entry)?;
        let moved = movement.weights.iter().map(|(i, _)| *i).collect::<std::collections::HashSet<_>>();
        for i in 0..copy.faces {
            let face = copy.edit.face_corners(i);
            if face.len() < 3 || !face.iter().any(|v| moved.contains(v)) {
                continue;
            }
            let Some(points) = face.iter().map(|&i| copy.edit.world_vertex(i)).collect::<Option<Vec<_>>>() else {
                continue;
            };
            for pair in points[1..].windows(2) {
                drawing.triangles.push(([points[0], pair[0], pair[1]], [30, 193, 220, 105]));
            }
            for (&a, &b) in points.iter().zip(points.iter().cycle().skip(1)) {
                drawing.lines.push((a, b, [111, 223, 239, 220]));
            }
        }
    }
    Ok(())
}
