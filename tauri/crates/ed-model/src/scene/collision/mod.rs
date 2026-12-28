//! Input is captured by a single collision view. Preview strokes belong to
//! the drawing thread, then mouse-up publishes against their starting version.
mod drawing;
use super::Scene;
use crate::collision::{
    self,
    brush::{Brush, Gesture, Mode, Options},
    files::stale,
    page::{Face, Hover},
    Session,
};
use drawing::Drawing;
use sb_contract::{event::SettingsChanged, Event, Result};
use sb_io::{Matrix4x4, Quaternion};
use sb_render::viewport_host::ToolFrame;
use sb_settings::{settings::CollisionBrushMode, KeybindId, MousebindId, Settings};
use sb_viewport::MouseButton;
use std::time::Instant;

struct Active {
    draft: Session,
    stroke: Gesture,
    last: Instant,
}

#[derive(Default)]
pub(super) struct Frame {
    version: u32,
    drawing: Drawing,
    active: Option<Active>,
    sent: bool,
}

fn send(scene: &Scene, draft: Session, material: Option<u32>) -> Result<()> {
    scene.stage.host.edit_project(scene.project, |p| collision::publish(p, scene.view, draft, material))
}

fn shortcut(scene: &Scene, tools: &ToolFrame, s: &Session) -> Result<bool> {
    use KeybindId::*;
    if s.display.mode == Mode::Edit {
        for (key, brush) in [
            (MapEditor_CollisionEditor_Raise, CollisionBrushMode::Raise),
            (MapEditor_CollisionEditor_Lower, CollisionBrushMode::Lower),
            (MapEditor_CollisionEditor_Drag, CollisionBrushMode::Drag),
            (MapEditor_CollisionEditor_Smooth, CollisionBrushMode::Smooth),
        ] {
            if tools.input.is_pressed(key) {
                scene.stage.host.read_project(scene.project, |p| {
                    if collision::current(p, scene.view).is_none_or(|current| current.version != s.version) {
                        return Err(stale());
                    }
                    p.shared.update(|cfg: &mut Settings| cfg.map_editor.MapEditor_CollisionEditor_Brush_Mode = brush);
                    p.emit(Event::SettingsChanged(SettingsChanged {
                        keys: vec!["MapEditor_CollisionEditor_Brush_Mode".into()],
                    }));
                    Ok(())
                })?;
                break;
            }
        }
    } else {
        for (key, mode) in [
            (MapEditor_CollisionEditor_Paint_Material, Mode::Paint),
            (MapEditor_CollisionEditor_Pick_Material, Mode::Pick),
            (MapEditor_CollisionEditor_Select_Material, Mode::Select),
        ] {
            if tools.input.is_pressed(key) {
                let mut next = s.clone();
                next.display.mode = mode;
                send(scene, next, None)?;
                return Ok(true);
            }
        }
    }
    Ok(false)
}

