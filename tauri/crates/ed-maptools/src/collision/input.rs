//! Viewport capture. The render thread previews a private stroke. On release
//! one command replays its accepted samples against the original revision.
use super::{
    brush::{Brush, BrushOptions, Cast, Gesture, Mode},
    data::{stale, Work},
    display,
    page::Face,
    session, Action, Request, Session,
};
use crate::capture::sphere;
use ed_map::scene;
use parking_lot::Mutex;
use sb_contract::{event::SettingsChanged, Call, Event, Host, ProjectId, Result};
use sb_render::viewport_host::ToolFrame;
use sb_settings::{settings::CollisionBrushMode, KeybindId, MousebindId, Settings};
use sb_viewport::MouseButton;
use serde::Serialize;
use std::{
    collections::HashSet,
    sync::{Arc, Weak},
    time::Instant,
};
use ts_rs::TS;

#[derive(Clone, Serialize, TS)]
pub struct Hover {
    face: Face,
    vertices: usize,
    files: usize,
    linked: usize,
    partner: Option<String>,
}

struct Frame {
    preview: Arc<Work>,
    stroke: Option<Gesture>,
    sent: bool,
    last: Instant,
}

pub struct Hook {
    host: Weak<Host>,
    session: Session,
    frame: Mutex<Frame>,
}

impl Hook {
    pub fn new(host: &Arc<Host>, s: &Session) -> Self {
        Self {
            host: Arc::downgrade(host),
            session: s.clone(),
            frame: Mutex::new(Frame { preview: s.work.clone(), stroke: None, sent: false, last: Instant::now() }),
        }
    }
    fn send(&self, project: ProjectId, action: Action) {
        let Some(host) = self.host.upgrade() else { return };
        let request = Request { view: self.session.work.stamp.view, version: self.session.version, action };
        let Ok(args) = serde_json::to_value(request) else { return };
        if let Err(e) = host.call(Call { name: "map/collision/action".into(), project: Some(project), args }) {
            tracing::error!("Collision gesture failed: {e}");
        }
    }

    fn shortcuts(&self, host: &Host, project: ProjectId, tools: &ToolFrame) -> Result<Option<Action>> {
        use KeybindId::*;
        if self.session.display.mode == Mode::Edit {
            for (key, brush) in [
                (MapEditor_CollisionEditor_Raise, CollisionBrushMode::Raise),
                (MapEditor_CollisionEditor_Lower, CollisionBrushMode::Lower),
                (MapEditor_CollisionEditor_Drag, CollisionBrushMode::Drag),
                (MapEditor_CollisionEditor_Smooth, CollisionBrushMode::Smooth),
            ] {
                if tools.input.is_pressed(key) {
                    host.read_project(project, |p| {
                        let current = session(p, self.session.work.stamp.view).ok_or_else(stale)?;
                        if self.session.version != current.version {
                            return Err(stale());
                        }
                        p.shared
                            .update(|cfg: &mut Settings| cfg.map_editor.MapEditor_CollisionEditor_Brush_Mode = brush);
                        p.emit(Event::SettingsChanged(SettingsChanged {
                            keys: vec!["MapEditor_CollisionEditor_Brush_Mode".into()],
                        }));
                        Ok(())
                    })?;
                    break;
                }
            }
        } else if matches!(self.session.display.mode, Mode::Select | Mode::Pick | Mode::Paint) {
            for (key, mode) in [
                (MapEditor_CollisionEditor_Paint_Material, Mode::Paint),
                (MapEditor_CollisionEditor_Pick_Material, Mode::Pick),
                (MapEditor_CollisionEditor_Select_Material, Mode::Select),
            ] {
                if tools.input.is_pressed(key) {
                    return Ok(Some(Action::Display {
                        display: display::Display { mode, ..self.session.display.clone() },
                    }));
                }
            }
        }
        Ok(None)
    }

