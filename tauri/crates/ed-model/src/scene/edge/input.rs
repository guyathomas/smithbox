use super::{
    drawing::{Drawing, Marks},
    *,
};
use crate::edge::{Command, Hover, Target};
use sb_contract::{AppError, Result};
use sb_io::Vector2;
use sb_mapfiles::{edge::EdgeType, edge_edit::HandleKind};
use sb_render::viewport_host::ToolFrame;
use sb_settings::{keybinds::key_from_code, GizmosMode, MousebindId, ViewportSettings};
use sb_viewport::{BoundingBox, GizmoChoice, Ray, Transform};
use std::sync::atomic::Ordering;

struct Press {
    before: Stamp,
    selected: Stamp,
    mouse: Vector2,
    distance: f32,
    preview: Option<Vector3>,
}
#[derive(Default)]
pub(in crate::scene) struct Frame {
    drawing: Drawing,
    edge: Option<Arc<Edge>>,
    handles: Arc<[Handle]>,
    press: Option<Press>,
    gizmo: Option<(Stamp, Vector3)>,
}

struct Pick<'a> {
    distance: f32,
    entry: usize,
    handle: Option<&'a Handle>,
}

fn pick<'a>(context: &Context, ray: Ray, handles: &'a [Handle], settings: &ViewportSettings) -> Option<Pick<'a>> {
    let point = (settings.Viewport_Edge_Point_Size * 1.6).max(0.04);
    let segment = (settings.Viewport_Edge_Segment_Radius * 3.).max(0.04);
    let by_distance = |a: &Pick, b: &Pick| a.distance.total_cmp(&b.distance);
    let handle = handles
        .iter()
        .filter_map(|h| {
            let radius = if h.kind == HandleKind::Pull { point * 0.8 } else { point };
            let center = h.position.transform(&context.world);
            let distance = edit::ray_sphere(ray.origin, ray.direction, center, radius)?;
            Some(Pick { distance, entry: h.entry()?, handle: Some(h) })
        })
        .min_by(by_distance);
    handle.or_else(|| {
        context
            .source
            .edge
            .as_ref()?
            .edges
            .iter()
            .enumerate()
            .filter_map(|(entry, e)| {
                if !edit::is_segment(e) || e.v1 == e.v2 {
                    return None;
                }
                let a = e.v1.transform(&context.world);
                let b = e.v2.transform(&context.world);
                let distance = edit::ray_segment(ray.origin, ray.direction, a, b, segment)?;
                Some(Pick { entry, distance, handle: None })
            })
            .min_by(by_distance)
    })
}

fn target(context: &Context, local: Ray, hit: Option<&Pick>) -> Option<Target> {
    let distance = context.surface.as_ref().and_then(|s| s.hit(local));
    if let Some(handle) = hit.filter(|h| h.distance <= distance.unwrap_or(f32::MAX) + 0.05).and_then(|h| h.handle) {
        return Some(Target {
            local: handle.position,
            point: handle.points.first().copied(),
            view: Some(local.direction),
        });
    }
    Some(Target { local: local.origin + local.direction * distance?, point: None, view: Some(local.direction) })
}

fn send(scene: &Scene, stamp: Stamp, command: Command) -> Result<Arc<Session>> {
    scene.stage.host.edit_project(scene.project, |p| edge::apply(p, stamp, command))
}

fn focus(c: &Context, s: &Session, tools: &mut ToolFrame) {
    if !s.focus.swap(false, Ordering::AcqRel) {
        return;
    }
    let Some(entry) = s.selected.and_then(|i| c.source.edge.as_ref()?.edges.get(i)) else { return };
    let mut points = vec![entry.v1, entry.v2];
    if entry.r#type == EdgeType::Grapple && entry.v3 != Vector3::ZERO {
        points.push(entry.v3);
    }
    let Some(bounds) = BoundingBox::from_points(points.into_iter().map(|v| v.transform(&c.world))) else { return };
    let pad = Vector3::splat(tools.settings.Viewport_Edge_Point_Size.max(0.25));
    tools.camera.fit_box(BoundingBox::new(bounds.min - pad, bounds.max + pad), tools.settings);
}