impl Frame {
    pub fn busy(&self) -> bool {
        self.active.is_some()
    }
    pub fn painting(scene: &Scene) -> bool {
        scene.drawn.read().editor.as_ref().is_some_and(|s| s.display.mode != Mode::Off)
    }
    fn process(
        &mut self,
        scene: &Scene,
        tools: &ToolFrame,
        s: &Session,
        world: Matrix4x4,
        settings: &Settings,
    ) -> Result<()> {
        let input = tools.input;
        let button = MousebindId::Viewport_Picking_Action;
        let can =
            tools.can_pick && !input.is_button_down(MouseButton::Right) && !input.is_button_down(MouseButton::Middle);
        let down = can && input.is_mouse_down(button);
        let click = can && input.is_mouse_pressed(button);
        let mode = s.display.mode;
        let layer = s.display.layer;
        if !down {
            if let Some(active) = self.active.take() {
                send(scene, active.draft, None)?;
                self.sent = true;
                return Ok(());
            }
            if can && shortcut(scene, tools, s)? {
                self.sent = true;
                return Ok(());
            }
        }
        let options = Options::of(settings, mode);
        if click {
            match mode {
                Mode::Select | Mode::Pick => {
                    if let Some(hit) = s.work.layer(layer)?.cast(&world, tools.ray) {
                        let mut next = s.clone();
                        let paint = if mode == Mode::Pick {
                            Some(s.work.body(hit.pick)?.materials()[hit.pick.triangle])
                        } else {
                            next.selected = Some(hit.pick);
                            None
                        };
                        send(scene, next, paint)?;
                        self.sent = true;
                    }
                }
                Mode::Edit | Mode::Paint => {
                    let mut active = Active { draft: s.clone(), stroke: Gesture::new(options, world), last: tools.now };
                    if active.stroke.sample(active.draft.work.layer_mut(layer)?, tools.ray)? {
                        self.active = Some(active)
                    }
                }
                Mode::Off => {}
            }
        } else if let Some(active) = &mut self.active {
            let every = settings.map_editor.MapEditor_CollisionEditor_Brush_Interval.max(0.01);
            if matches!(active.stroke.options.brush, Brush::Drag | Brush::Paint)
                || tools.now.saturating_duration_since(active.last).as_secs_f32() >= every
            {
                active.stroke.sample(active.draft.work.layer_mut(layer)?, tools.ray)?;
                active.last = tools.now;
            }
        }
        let current = self.active.as_ref().map_or(s, |a| &a.draft);
        let bodies = current.work.layer(layer)?;
        let drag = self.active.as_ref().and_then(|a| a.stroke.drag.as_ref().map(|d| d.0));
        let hover = if can && drag.is_none() { bodies.cast(&world, tools.ray) } else { None };
        *s.hover.write() = hover.and_then(|h| {
            let vertices = if mode == Mode::Edit {
                bodies.moves(&world, h, options.radius).iter().map(|(_, m)| m.falloff().len()).sum()
            } else {
                0
            };
            let p = h.hit.point;
            Some(Hover { face: Face::of(&current.work, h.pick)?, vertices, mode, position: [p.x, p.y, p.z] })
        });
        self.drawing.cursor(&scene.stage, current, world, settings, hover, drag)?;
        Ok(())
    }

    fn update(&mut self, scene: &Scene, tools: &ToolFrame) -> Result<bool> {
        let (session, world, visible) = {
            let drawn = scene.drawn.read();
            (
                drawn.editor.clone(),
                Matrix4x4::from_quaternion(drawn.display.unwrap_or(Quaternion::IDENTITY)),
                drawn.show_collision,
            )
        };
        let Some(s) = session else {
            *self = Self::default();
            return Ok(false);
        };
        let settings = scene.stage.host.shared.get::<Settings>();
        let model = &settings.model_editor;
        let can = s.display.mode != Mode::Off;
        if !visible
            || !scene.filters.lock().shown.collision
            || !(model.ModelEditor_ViewLowCollision || model.ModelEditor_ViewHighCollision)
        {
            *self = Self::default();
            *s.hover.write() = None;
            return Ok(can);
        }
        if self.version != s.version {
            *self = Self { version: s.version, ..Self::default() }
        }
        if self.sent {
            return Ok(can);
        }
        if can {
            self.process(scene, tools, &s, world, &settings)?
        }
        if !self.sent {
            let preview = self.active.as_ref().map_or(s.as_ref(), |a| &a.draft);
            self.drawing.draw(&scene.stage, world, preview, &settings)?;
        }
        Ok(can)
    }

    pub fn input(&mut self, scene: &Scene, tools: &ToolFrame) -> bool {
        match self.update(scene, tools) {
            Ok(taken) => taken,
            Err(e) => {
                *self = Self::default();
                tracing::warn!("Couldn't update the model collision preview: {e}");
                Self::painting(scene)
            }
        }
    }
}