    fn frame(&self, host: &Host, project: ProjectId, tools: &ToolFrame, state: &mut Frame) -> Result<Option<Action>> {
        let input = &tools.input;
        let button = MousebindId::Viewport_Picking_Action;
        let display = &self.session.display;
        let mode = display.mode;
        let can = tools.can_pick
            && !input.is_button_down(MouseButton::Right)
            && !input.is_button_down(MouseButton::Middle)
            && self.session.work.stamp.layers.contains(&display.layer);
        let down = can && input.is_mouse_down(button);
        if !down {
            if let Some(gesture) = state.stroke.take() {
                let count = gesture.stroke.rays.len();
                if count > 0 && (gesture.stroke.options.mode != Brush::Drag || count > 1) {
                    return Ok(Some(Action::Stroke { stroke: gesture.stroke }));
                }
            }
            if can {
                if let Some(a) = self.shortcuts(host, project, tools)? {
                    return Ok(Some(a));
                }
            }
        }
        let settings = host.shared.get::<Settings>();
        let cfg = &settings.map_editor;
        let options = BrushOptions::read(&settings, mode);
        let layer = display.layer;
        let cast = Cast::new(tools.ray);
        let click = can && input.is_mouse_pressed(button);
        let mut dirty = false;
        if click {
            match mode {
                Mode::Pick | Mode::Select => return Ok(Some(Action::Pick { ray: cast })),
                Mode::Edit | Mode::Paint => {
                    let mut gesture = Gesture::new(options);
                    if gesture.sample(Arc::make_mut(&mut state.preview), layer, cast)? {
                        state.stroke = Some(gesture);
                        state.last = Instant::now();
                        dirty = true;
                    }
                }
                _ => (),
            }
        } else if down {
            if let Some(gesture) = &mut state.stroke {
                let due = matches!(gesture.stroke.options.mode, Brush::Drag | Brush::Paint)
                    || state.last.elapsed().as_secs_f32() >= cfg.MapEditor_CollisionEditor_Brush_Interval.max(0.01);
                if due {
                    dirty = gesture.sample(Arc::make_mut(&mut state.preview), layer, cast)?;
                    state.last = Instant::now();
                }
            }
        }
        let work = &state.preview;
        let mut drawing = scene::Overlay::default();
        let mut hover = None;
        let color = cfg.MapEditor_CollisionEditor_Cursor_Color;
        let alpha = cfg.MapEditor_CollisionEditor_Cursor_Fill_Alpha;
        let radius = options.radius;
        let drag = state.stroke.as_ref().and_then(|s| s.drag.as_ref());
        if let Some((point, _)) = drag {
            sphere(&mut drawing, *point, radius, color, alpha);
        } else if let Some(pick) = can.then(|| work.cast(tools.ray, &[layer])).flatten() {
            if let Some(face) = Face::new(work, pick) {
                let mut cursor = Hover { face, files: 0, vertices: 0, linked: 0, partner: None };
                if mode == Mode::Edit {
                    sphere(&mut drawing, pick.hit.point, radius, color, alpha);
                    let body = work.mesh(pick.piece, pick.body);
                    let world = *body.transform() * work.pieces[pick.piece].world;
                    let v = body.vertices()[pick.hit.vertex].transform(&world);
                    sphere(&mut drawing, v, (radius * 0.6).min(0.15), cfg.MapEditor_CollisionEditor_Vertex_Color, 100.);
                    let mut files = HashSet::new();
                    let partner = super::brush::linked(layer).and_then(|other| {
                        work.pieces.iter().find(|p| p.object == cursor.face.object && work.files[p.file].layer == other)
                    });
                    cursor.partner = partner.map(|p| work.files[p.file].name.clone());
                    for m in work.moves(pick, options) {
                        let f = work.pieces[m.piece].file;
                        let n = m.moves.falloff().len();
                        if partner.is_some_and(|p| p.file == f) {
                            cursor.linked += n;
                        }
                        cursor.vertices += n;
                        files.insert(f);
                    }
                    cursor.files = files.len();
                } else {
                    if let Some(points) = display::triangle(work, pick) {
                        display::outline(&mut drawing, points, [255; 4]);
                    }
                    if mode == Mode::Paint && radius > 0. {
                        sphere(&mut drawing, pick.hit.point, radius, color, alpha);
                    }
                }
                hover = Some(cursor);
            }
        }
        *self.session.hover.write() = hover;
        let view = work.stamp.view;
        host.read_project(project, |p| {
            let current = session(p, view).ok_or_else(stale)?;
            if current.version != self.session.version {
                return Err(stale());
            }
            if dirty {
                work.stamp.verify(p)?;
                current.preview.lock().draw(p, work, display)?;
            }
            display::set(p, view, display::CURSOR, drawing)
        })?;
        Ok(None)
    }
}

impl scene::Tools for Hook {
    fn handles(&self, view: u32, choice: sb_viewport::GizmoChoice) -> scene::Handles {
        if view != self.session.work.stamp.view {
            return scene::Handles::Objects;
        }
        if self.session.display.mode == Mode::Subtract {
            return scene::Handles::Hidden;
        }
        self.session.box_target(choice)
    }
    fn drag(&self, host: &Host, project: ProjectId, view: u32, drag: &sb_viewport::Drag<scene::ToolTarget>) -> bool {
        if view != self.session.work.stamp.view || drag.what.owner != super::subtract::BOX {
            return false;
        }
        let Some(cutter) = self.session.moved_box(drag) else { return true };
        if drag.is_over {
            self.send(project, Action::SetBox { cutter });
        } else if let Err(error) = host.read_project(project, |p| {
            if session(p, view).is_none_or(|s| s.version != self.session.version) {
                return Err(stale());
            }
            display::set(p, view, super::subtract::BOX, cutter.draw()?)
        }) {
            tracing::debug!("Collision box: {error}");
        }
        true
    }
    fn is_painting(&self, _: &Host, _: ProjectId, view: u32) -> bool {
        self.session.work.stamp.view == view && matches!(self.session.display.mode, Mode::Edit | Mode::Paint)
    }

    fn use_tools(&self, host: &Host, project: ProjectId, view: u32, tools: &mut ToolFrame) -> bool {
        if self.session.work.stamp.view != view {
            return false;
        }
        if self.session.display.mode == Mode::Off {
            return false;
        }
        if self.session.display.mode == Mode::Subtract {
            if tools.can_pick && tools.input.is_mouse_pressed(MousebindId::Viewport_Picking_Action) {
                self.send(project, Action::PlaceBox { ray: Some(Cast::new(tools.ray)) });
            }
            return true;
        }
        let mut state = self.frame.lock();
        if state.sent {
            return true;
        }
        match self.frame(host, project, tools, &mut state) {
            Ok(Some(action)) => {
                state.sent = true;
                drop(state);
                self.send(project, action);
            }
            Ok(None) => (),
            Err(error) => {
                state.stroke = None;
                state.preview = self.session.work.clone();
                tracing::debug!("Collision cursor: {error}");
            }
        }
        true
    }
}
