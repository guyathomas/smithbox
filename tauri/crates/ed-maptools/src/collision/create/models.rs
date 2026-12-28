//! A flat summary per selected part travels to the UI. Models shared by several
//! placements are decoded once. Selection and transforms are checked together.
use super::{stale, Catalog, CreateTarget, Drafts, Stamp};
use ed_map::{
    entities::{Places, Role},
    session::{EntityKind, MapViews, OpenMap},
};
use sb_collision::flver::{self, ModelMesh};
use sb_contract::{AppError, DocId, Project, ProjectType, Result, TaskContext};
use sb_hkgeom::builders::materials;
use sb_io::{Matrix4x4, Vector3};
use sb_project::{
    locators::{asset_map_id, models},
    project_model::{containers_game, read_options, ProjectModel},
    vfs::VfsPath,
};
use sb_settings::Settings;
use serde::Serialize;
use std::{collections::HashMap, sync::Arc};
use ts_rs::TS;

#[derive(Serialize, TS, Clone, PartialEq)]
pub struct Source {
    pub object: u32,
    name: String,
    model: String,
    piece: bool,
}

pub fn selected(p: &Project, map: &OpenMap) -> Result<Vec<Source>> {
    let view = p.parts.get::<MapViews>()?.get(map.view())?;
    let mut sources = Vec::new();
    // Explicitly follow MSB order. The user can pick the same parts in any order.
    for &object in map.objects() {
        if !view.is_selected(object) {
            continue;
        }
        let entry = map.entity(object)?;
        if entry.kind() != EntityKind::Part {
            continue;
        }
        let Some(role @ (Role::MapPiece | Role::Asset | Role::DummyAsset)) = entry.role() else {
            continue;
        };
        let Some(model) = map.value(object, "ModelName")?.as_str().filter(|n| !n.is_empty()).map(str::to_owned) else {
            continue;
        };
        sources.push(Source { object, name: map.name_of(object).into_owned(), model, piece: role == Role::MapPiece });
    }
    Ok(sources)
}

pub struct Model {
    pub source: Source,
    pub scale: Vector3,
    pub world: Matrix4x4,
    pub meshes: Arc<Vec<ModelMesh>>,
    warning: Option<String>,
}

pub struct Sources {
    pub token: u32,
    pub stamp: Stamp,
    pub map: DocId,
    pub parts: Vec<Model>,
}

impl Sources {
    pub fn anchor(&self) -> Result<(usize, &Model)> {
        self.parts
            .iter()
            .enumerate()
            .find(|(_, part)| !part.meshes.is_empty())
            .ok_or_else(|| AppError::invalid("No readable FLVER in the selection"))
    }

    pub fn verify(&self, p: &Project, target: CreateTarget) -> Result<()> {
        if self.map != target.map || self.stamp.view != target.view {
            return Err(stale());
        }
        self.stamp.verify(p)?;
        let now = selected(p, target.open(p)?)?;
        if !now.iter().eq(self.parts.iter().map(|s| &s.source)) {
            return Err(stale());
        }
        Ok(())
    }
}

#[derive(Serialize, TS)]
pub struct SourceMeshes {
    source: Source,
    meshes: Vec<SourceMesh>,
    warning: Option<String>,
}

#[derive(Serialize, TS)]
struct SourceMesh {
    material: String,
    id: Option<u32>,
    triangles: usize,
}

fn read(project: &ProjectModel, settings: &Settings, map: &str, s: &Source) -> Result<Arc<Vec<ModelMesh>>> {
    let game = project.descriptor.project_type;
    let missing = || AppError::not_found(format!("Cannot find a FLVER for {}", s.model));
    let (file, name) = if s.piece {
        let asset = asset_map_id(project, map).ok_or_else(missing)?;
        let name = models::map_asset_name(project, &asset, &s.model).ok_or_else(missing)?;
        (models::map_piece(project, &asset, &name), name)
    } else {
        (models::object(project, &s.model), s.model.clone())
    };
    let file = file.container(project).ok_or_else(missing)?;
    let options = read_options(containers_game(game)?, settings);
    let read = |path: &str| {
        let path = VfsPath::new(path).map_err(|e| sb_io::Error::invalid_data(e.message))?;
        project
            .files
            .fs()
            .try_read(&path)
            .map(|data| data.map(|b| b.to_vec()))
            .map_err(|e| sb_io::Error::invalid_data(e.message))
    };
    let normal = !matches!(game, ProjectType::NR | ProjectType::DS1 | ProjectType::DS1R);
    let meshes =
        flver::read(read, file.as_str(), &name, normal, &options)?.filter(|m| !m.is_empty()).ok_or_else(missing)?;
    Ok(Arc::new(meshes))
}

pub fn load(cx: TaskContext, target: CreateTarget) -> Result<Catalog> {
    let (project, mut sources, map) = cx.read(|p| {
        let stamp = Stamp::read(p, target.view)?;
        let map = target.open(p)?;
        let places = Places::of(p, map);
        let mut parts = Vec::new();
        for source in selected(p, map)? {
            let world = places.world_matrix(source.object)?;
            let scale = places.local_transform(source.object)?.scale;
            parts.push(Model { source, world, scale, meshes: Default::default(), warning: None });
        }
        Ok((
            p.parts.get::<ProjectModel>()?.clone(),
            Sources { stamp, map: map.id(), parts, token: 0 },
            map.name().to_owned(),
        ))
    })?;
    let settings = cx.shared().get::<Settings>();
    let mut entries = HashMap::new();
    let mut rows = vec![];
    for part in &mut sources.parts {
        cx.check()?;
        let key = (part.source.piece, part.source.model.to_ascii_lowercase());
        let entry = entries.entry(key).or_insert_with(|| read(&project, &settings, &map, &part.source));
        match entry {
            Ok(meshes) => part.meshes = meshes.clone(),
            Err(e) => part.warning = Some(e.message.clone()),
        }
        rows.push(SourceMeshes {
            source: part.source.clone(),
            warning: part.warning.clone(),
            meshes: part
                .meshes
                .iter()
                .map(|m| SourceMesh {
                    material: m.material.clone(),
                    id: materials::parse(&m.material),
                    triangles: m.corners.len() / 3,
                })
                .collect(),
        });
    }
    cx.edit(|p| {
        sources.verify(p, target)?;
        let token = p.new_id();
        sources.token = token;
        let drafts = p.parts.get_or_default::<Drafts>();
        drafts.models.insert(target.view, Arc::new(sources));
        Ok(Catalog { token, rows })
    })
}
