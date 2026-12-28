use super::*;
use ed_preview::edges::{self, Style};
use sb_settings::ViewportSettings;
use sb_viewport::Ray;

#[derive(Clone, PartialEq)]
pub(super) enum Pick {
    Handle(Handle),
    Segment(usize),
    Triangle(u32),
}

#[derive(Clone, PartialEq)]
pub(super) struct Hit {
    pub id: u32,
    pub what: Pick,
    pub distance: f32,
    pub world: Vector3,
}

pub(super) struct Target {
    pub id: u32,
    pub world: Vector3,
    pub handle: Option<Handle>,
}

impl From<Hit> for Target {
    fn from(h: Hit) -> Self {
        let handle = if let Pick::Handle(handle) = h.what { Some(handle) } else { None };
        Self { id: h.id, world: h.world, handle }
    }
}

impl Collision {
    pub(super) fn surface(&self, ray: Ray, wall: bool) -> Option<Hit> {
        let local = ray.transform(&self.inverse);
        let (key, distance) = if wall {
            self.geometry.as_ref()?.ray_cast(local)?
        } else {
            self.surfaces.as_ref()?.iter().filter_map(|g| g.ray_cast(local)).min_by(|a, b| a.1.total_cmp(&b.1))?
        };
        Some(Hit { id: self.id, what: Pick::Triangle(key), distance, world: ray.origin + ray.direction * distance })
    }
}

impl State {
    pub(super) fn hit(&self, ray: Ray, settings: &ViewportSettings) -> Option<Hit> {
        let point = (settings.Viewport_Edge_Point_Size * 1.6).max(0.08);
        let line = (settings.Viewport_Edge_Segment_Radius * 3.).max(0.08);
        let mut handle = None;
        let mut segment = None;
        let mut surface = None;
        let mut depth = f32::INFINITY;
        let mut far = f32::INFINITY;
        for c in self.parts.iter().filter(|c| c.visible) {
            if self.mode != Mode::Select {
                if let Some(hit) = c.surface(ray, self.mode.painting()).filter(|hit| hit.distance < far) {
                    far = hit.distance;
                    surface = Some(hit);
                }
            }
            if self.mode.painting() {
                continue;
            }
            for h in c.handles.iter() {
                let world = h.position.transform(&c.world);
                let radius = if h.kind == HandleKind::Pull { point * 0.8 } else { point };
                if let Some(t) = edge::ray_sphere(ray.origin, ray.direction, world, radius).filter(|&t| t < depth) {
                    depth = t;
                    handle = Some(Hit { id: c.id, what: Pick::Handle(h.clone()), distance: t, world });
                }
            }
            if handle.is_some() || self.mode != Mode::Select {
                continue;
            }
            let Some(file) = &c.file else { continue };
            for (i, e) in file.edges.iter().enumerate().filter(|(_, e)| edge::is_segment(e) && e.v1 != e.v2) {
                let a = e.v1.transform(&c.world);
                let b = e.v2.transform(&c.world);
                if let Some(t) = edge::ray_segment(ray.origin, ray.direction, a, b, line).filter(|&t| t < far) {
                    far = t;
                    segment = Some(Hit {
                        id: c.id,
                        what: Pick::Segment(i),
                        distance: t,
                        world: ray.origin + ray.direction * t,
                    });
                }
            }
        }
        if self.mode == Mode::Select {
            handle.or(segment)
        } else {
            handle.filter(|h| h.distance <= far + 0.05).or(surface)
        }
    }

