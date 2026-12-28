//! Compact summaries only. Mesh vertices and material arrays stay with the session.
use super::{
    brush::Pick,
    data::{self, Work},
    display::{self, Display},
    material_color, session, View,
};
use ed_map::{
    havok_banks::{HavokFiles, Layer},
    session::{MapSession, MapViews},
};
use sb_contract::{Project, ProjectType, Result};
use sb_project::project_model::ProjectModel;
use serde::Serialize;
use std::collections::BTreeMap;
use ts_rs::TS;

#[derive(Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Page {
    version: u32,
    stale: bool,
    unavailable: Option<String>,
    hkp: bool,
    loose: bool,
    layers: Vec<Layer>,
    visible: Vec<Layer>,
    maps: Vec<Map>,
    display: Display,
    cutter: super::subtract::Cutter,
    pending: Vec<Pending>,
    selected: Option<Face>,
    materials: Vec<Surface>,
    warnings: Vec<String>,
    loaded: usize,
}

#[derive(Serialize, TS)]
pub struct Map {
    id: u32,
    name: String,
    selected: bool,
    layers: Vec<Layer>,
}

#[derive(Serialize, TS)]
pub struct Pending {
    map: u32,
    name: String,
    object: Option<u32>,
    vertices: usize,
    geometry: bool,
    repainted: usize,
    bodies: usize,
}

#[derive(Serialize, TS)]
pub struct Surface {
    material: u32,
    color: [u8; 3],
    count: usize,
}

#[derive(Serialize, TS, Clone, PartialEq)]
pub struct Face {
    pub object: u32,
    pub part: String,
    pub map: u32,
    pub file: String,
    pub layer: Layer,
    pub body: usize,
    pub triangle: usize,
    pub key: u32,
    pub vertex: usize,
    pub material: u32,
    pub original: u32,
    pub position: [f32; 3],
    pub corners: [[f32; 3]; 3],
    pub channels: Vec<u32>,
}

impl Face {
    pub fn new(work: &Work, pick: Pick) -> Option<Self> {
        let p = work.pieces.get(pick.piece)?;
        let file = work.files.get(p.file)?;
        let b = file.bodies.get(pick.body)?;
        let triangle = pick.hit.triangle;
        Some(Self {
            object: p.object,
            part: p.name.clone(),
            map: file.map.0,
            file: file.name.clone(),
            layer: file.layer,
            body: pick.body,
            triangle,
            key: *b.keys().get(triangle)?,
            vertex: pick.hit.vertex,
            material: *b.materials().get(triangle)?,
            original: *b.original_materials().get(triangle)?,
            position: super::xyz(pick.hit.point),
            corners: display::triangle(work, pick)?.map(super::xyz),
            channels: b.material_counts().keys().copied().collect(),
        })
    }
}

pub fn supported_layers(game: ProjectType) -> Vec<Layer> {
    let mut layers = vec![Layer::Low, Layer::High];
    if matches!(game, ProjectType::ER | ProjectType::NR | ProjectType::AC6 | ProjectType::DB_NT) {
        layers.push(Layer::FallProtection);
    }
    layers
}

pub fn page(project: &Project, args: View) -> Result<Page> {
    let view = args.view;
    let game = project.parts.get::<ProjectModel>()?.descriptor.project_type;
    let current = project.parts.get::<MapViews>()?.get(view)?;
    let bank = project.parts.get::<HavokFiles>()?;
    let unavailable = data::check(project).err().map(|e| e.message);
    let active = session(project, view);
    let layers = supported_layers(game);
    let maps = project
        .parts
        .get::<MapSession>()?
        .maps()
        .iter()
        .filter(|m| m.view() == view)
        .map(|m| Map {
            id: m.id().0,
            name: m.name().to_owned(),
            selected: current.map() == Some(m.name()),
            layers: layers.iter().copied().filter(|l| bank.has_layer(m.id(), *l)).collect(),
        })
        .collect();
    let mut page = Page {
        version: active.map_or(0, |s| s.version),
        stale: active.is_some_and(|s| s.work.stamp.verify(project).is_err() || s.work.visibility_changed(project)),
        unavailable,
        hkp: data::hkp(game),
        loose: matches!(game, ProjectType::DS1 | ProjectType::DES),
        layers,
        visible: ed_map::havok_banks::visible_layers(project)?,
        maps,
        display: active.map(|s| s.display.clone()).unwrap_or_default(),
        cutter: active.map(|s| s.cutter.clone()).unwrap_or_default(),
        pending: vec![],
        selected: None,
        materials: vec![],
        warnings: vec![],
        loaded: 0,
    };
    let Some(s) = active else { return Ok(page) };
    let work = &s.work;
    page.selected = s.selected.and_then(|p| Face::new(work, p));
    page.warnings.clone_from(&work.warnings);
    page.loaded = work.files.len();
    let mut counts = BTreeMap::<u32, usize>::new();
    for (i, file) in work.files.iter().enumerate() {
        if file.dirty() {
            page.pending.push(Pending {
                map: file.map.0,
                name: file.name.clone(),
                object: work.pieces.iter().find(|p| p.file == i).map(|p| p.object),
                vertices: file
                    .bodies
                    .iter()
                    .filter(|b| b.is_geometry_edited())
                    .map(|b| b.vertices().iter().zip(b.original_vertices()).filter(|(now, old)| now != old).count())
                    .sum(),
                geometry: file.bodies.iter().any(|b| b.is_geometry_edited()),
                repainted: file.bodies.iter().map(|b| b.repainted_count()).sum(),
                bodies: file.bodies.iter().filter(|b| b.is_edited()).count(),
            });
        }
        if file.layer == page.display.layer && work.pieces.iter().any(|p| p.file == i && p.visible) {
            for body in &file.bodies {
                for (&material, &count) in body.material_counts() {
                    *counts.entry(material).or_default() += count;
                }
            }
        }
    }
    page.materials = counts
        .into_iter()
        .map(|(material, count)| Surface { material, color: material_color(material), count })
        .collect();
    Ok(page)
}
