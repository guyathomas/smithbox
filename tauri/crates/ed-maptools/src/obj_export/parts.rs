use std::collections::{HashMap, HashSet};

use ed_map::entities::Places;
use ed_map::scene::{object_models, ObjectModel};
use ed_map::session::{EntityKind, MapSession, MapViews, OpenMap};
use sb_contract::{Project, ProjectType, Result};
use sb_fields::Value;
use sb_io::Matrix4x4;
use sb_project::locators::models::{character, map_asset_name, map_piece, object};
use sb_project::locators::textures::{asset_textures, character_textures, map_textures, object_textures};
use sb_project::locators::{asset_map_id, ResourceDescriptor};
use sb_project::project_model::ProjectModel;
use sb_project::vfs::VfsPath;
use sb_render::resources::Container;
use sb_settings::Localization;

/// A part to export.
pub struct Part {
    pub displayed: Option<ObjectModel>,
    pub name: String,
    pub model: ModelFile,
    pub world: Matrix4x4,
}

/// Where a model is.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ModelFile {
    pub name: String,
    pub container: Container,
    pub entry: Option<String>,
    /// What the game loads its textures from, besides that.
    pub textures: Vec<VfsPath>,
}

/// The parts that are selected, and those below selected maps and folders. `skipped` says of others why they can't be exported.
pub fn selected_parts(project: &Project, view: u32, skipped: &mut Vec<String>) -> Result<Vec<Part>> {
    let session = project.parts.get::<MapSession>()?;
    let model = project.parts.get::<ProjectModel>()?;
    let words = project.shared.get::<Localization>();
    let selected = project.parts.get::<MapViews>()?.get(view)?.objects();
    let mut pending: Vec<_> = selected.iter().rev().copied().collect();
    let mut order = Vec::new();
    let mut visited = HashSet::new();
    while let Some(id) = pending.pop() {
        if visited.insert(id) {
            let entity = session.entity(id)?;
            order.push(id);
            pending.extend(entity.children().iter().rev());
        }
    }
    // Hidden, loading and closed viewports can still export directly from game files.
    let mut displayed: HashMap<_, _> = if order.is_empty() {
        HashMap::new()
    } else {
        match object_models(project, view, &order) {
            Ok(models) => {
                models.into_iter().filter(|m| m.model.is_some() && m.source.is_some()).map(|m| (m.object, m)).collect()
            }
            Err(error) if error.code == sb_contract::ErrorCode::NotFound => HashMap::new(),
            Err(error) => return Err(error),
        }
    };
    pending.extend(selected.iter().rev());
    let (mut visited, mut parts) = (HashSet::new(), Vec::new());
    while let Some(object) = pending.pop() {
        if !visited.insert(object) {
            continue;
        }
        let Ok(map) = session.map_of(object) else { continue };
        let Ok(entity) = map.entity(object) else { continue };
        let held = displayed.remove(&object);
        if held.is_none() && entity.kind() != EntityKind::Part {
            pending.extend(entity.children().iter().rev());
            continue;
        }
        let places = Places::of(project, map);
        let name = map.name_of(object).into_owned();
        let file = match places.property(object, "ModelName") {
            Some(Value::String(name)) => model_file(model, map, &name),
            _ => Err("MAP_MapExtraction_Skip_Not_Flver"),
        };
        if let Some(held) = held {
            let source = held.source.as_ref().unwrap();
            let model = ModelFile {
                name: source.name.clone(),
                container: source.container.clone(),
                entry: Some(source.entry.clone()),
                textures: file.map(|f| f.textures).unwrap_or_default(),
            };
            parts.push(Part { name: held.name.clone(), model, world: held.world, displayed: Some(held) });
            continue;
        }
        match file {
            Ok(model) => parts.push(Part { name, model, world: places.world_matrix(object)?, displayed: None }),
            Err(reason) => skipped.push(format!("{name}: {}", words.get(reason))),
        }
    }
    Ok(parts)
}

/// The file of a part's model, by its name in the map (`MapResourceHandler`), or the text that says why there is none.
fn model_file(project: &ProjectModel, map: &OpenMap, model: &str) -> std::result::Result<ModelFile, &'static str> {
    const NO_FILE: &str = "MAPOBJ_Skip_No_File";
    let id = model.to_ascii_lowercase();
    let (file, textures) = if id.starts_with('m') {
        let folder = asset_map_id(project, map.name()).ok_or(NO_FILE)?;
        let name = map_asset_name(project, &folder, model).ok_or(NO_FILE)?;
        (map_piece(project, &folder, &name), map_textures(project, &folder))
    } else if id.starts_with('c') {
        (character(project, &id), vec![character_textures(project, &id)])
    } else if id.starts_with('o') {
        (object(project, &id), vec![object_textures(&id)])
    } else if id.starts_with("aeg") {
        (object(project, &id), vec![asset_textures(&id)])
    } else {
        return Err("MAP_MapExtraction_Skip_Not_Flver");
    };
    if project.profile.project_type == ProjectType::DES {
        return Err("MAP_MapExtraction_Skip_Flver0");
    }
    let existing = |file: &ResourceDescriptor| file.container(project).filter(|path| project.files.fs().exists(path));
    Ok(ModelFile {
        name: file.name(),
        container: existing(&file).ok_or(NO_FILE)?.into(),
        entry: None,
        textures: textures.iter().filter_map(existing).collect(),
    })
}
