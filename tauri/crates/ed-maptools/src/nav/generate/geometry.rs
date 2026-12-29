//! Geometry sources for generation. Unlike first-person movement, navigation reads every
//! placed collision without filtering its hit type and never substitutes the other layer.
//! Old games additionally need the placement applied before correcting the winding.

use super::{
    super::data::Game,
    sources::{Input, Part},
};
use ed_map::{
    havok_banks::{read_files, HavokFiles},
    session::FileKind,
};
use indexmap::IndexMap;
use sb_collision::{shapes::materials_by_key, world::reader::normalize_name};
use sb_containers::{dcx, read_file_with, Bnd4};
use sb_contract::{AppError, DocId, Result, TaskContext};
use sb_havok::{HavokDocument, HavokProfile};
use sb_hkgeom::{collision, shapes::Shape};
use sb_io::{Matrix4x4, Vector3};
use sb_maps::read::read_options;
use sb_navmesh::nav_nvm;
use sb_project::{locators::models::placed_object_collision, project_model::ProjectModel};
use sb_settings::{settings::HavokCollisionType, Settings};
use std::{collections::HashMap, sync::Arc};

#[derive(Default)]
pub struct Local {
    pub vertices: Vec<Vector3>,
    pub materials: Vec<u32>,
    pub stealth: bool,
    pub barrier: bool,
    pub changed: bool,
}

impl Local {
    pub fn place(&self, transform: &Matrix4x4) -> Vec<Vector3> {
        self.vertices.iter().map(|p| p.transform(transform)).collect()
    }
    pub fn legacy(&self, part: &Part, to_local: &Matrix4x4) -> Vec<Vector3> {
        let mut points = nav_nvm::facing_up(self.place(&part.world));
        for p in &mut points {
            *p = p.transform(to_local)
        }
        points
    }
}

fn enough(count: usize) -> Result<()> {
    if count > 3 << 24 {
        return Err(AppError::invalid("Too many source collision triangles"));
    }
    Ok(())
}

/// CollisionWithMaterials reads the compressed shape itself, without any external children.
fn with_materials(doc: &HavokDocument) -> Result<Local> {
    let graph = &doc.objects;
    let mut geometry = Local::default();
    for body in collision::bodies(graph)? {
        let Some(id) = body.shape else { continue };
        if let Some(Shape::CompressedMesh(mesh)) = Shape::read(graph, id)? {
            let materials = materials_by_key(graph, id, mesh.bits_per_key)?;
            let shift = 32u32.wrapping_sub(mesh.bits_per_key as u32);
            let world = body.transform();
            for triangle in collision::compressed_triangles(&mesh)? {
                geometry.vertices.extend(triangle.vertices.map(|p| p.transform(&world)));
                geometry.materials.push(materials.get(&triangle.key.wrapping_shr(shift)).copied().unwrap_or(u32::MAX));
            }
        } else if let Ok(points) = collision::body_triangles(graph, &body) {
            geometry.vertices.extend(points);
            geometry.materials.resize(geometry.vertices.len() / 3, u32::MAX);
        }
        enough(geometry.vertices.len())?;
    }
    Ok(geometry)
}

fn asset_geometry(doc: &HavokDocument) -> Result<Local> {
    let bodies = collision::bodies(&doc.objects)?;
    let stealth =
        |body: &collision::Body| body.name.as_ref().is_some_and(|n| n.to_ascii_lowercase().contains("stealth"));
    let has_stealth = bodies.iter().any(stealth);
    let vertices = if has_stealth {
        let mut points = Vec::new();
        for body in bodies.iter().filter(|b| !stealth(b)) {
            if let Ok(triangles) = collision::body_triangles(&doc.objects, body) {
                points.extend(triangles);
                enough(points.len())?;
            }
        }
        points
    } else {
        collision::submeshes(&doc.objects).meshes.concat()
    };
    let materials = with_materials(doc)?.materials;
    let barrier = !materials.is_empty() && materials.into_iter().all(|m| m != u32::MAX && m % 100 == 29);
    Ok(Local { vertices, stealth: has_stealth, barrier, ..Default::default() })
}