    pub(super) fn place(&mut self, p: &mut Project, view: u32, target: &Target) -> Result<()> {
        let target_part = self.part(target.id)?;
        if !target_part.current(p)? {
            return Err(stale());
        }
        if self.mode == Mode::AddGrapple {
            self.switch(Some(target.id));
            let c = self.active()?;
            let local = target.world.transform(&c.inverse);
            let (after, index) = edge::add_grapple(&c.editable()?, local, c.up(), None).ok_or_else(invalid)?;
            self.replace(p, view, after, Some(index), "Add grapple")?;
            self.picked = Some((HandleKind::Grapple, PointRef { entry: index, point: 1 }));
            return Ok(());
        }
        let kind = self.mode.segment().ok_or_else(invalid)?;
        let endpoint = target.handle.as_ref().filter(|h| {
            h.end().is_some()
                && h.entry().and_then(|i| target_part.file.as_ref()?.edges.get(i)).is_some_and(|e| e.r#type == kind)
        });
        let Some(drawing) = self.drawing else {
            self.switch(Some(target.id));
            self.drawing = Some(if let Some(h) = endpoint {
                self.select(h.entry());
                Drawing::End(h.points[0])
            } else {
                Drawing::Start(target.world.transform(&self.active()?.inverse))
            });
            self.change();
            return Ok(());
        };
        let c = self.active()?;
        let local = target.world.transform(&c.inverse);
        let (after, index, point, title) = match drawing {
            Drawing::Start(start) => {
                if start.distance(local) < 1e-4 {
                    return Ok(());
                }
                let (after, index) = edge::add_chain(&c.editable()?, kind, start, local, None).ok_or_else(invalid)?;
                (after, index, 2, "Add EDGE chain")
            }
            Drawing::End(point) => {
                let end = edge::find(&c.handles, HandleKind::Vertex, point)
                    .filter(|h| h.end().is_some())
                    .ok_or_else(stale)?;
                let file = c.content()?;
                let tail = end.end() == Some(edge::ChainEnd::Tail);
                if let Some(other) = endpoint.filter(|_| target.id == c.id) {
                    let joined = if tail { edge::join(file, end, other) } else { edge::join(file, other, end) };
                    if let Some((after, index)) = joined {
                        self.replace(p, view, after, Some(index), "Join EDGE chains")?;
                        self.drawing = None;
                        return Ok(());
                    }
                }
                let Some((after, index)) = edge::extend(file, end, local) else { return Ok(()) };
                (after, index, if tail { 2 } else { 1 }, "Extend EDGE chain")
            }
        };
        self.replace(p, view, after, Some(index), title)?;
        self.drawing = Some(Drawing::End(PointRef { entry: index, point }));
        Ok(())
    }

    fn draw_from(&self) -> Option<Vector3> {
        let c = self.active().ok()?;
        let local = match self.drawing? {
            Drawing::Start(v) => v,
            Drawing::End(point) => edge::find(&c.handles, HandleKind::Vertex, point)?.position,
        };
        Some(local.transform(&c.world))
    }

    pub(super) fn redraw(&self, p: &Project, view: u32) {
        let mut overlay = scene::Overlay::default();
        let _ = scene::highlight_edge(p, view, self.active.unwrap_or_default(), self.selected);
        let settings = p.shared.get::<Settings>();
        let style = Style::from(&settings.viewport);
        if let (Some(file), Ok(c)) = (&self.preview, self.active()) {
            for marker in edges::markers(file, self.selected).into_iter().filter(|m| m.selected) {
                let (pieces, local) = style.pieces(marker, false);
                overlay.markers.extend(pieces.into_iter().map(|marker| (marker, local * c.world)));
            }
        }
        if let Some(hit) = &self.hover {
            if let Ok(c) = self.part(hit.id) {
                match &hit.what {
                    Pick::Triangle(key) => {
                        if let Some(face) = c.geometry.as_ref().and_then(|g| g.triangle(*key)) {
                            let world = face.map(|v| v.transform(&c.world));
                            if self.mode.painting() {
                                overlay.triangles.push((world, [235, 204, 95, 105]));
                                for i in 0..3 {
                                    overlay.front_lines.push((world[i], world[(i + 1) % 3], [253, 222, 92, 255]));
                                }
                            }
                        }
                    }
                    what => {
                        if let Some(file) = &c.file {
                            for marker in edges::markers(file, None).into_iter().filter(|m| match what {
                                Pick::Segment(index) => m.entry == *index && m.kind == edges::Kind::Segment,
                                Pick::Handle(h) => {
                                    h.entry() == Some(m.entry)
                                        && match h.kind {
                                            HandleKind::Pull => m.kind == edges::Kind::Pull,
                                            HandleKind::Grapple => m.kind == edges::Kind::Point,
                                            HandleKind::Vertex => m.a == h.position || m.b == h.position,
                                        }
                                }
                                _ => false,
                            }) {
                                let (pieces, local) = style.pieces(marker, true);
                                overlay.markers.extend(pieces.into_iter().map(|marker| (marker, local * c.world)));
                            }
                        }
                    }
                }
            }
            if let Some(start) = self.draw_from() {
                overlay.front_lines.push((start, hit.world, [255, 223, 87, 255]));
            }
            if self.mode == Mode::AddGrapple || self.mode.segment().is_some() {
                let r = settings.viewport.Viewport_Edge_Point_Size.max(0.05);
                for axis in [Vector3::UNIT_X, Vector3::UNIT_Y, Vector3::UNIT_Z] {
                    overlay.front_lines.push((hit.world - axis * r, hit.world + axis * r, [255, 223, 87, 255]));
                }
            }
        }
        let color = match self.mode {
            Mode::Wall => [210, 74, 75, 175],
            Mode::NoJump => [143, 90, 231, 180],
            _ => [77, 163, 245, 155],
        };
        overlay.triangles.extend(self.stroke.faces.iter().map(|face| (*face, color)));
        let _ = scene::set_overlay(p, view, TOOL, overlay);
    }
}

#[derive(Serialize, TS)]
pub(super) struct Hover {
    part: String,
    model: String,
    key: Option<u32>,
    entry: Option<usize>,
    wall: Option<String>,
    no_jump: bool,
    position: [f32; 3],
}

pub(super) fn hover(p: &Project, view: u32) -> Result<Option<Hover>> {
    let Some(hook) = existing(p, view) else { return Ok(None) };
    let s = hook.state.lock();
    let Some(hit) = &s.hover else { return Ok(None) };
    let c = s.part(hit.id)?;
    let (key, entry) = match &hit.what {
        Pick::Triangle(key) => (Some(*key), None),
        Pick::Segment(i) => (None, Some(*i)),
        Pick::Handle(h) => (None, h.entry()),
    };
    let pending = s.stroke.marks(c);
    let triangles = pending.map(|m| &m.triangles).or_else(|| c.wall.as_ref().map(|w| &w.triangles));
    let blocked = pending.map(|m| &m.no_jump).or_else(|| c.no_jump.as_ref().map(|w| &w.shape_keys));
    let wall = key
        .and_then(|k| triangles?.iter().find(|t| t.shape_key == k))
        .map(|t| format!("{:?} ({})", t.cell.r#type, t.cell.collision_id));
    let no_jump = key.is_some_and(|k| blocked.is_some_and(|keys| keys.contains(&k)));
    Ok(Some(Hover {
        part: c.name.clone(),
        model: c.model.clone(),
        key,
        entry,
        wall,
        no_jump,
        position: edit::xyz(hit.world),
    }))
}
