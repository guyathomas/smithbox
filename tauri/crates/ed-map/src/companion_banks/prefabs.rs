use std::sync::Arc;

use sb_contract::{ProjectType, Result};
use sb_io::Matrix4x4;
use sb_maps::read::{entries, find_map, read_map, read_options};
use sb_project::project_model::ProjectModel;
use sb_settings::Settings;

use super::navigation::{model, vector};
use crate::entities::{from_euler, Transform};

/// A part of a map that The Duskbloods places as if it was one asset.
#[derive(Debug, Clone, PartialEq)]
pub struct PrefabMember {
    pub name: String,
    pub model: String,
    /// Where it is in the asset.
    pub place: Matrix4x4,
}

/// Whether an asset is made of others, by its model.
pub fn is_prefab_model(model: &str) -> bool {
    model.get(..3).is_some_and(|start| start.eq_ignore_ascii_case("AEP"))
}

/// What an asset is made of: the parts of the first version of its map (`PrefabAssetBank`), which is `aep100_001_000` for
/// `AEP100_001`. Empty for other assets, and for one without a map. Whoever draws it keeps the result until that map is
/// saved.
pub fn prefab_members(project: &ProjectModel, settings: &Settings, asset: &str) -> Result<Arc<[PrefabMember]>> {
    let game = project.descriptor.project_type;
    if !matches!(game, ProjectType::DB | ProjectType::DB_NT) || !is_prefab_model(asset) {
        return Ok(Arc::default());
    }
    let Some(map) = find_map(project, &format!("{}_000", asset.to_ascii_lowercase())) else {
        return Ok(Arc::default());
    };
    let file = read_map(project, &map, &read_options(game, settings))?;
    let member = |part| {
        let model = model(part);
        let radians = |degrees: sb_io::Vector3| degrees * (std::f32::consts::PI / 180.0);
        let place = Transform {
            position: vector(part, "Position")?,
            rotation: from_euler(radians(vector(part, "Rotation")?)),
            scale: vector(part, "Scale")?,
        };
        (!model.is_empty()).then(|| PrefabMember { name: part.name().to_owned(), model, place: place.matrix() })
    };
    Ok(entries(file.parts()).filter_map(member).collect())
}
