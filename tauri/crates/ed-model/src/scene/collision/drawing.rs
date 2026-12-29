//! Upload changed chunks while sculpting. Moving the cursor and turntable
//! never require another upload of a body.
use super::super::overlay::Layer;
use crate::collision::{
    brush::{Hover, Mode},
    create::Kind,
    files::Layer as Detail,
    work::{Pick, Work},
    Session,
};
use sb_collision::{brush::material_color, mesh::CHUNK_TRIANGLES};
use sb_contract::Result;
use sb_io::{Matrix4x4, Vector3};
use sb_render::{debug_primitives::Shape, viewport_host::Stage};
use sb_settings::Settings;

struct Chunk {
    geometry: u32,
    material: u32,
    layer: Layer,
}

#[derive(PartialEq, Eq)]
struct Style {
    color: [u8; 4],
    overlay: Option<u8>,
    create: bool,
}

#[derive(Default)]
pub(super) struct Drawing {
    chunks: Vec<Chunk>,
    style: Option<Style>,
    create: Layer,
    selected: Option<(Pick, Layer)>,
    hovered: Option<(Pick, Layer)>,
    cursor: Sphere,
    vertex: Sphere,
}

fn color(v: sb_settings::Vector3, alpha: u8) -> [u8; 4] {
    [v.x as u8, v.y as u8, v.z as u8, alpha]
}
fn opacity(percent: f32) -> u8 {
    (percent.clamp(0., 100.) * 255. / 100.) as u8
}

#[derive(Default)]
struct Sphere {
    layer: Layer,
    key: Option<([u8; 4], u8)>,
}
impl Sphere {
    fn show(
        &mut self,
        stage: &Stage,
        centre: Vector3,
        radius: f32,
        rgb: sb_settings::Vector3,
        alpha: f32,
    ) -> Result<bool> {
        if radius <= 0. || !radius.is_finite() {
            *self = Self::default();
            return Ok(false);
        }
        let key = (color(rgb, 255), opacity(alpha));
        let changed = self.key != Some(key);
        if changed {
            let mut layer = Layer::default();
            layer.push(stage, Shape::wire_sphere(1., 10, 24), key.0, true)?;
            if key.1 != 0 {
                layer.push(stage, Shape::solid_sphere(1., 10, 24), color(rgb, key.1), true)?
            }
            self.layer = layer;
            self.key = Some(key)
        }
        self.layer.turn(Matrix4x4::from_scale(Vector3::ONE * radius) * Matrix4x4::from_translation(centre));
        Ok(changed)
    }
}

fn face(
    stage: &Stage,
    world: Matrix4x4,
    cache: &mut Option<(Pick, Layer)>,
    work: &Work,
    pick: Option<Pick>,
    color: [u8; 4],
) -> Result<bool> {
    let Some(key) = pick else {
        *cache = None;
        return Ok(false);
    };
    if let Some((_, layer)) = cache.as_mut().filter(|(k, _)| *k == key) {
        layer.turn(world);
        return Ok(false);
    }
    let body = work.body(key)?;
    let Some(face) = body.triangle(key.triangle) else { return Ok(false) };
    *cache = Some((key, Layer::face(stage, world, face.map(|p| p.transform(body.transform())), color)?));
    Ok(true)
}