impl Frame {
    pub fn busy(&self) -> bool {
        self.press.is_some() || self.gizmo.is_some()
    }
    pub fn active(scene: &Scene) -> bool {
        scene.stage.host.shared.get::<Settings>().model_editor.ModelEditor_DisplayEdgePoints
            && scene.drawn.read().edge.editing()
    }
    fn handles(&mut self, c: &Context) -> Arc<[Handle]> {
        match (&self.edge, &c.source.edge) {
            (None, None) => (),
            (Some(a), Some(b)) if Arc::ptr_eq(a, b) => (),
            (_, file) => {
                self.edge.clone_from(file);
                self.handles = Arc::from(file.as_deref().map(edit::handles).unwrap_or_default());
            }
        }
        self.handles.clone()
    }
    pub fn gizmo_target(&mut self, scene: &Scene, settings: &ViewportSettings) -> Option<(Stamp, Transform)> {
        if self.press.is_some() || GizmoChoice::of(settings).mode != GizmosMode::Translate {
            return None;
        }
        let c = Context::of(scene);
        let session = c.session().filter(|s| s.mode == Mode::Select)?;
        let point = c.picked(&self.handles(&c))?;
        Some((session.stamp, Transform::new(point, Quaternion::IDENTITY, Vector3::ONE)))
    }
    pub fn gizmo_drag(&mut self, scene: &Scene, stamp: Stamp, world: Vector3, commit: bool) -> Result<()> {
        self.gizmo = None;
        let c = Context::of(scene);
        let Some(s) = c.session().filter(|s| s.stamp == stamp && s.mode == Mode::Select) else { return Ok(()) };
        let local =
            world.transform(&c.world.invert().ok_or_else(|| AppError::invalid("Noninvertible EDGE placement"))?);
        if commit {
            send(scene, s.stamp, Command::Move(local))?;
        } else {
            self.gizmo = Some((stamp, local));
        }
        Ok(())
    }
    pub fn input(&mut self, scene: &Scene, tools: &mut ToolFrame) -> bool {
        match self.update(scene, tools) {
            Ok(active) => active,
            Err(error) => {
                *self = Self::default();
                tracing::warn!("Could not update the model EDGE tool: {error}");
                Self::active(scene)
            }
        }
    }
    fn update(&mut self, scene: &Scene, tools: &mut ToolFrame) -> Result<bool> {
        let settings = scene.stage.host.shared.get::<Settings>();
        let c = Context::of(scene);
        if let Some(session) = c.session() {
            focus(&c, session, tools);
        }
        if !c.visible(&settings) || (c.source.edge.is_none() && !c.source.editing()) {
            *self = Self::default();
            return Ok(false);
        }
        let handles = self.handles(&c);
        let mut marks = Marks::default();
        let Some(session) = c.session().filter(|s| s.mode != Mode::Off) else {
            self.press = None;
            self.gizmo = None;
            self.drawing.show(scene, &settings, &c, &handles, marks)?;
            return Ok(false);
        };
        let stamp = session.stamp;
        let direction = tools.ray.direction.normalize();
        let ray = Ray::new(tools.ray.origin, direction);
        let Some(inverse) = c.world.invert() else { return Ok(true) };
        let local = ray.transform(&inverse);
        let button = MousebindId::Viewport_Picking_Action;
        let down = tools.input.is_mouse_down(button);
        let click = tools.can_pick && tools.input.is_mouse_pressed(button);
        let hit = tools.can_pick.then(|| pick(&c, ray, &handles, tools.settings)).flatten();
        let mut hover = Hover::default();
        if let Some((start, point)) = self.gizmo {
            if start == stamp {
                marks.preview = Some(point)
            } else {
                self.gizmo = None
            }
        } else if let Some(mut press) = self.press.take() {
            // A sync caused by mouse-down may be in flight. No unrelated
            // row, history edit or model can inherit this gesture.
            if stamp == press.before || stamp == press.selected {
                if !down || tools.input.is_mouse_released(button) {
                    if let Some(position) = press.preview {
                        send(scene, press.selected, Command::Move(position))?;
                    }
                } else {
                    if press.preview.is_some() || press.mouse.distance(tools.input.pointer) > 4. {
                        let t = c.surface.as_ref().and_then(|s| s.hit(local)).unwrap_or(press.distance);
                        press.preview = Some(local.origin + local.direction * t);
                    }
                    marks.preview = press.preview;
                    self.press = Some(press);
                }
            }
        } else if session.mode == Mode::Select {
            marks.point = hit.as_ref().and_then(|h| h.handle);
            marks.hover = hit.as_ref().map(|h| h.entry);
            if click {
                let picked = hit.as_ref().map(|h| (h.entry, h.handle.map(|a| a.points[0].point)));
                let next = send(scene, stamp, Command::Pick(picked))?;
                if let Some(hit) = hit.filter(|h| h.handle.is_some()) {
                    self.press = Some(Press {
                        before: stamp,
                        selected: next.stamp,
                        mouse: tools.input.pointer,
                        distance: hit.distance,
                        preview: None,
                    });
                }
            }
        } else {
            marks.target = tools.can_pick.then(|| target(&c, local, hit.as_ref())).flatten();
            if let Some(at) = marks.target {
                marks.point = at.point.and_then(|_| hit.as_ref()?.handle);
                hover.target = Some(edge::fields::xyz(at.local));
            }
            let finish =
                ["Escape", "Enter"].into_iter().filter_map(key_from_code).any(|key| tools.input.is_key_pressed(key));
            if finish && session.anchor(&handles).is_some() {
                send(scene, stamp, Command::Finish)?;
            } else if click {
                send(scene, stamp, Command::Place(marks.target))?;
            }
        }
        hover.entry = marks.hover.or_else(|| marks.point?.entry());
        hover.handle = marks.point.map(|h| h.points[0].point);
        *session.hover.write() = hover;
        self.drawing.show(scene, &settings, &c, &handles, marks)?;
        Ok(true)
    }
}
