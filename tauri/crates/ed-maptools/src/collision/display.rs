//! A body is divided into independently replaceable previews. Sculpting only
//! reuploads the chunks touching moved vertices. Repainting leaves the
//! geometry-only previews intact.
use super::{
    brush::{Mode, Pick},
    data::Work,
    material_color,
};
use ed_map::{
    havok_banks::Layer,
    scene::{self, Overlay},
};
use sb_collision::mesh::CHUNK_TRIANGLES;
use sb_contract::{AppError, Project, Result};
use sb_io::{Matrix4x4, Vector3};
use sb_settings::Settings;
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};
use ts_rs::TS;

pub const CURSOR: &str = "collision/cursor";
pub const FOCUS: &str = "collision/focus";

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, TS)]
pub enum Tab {
    Edit,
    Material,
    Create,
    Subtract,
    Merge,
    Cleanup,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
pub struct Display {
    pub tab: Tab,
    pub layer: Layer,
    pub mode: Mode,
    pub overlay: bool,
    pub opacity: f32,
    pub hidden: Vec<u32>,
}

impl Default for Display {
    fn default() -> Self {
        Self { tab: Tab::Edit, layer: Layer::Low, mode: Mode::Off, overlay: false, opacity: 55., hidden: vec![] }
    }
}

impl Display {
    pub fn validate(&self) -> Result<()> {
        let allowed = match self.mode {
            Mode::Off => true,
            Mode::Edit => self.tab == Tab::Edit,
            Mode::Pick | Mode::Select | Mode::Paint => self.tab == Tab::Material,
            Mode::Subtract => self.tab == Tab::Subtract,
        };
        if !allowed || !(0.0..=100.).contains(&self.opacity) {
            return Err(AppError::invalid("Invalid collision display options"));
        }
        Ok(())
    }
    pub fn show_material(&self) -> bool {
        self.tab == Tab::Material && self.overlay && self.opacity > 0.
    }
}

#[derive(Clone, Copy, Hash, PartialEq, Eq)]
struct Chunk {
    object: u32,
    layer: Layer,
    body: usize,
    chunk: usize,
    material: bool,
}

impl Chunk {
    fn key(self) -> String {
        format!("collision/{}/{}/{}/{}/{}", self.object, self.layer.letter(), self.body, self.chunk, self.material)
    }
}

#[derive(Clone, PartialEq)]
enum Fill {
    Geometry([u8; 4]),
    Material { alpha: u8, hidden: Arc<HashSet<u32>> },
}

#[derive(PartialEq)]
struct Stamp {
    source: usize,
    world: Matrix4x4,
    geometry: u32,
    painted: u32,
    fill: Fill,
}

#[derive(Default)]
pub struct Preview {
    chunks: HashMap<Chunk, Stamp>,
    masked: HashSet<(u32, Layer)>,
}

pub fn set(project: &Project, view: u32, key: &str, overlay: Overlay) -> Result<()> {
    if scene::stage(project, view).is_ok() {
        scene::set_overlay(project, view, key, overlay)?;
    }
    Ok(())
}

pub fn color(settings: &Settings, layer: Layer) -> [u8; 4] {
    let cfg = &settings.viewport;
    let v = match layer {
        Layer::Low => cfg.Viewport_Collision_Color,
        Layer::High => cfg.Viewport_High_Collision_Color,
        Layer::FallProtection => cfg.Viewport_FallProtection_Collision_Color,
    };
    [v.x as u8, v.y as u8, v.z as u8, 255]
}

impl Preview {
    pub fn clear(&mut self, project: &Project, view: u32) {
        for (chunk, _) in self.chunks.drain() {
            let _ = set(project, view, &chunk.key(), Overlay::default());
        }
        for layer in Layer::ALL {
            let ids: Vec<_> = self.masked.iter().filter_map(|&(id, l)| (l == layer).then_some(id)).collect();
            if !ids.is_empty() {
                let _ = scene::set_layer_visible(project, view, &ids, layer, true);
            }
        }
        self.masked.clear();
        for key in [CURSOR, FOCUS, super::subtract::BOX] {
            let _ = set(project, view, key, Overlay::default());
        }
    }