fn asset(cx: &TaskContext, model: &ProjectModel, name: &str, high: bool) -> Result<Option<Local>> {
    let layer = if high { HavokCollisionType::High } else { HavokCollisionType::Low };
    let Some(file) = placed_object_collision(model, name, layer) else { return Ok(None) };
    let Some(wanted) = file.asset_name.as_deref() else { return Ok(None) };
    if wanted.to_ascii_lowercase().ends_with(if high { "_l" } else { "_h" }) {
        return Ok(None);
    }
    let Some(path) = file.container(model) else { return Ok(None) };
    let Some(bytes) = model.files.fs().try_read(&path)? else { return Ok(None) };
    let game = model.descriptor.project_type;
    let options = read_options(game, &cx.shared().get::<Settings>());
    let (binder, _) = read_file_with::<Bnd4>(&bytes, &options)?;
    let Some(member) =
        binder.files.iter().find(|f| f.name.as_ref().is_some_and(|n| normalize_name(n).eq_ignore_ascii_case(wanted)))
    else {
        return Ok(None);
    };
    let (data, _) = dcx::unwrap_dcx(&member.bytes, &options)?;
    let profile = HavokProfile::from_game(game.folder()).ok_or_else(|| AppError::unsupported("Collision profile"))?;
    let doc = HavokDocument::read(&data, profile, None)?;
    Ok(Some(asset_geometry(&doc)?))
}

#[derive(Default)]
pub struct Geometry {
    pub unplaced: usize,
    collisions: HashMap<(DocId, String), Arc<Local>>,
    assets: HashMap<String, Option<Local>>,
    high: bool,
}

type Names = IndexMap<String, (String, bool)>;

fn member(part: &Part, game: Game, letter: char, names: &Names) -> Option<String> {
    let number = part.info.model.get(1..)?;
    if game == Game::Havok {
        let key = format!("{letter}{}_{number}", part.info.map.get(1..)?).to_ascii_lowercase();
        names.contains_key(&key).then_some(key)
    } else {
        nav_nvm::file_for(&format!("{letter}{number}"), names.keys().map(String::as_str)).map(str::to_owned)
    }
}

impl Geometry {
    pub fn read(cx: &TaskContext, input: &mut Input, game: Game, high: bool, regenerate: bool) -> Result<Self> {
        let mut result = Self { high, ..Default::default() };
        let mut maps = IndexMap::<DocId, Vec<&Part>>::new();
        for part in &input.parts {
            if !part.info.asset && (regenerate || !part.info.blocker || part.blocker_bounds().is_none()) {
                maps.entry(part.doc).or_default().push(part);
            }
        }
        let letter = if high { 'h' } else { 'l' };
        for (map, parts) in maps {
            cx.check()?;
            let names: Names = cx.read(|p| {
                Ok(p.parts
                    .get::<HavokFiles>()?
                    .of(map, FileKind::Collision)
                    .filter_map(|file| {
                        let key = normalize_name(file.name());
                        key.starts_with(letter).then(|| (key, (file.name().to_owned(), file.is_added_or_changed())))
                    })
                    .collect())
            })?;
            let models: IndexMap<String, String> = parts
                .into_iter()
                .filter_map(|part| Some((part.info.model.to_ascii_lowercase(), member(part, game, letter, &names)?)))
                .collect();
            let wanted: Vec<_> = models.values().map(|key| names[key].0.clone()).collect();
            let mut loaded = HashMap::new();
            for (name, doc) in read_files(cx, map, FileKind::Collision, Some(&wanted))? {
                cx.check()?;
                let key = normalize_name(&name);
                let mut geometry = if game == Game::Havok && regenerate {
                    with_materials(&doc)?
                } else {
                    Local { vertices: collision::submeshes(&doc.objects).meshes.concat(), ..Default::default() }
                };
                if geometry.vertices.is_empty() {
                    continue;
                }
                geometry.changed = names[&key].1;
                if game == Game::Ngp && regenerate {
                    input.stamp.seed_files.push((map, name, geometry.changed));
                }
                loaded.insert(key, Arc::new(geometry));
            }
            result.unplaced += names.len().saturating_sub(loaded.len());
            for (model, key) in models {
                if let Some(geometry) = loaded.get(&key) {
                    result.collisions.insert((map, model), geometry.clone());
                }
            }
        }
        Ok(result)
    }

    pub fn get(&mut self, cx: &TaskContext, model: &ProjectModel, part: &Part) -> Result<Option<&Local>> {
        cx.check()?;
        let key = part.info.model.to_ascii_lowercase();
        if !part.info.asset {
            return Ok(self.collisions.get(&(part.doc, key)).map(Arc::as_ref));
        }
        let geometry = self.assets.entry(key).or_insert_with(|| {
            asset(cx, model, &part.info.model, self.high).unwrap_or_else(|e| {
                tracing::warn!("{}: {e}", part.info.model);
                None
            })
        });
        Ok(geometry.as_ref())
    }
}
