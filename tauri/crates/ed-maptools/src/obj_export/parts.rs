use std::collections::HashSet;

use ed_map::entities::Places;
use ed_map::session::{EntityKind, MapSession, MapViews, OpenMap};
use sb_contract::{Project, ProjectType, Result};
use sb_fields::Value;
use sb_io::Matrix4x4;
use sb_project::locators::models::{character, map_asset_name, map_piece, object};
use sb_project::locators::textures::{asset_textures, character_textures, map_textures, object_textures};
use sb_project::locators::{asset_map_id, ResourceDescriptor};
use sb_project::project_model::ProjectModel;
use sb_project::vfs::VfsPath;
use sb_settings::Localization;

/// A part to export.
#[derive(Debug, Clone)]
pub struct Part {
    pub name: String,
    pub model: ModelFile,
    pub world: Matrix4x4,
}

/// Where a model is.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ModelFile {
    pub name: String,
    pub container: VfsPath,
    /// What the game loads its textures from, besides that.
    pub textures: Vec<VfsPath>,
}

/// The parts that are selected, and those below selected maps and folders. `skipped` says of others why they can't be exported.
pub fn selected_parts(project: &Project, view: u32, skipped: &mut Vec<String>) -> Result<Vec<Part>> {
    let session = project.parts.get::<MapSession>()?;
    let model = project.parts.get::<ProjectModel>()?;
    let words = project.shared.get::<Localization>();
    let mut pending: Vec<_> = project.parts.get::<MapViews>()?.get(view)?.objects().to_vec();
    pending.reverse();
    let (mut visited, mut parts) = (HashSet::new(), Vec::new());
    while let Some(object) = pending.pop() {
        if !visited.insert(object) {
            continue;
        }
        let Ok(map) = session.map_of(object) else { continue };
        let Ok(entity) = map.entity(object) else { continue };
        if entity.kind() != EntityKind::Part {
            pending.extend(entity.children().iter().rev());
            continue;
        }
        let places = Places::of(project, map);
        let name = map.name_of(object).into_owned();
        let file = match places.property(object, "ModelName") {
            Some(Value::String(name)) => model_file(model, map, &name),
            _ => Err("MAP_MapExtraction_Skip_Not_Flver"),
        };
        match file {
            Ok(model) => parts.push(Part { name, model, world: places.world_matrix(object)? }),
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
        container: existing(&file).ok_or(NO_FILE)?,
        textures: textures.iter().filter_map(existing).collect(),
    })
}