    pub fn draw(&mut self, project: &Project, work: &Work, display: &Display) -> Result<()> {
        let view = work.stamp.view;
        if scene::stage(project, view).is_err() {
            return Ok(());
        }
        let settings = project.shared.get::<Settings>();
        let hidden = Arc::new(display.hidden.iter().copied().collect());
        let painted = Fill::Material { alpha: (255. * (display.opacity / 100.)) as u8, hidden };
        let visible = |layer| work.stamp.layers.contains(&layer);
        let masked: HashSet<_> = work
            .pieces
            .iter()
            .filter_map(|p| {
                let file = &work.files[p.file];
                (p.visible && visible(file.layer) && file.bodies.iter().any(|b| b.is_geometry_edited()))
                    .then_some((p.object, file.layer))
            })
            .collect();
        let mut used = HashSet::new();
        for p in &work.pieces {
            let file = &work.files[p.file];
            if !p.visible || !visible(file.layer) {
                continue;
            }
            let base = masked.contains(&(p.object, file.layer));
            let overlay = display.show_material() && file.layer == display.layer;
            if !base && !overlay {
                continue;
            }
            for (body, b) in file.bodies.iter().enumerate() {
                let world = *b.transform() * p.world;
                for (chunk, &geometry) in b.geometry_versions().iter().enumerate() {
                    for material in [false, true] {
                        if (material && !overlay) || (!material && !base) {
                            continue;
                        }
                        let id = Chunk { object: p.object, layer: file.layer, body, chunk, material };
                        used.insert(id);
                        let fill =
                            if material { painted.clone() } else { Fill::Geometry(color(&settings, file.layer)) };
                        let stamp = Stamp {
                            source: Arc::as_ptr(&file.source) as usize,
                            world,
                            geometry,
                            painted: if material { b.material_versions()[chunk] } else { 0 },
                            fill,
                        };
                        if self.chunks.get(&id) == Some(&stamp) {
                            continue;
                        }
                        let start = chunk * CHUNK_TRIANGLES;
                        let mut drawing = Overlay::default();
                        for i in start..(start + CHUNK_TRIANGLES).min(b.triangles().len()) {
                            let color = match &stamp.fill {
                                Fill::Geometry(c) => *c,
                                Fill::Material { alpha, hidden } => {
                                    let m = b.materials()[i];
                                    if hidden.contains(&m) {
                                        continue;
                                    }
                                    let [r, g, b] = material_color(m);
                                    [r, g, b, *alpha]
                                }
                            };
                            if let Some(points) = b.triangle(i) {
                                drawing.triangles.push((points.map(|v| v.transform(&world)), color));
                            }
                        }
                        scene::set_overlay(project, view, &id.key(), drawing)?;
                        self.chunks.insert(id, stamp);
                    }
                }
            }
        }
        for layer in Layer::ALL {
            let ids = |&(id, l): &(u32, Layer)| (layer == l).then_some(id);
            let show: Vec<_> = self.masked.difference(&masked).filter_map(ids).collect();
            let hide: Vec<_> = masked.difference(&self.masked).filter_map(ids).collect();
            if !show.is_empty() {
                scene::set_layer_visible(project, view, &show, layer, true)?;
            }
            if !hide.is_empty() {
                scene::set_layer_visible(project, view, &hide, layer, false)?;
            }
        }
        self.masked = masked;
        self.chunks.retain(|key, _| {
            if used.contains(key) {
                return true;
            }
            let _ = scene::set_overlay(project, view, &key.key(), Overlay::default());
            false
        });
        Ok(())
    }
}

pub fn outline(drawing: &mut Overlay, points: [Vector3; 3], color: [u8; 4]) {
    for i in 0..3 {
        drawing.front_lines.push((points[i], points[(i + 1) % 3], color));
    }
}

pub fn triangle(work: &Work, pick: Pick) -> Option<[Vector3; 3]> {
    let piece = work.pieces.get(pick.piece)?;
    let body = work.files.get(piece.file)?.bodies.get(pick.body)?;
    let world = *body.transform() * piece.world;
    Some(body.triangle(pick.hit.triangle)?.map(|v| v.transform(&world)))
}

pub fn focus(project: &Project, work: &Work, pick: Option<Pick>) -> Result<()> {
    let mut drawing = Overlay::default();
    if let Some(points) = pick.and_then(|p| triangle(work, p)) {
        outline(&mut drawing, points, [255, 210, 0, 255]);
        drawing.triangles.push((points, [255, 210, 0, 94]));
    }
    set(project, work.stamp.view, FOCUS, drawing)
}