impl Drawing {
    pub fn draw(&mut self, stage: &Stage, world: Matrix4x4, session: &Session, settings: &Settings) -> Result<()> {
        let display = &session.display;
        let cfg = &settings.map_editor;
        let rgb = match display.layer {
            Detail::High => settings.viewport.Viewport_High_Collision_Color,
            Detail::Low => settings.viewport.Viewport_Collision_Color,
        };
        let overlay = (display.materials && cfg.MapEditor_CollisionEditor_Material_Overlay)
            .then(|| opacity(cfg.MapEditor_CollisionEditor_Material_Overlay_Alpha));
        let style = Style {
            color: color(rgb, 255),
            overlay,
            create: display.create && settings.model_editor.ModelEditor_CollisionTool_Create_Preview,
        };
        let mut uploaded = false;
        if self.style.as_ref() != Some(&style) {
            self.chunks.clear();
            self.create = Layer::default();
            if style.create {
                let faces = session.convex.iter().flat_map(|shape| {
                    let color = if shape.shape == Kind::Box { [255, 165, 0, 115] } else { [0, 191, 255, 115] };
                    shape.triangles.iter().map(move |t| (*t, color))
                });
                self.create = Layer::faces(stage, world, faces)?;
                uploaded = true
            }
            self.style = Some(style);
        }
        self.create.turn(world);
        let layer = session.work.layer(display.layer)?;
        let mut index = 0;
        for b in &layer.bodies {
            let matrix = *b.transform() * world;
            for (chunk, &geometry) in b.geometry_versions().iter().enumerate() {
                let material = if overlay.is_some() { b.material_versions()[chunk] } else { 0 };
                if let Some(old) =
                    self.chunks.get_mut(index).filter(|c| c.geometry == geometry && c.material == material)
                {
                    old.layer.turn(matrix)
                } else {
                    let start = chunk * CHUNK_TRIANGLES;
                    let mut faces = Vec::new();
                    for i in start..(start + CHUNK_TRIANGLES).min(b.triangles().len()) {
                        let Some(triangle) = b.triangle(i) else { continue };
                        faces.push((triangle, color(rgb, 255)));
                        if let Some(alpha) = overlay {
                            let m = b.materials()[i];
                            if display.hidden.contains(&m) {
                                continue;
                            }
                            let [r, g, b] = material_color(m);
                            let [a, c, d] = triangle;
                            let normal = (c - a).cross(d - a);
                            let offset =
                                if normal.length_squared() > 1e-12 { normal.normalize() * 0.01 } else { Vector3::ZERO };
                            faces.push((triangle.map(|v| v + offset), [r, g, b, alpha]))
                        }
                    }
                    let current = Chunk { geometry, material, layer: Layer::faces(stage, matrix, faces)? };
                    if let Some(old) = self.chunks.get_mut(index) {
                        *old = current
                    } else {
                        self.chunks.push(current)
                    }
                    uploaded = true
                }
                index += 1;
            }
        }
        self.chunks.truncate(index);
        let selected = if display.materials { session.selected } else { None };
        uploaded |= face(stage, world, &mut self.selected, &session.work, selected, [255, 203, 48, 168])?;
        if uploaded {
            stage.card.resources.geometry.flush();
        }
        Ok(())
    }

    pub fn cursor(
        &mut self,
        stage: &Stage,
        session: &Session,
        world: Matrix4x4,
        settings: &Settings,
        hover: Option<Hover>,
        drag: Option<Vector3>,
    ) -> Result<()> {
        let cfg = &settings.map_editor;
        let mode = session.display.mode;
        let material = matches!(mode, Mode::Select | Mode::Pick | Mode::Paint);
        let mut uploaded = face(
            stage,
            world,
            &mut self.hovered,
            &session.work,
            hover.filter(|_| material).map(|h| h.pick),
            [105, 218, 255, 166],
        )?;
        let body = hover.and_then(|h| session.work.body(h.pick).ok().map(|b| (b, h.hit.vertex)));
        let centre = drag.or_else(|| hover.map(|h| h.hit.point));
        let radius = match mode {
            Mode::Edit => cfg.MapEditor_CollisionEditor_Brush_Radius.max(0.01),
            Mode::Paint => cfg.MapEditor_CollisionEditor_Paint_Radius,
            _ => 0.,
        };
        if let Some(centre) = centre.filter(|_| cfg.MapEditor_CollisionEditor_Show_Cursor && radius > 0.) {
            uploaded |= self.cursor.show(
                stage,
                centre,
                radius,
                cfg.MapEditor_CollisionEditor_Cursor_Color,
                cfg.MapEditor_CollisionEditor_Cursor_Fill_Alpha,
            )?;
        } else {
            self.cursor = Sphere::default()
        }
        if let Some((body, index)) =
            body.filter(|_| mode == Mode::Edit && cfg.MapEditor_CollisionEditor_Show_Cursor && drag.is_none())
        {
            let position = body.vertices()[index].transform(&(*body.transform() * world));
            uploaded |= self.vertex.show(
                stage,
                position,
                (radius * 0.6).min(0.15),
                cfg.MapEditor_CollisionEditor_Vertex_Color,
                100.,
            )?
        } else {
            self.vertex = Sphere::default()
        }
        if uploaded {
            stage.card.resources.geometry.flush();
        }
        Ok(())
    }
}
