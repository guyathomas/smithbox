//! Resolve the same fields as the Map Editor before opening any models.
use super::Options;
use crate::entities::{own_transform, rows};
use crate::scene::groups::field;
use ed_param::bank::ParamBanks;
use sb_contract::{Project, ProjectType};
use sb_fields::{Object, Value};
use sb_io::Matrix4x4;
use sb_project::locators::{textures, ResourceDescriptor};
use sb_settings::{RenderFilter, Settings};

pub fn model(part: &dyn Object) -> Option<String> {
    let Value::String(name) = field(part, "ModelName")? else {
        return None;
    };
    (!name.is_empty()).then_some(name)
}
pub fn world(part: &dyn Object) -> Matrix4x4 {
    // The editable map gives a zero-sized object a visible marker.
    // This scene draws the same geometry at the size the file specifies.
    let mut transform = own_transform(part);
    if let Some(Value::Vector3(scale)) = field(part, "Scale") {
        transform.scale = scale;
    }
    transform.matrix()
}
pub(super) fn integer(part: &dyn Object, names: &[&str]) -> i32 {
    names.iter().find_map(|name| field(part, name)?.as_integer()?.try_into().ok()).unwrap_or(-1)
}

/// CutsceneCast.Masks uses 32 flags from the actor's specific NPC row,
/// regardless of whether another actor happens to use the same model.
pub fn npc_masks(project: &Project, npc: i32) -> Option<Vec<bool>> {
    if npc <= 0 || !project.shared.get::<Settings>().viewport.Viewport_Enable_Model_Masks {
        return None;
    }
    let doc = project.parts.get::<ParamBanks>().ok()?.primary.get("NpcParam")?;
    let index = doc.rows_with_id(npc).next()?;
    let mask = |i| {
        let column = doc.param().column(&format!("modelDispMask{i}"))?;
        let value = doc.param().value(index, column).ok()?;
        let field = rows::to_field_value(value);
        Some(match field {
            Value::Bool(b) => b,
            _ => field.as_integer()? != 0,
        })
    };
    Some((0..32).map(|i| mask(i).unwrap_or_default()).collect())
}

pub(super) fn filter(game: ProjectType, kind: &str, tree: bool, flags: Options) -> Option<RenderFilter> {
    match kind {
        "MapPiece" => Some(RenderFilter::MapPiece),
        "Enemy" if flags.characters => Some(RenderFilter::Character),
        "Asset" | "Object" if flags.assets && !tree => Some(RenderFilter::Object),
        "Asset" | "Object" if flags.assets && matches!(game, ProjectType::ER | ProjectType::NR) => {
            Some(RenderFilter::SpeedTree)
        }
        _ => None,
    }
}

pub(super) fn common_textures(game: ProjectType) -> Vec<ResourceDescriptor> {
    use ProjectType::*;
    let mut files = vec![];
    if matches!(game, ER | AC6 | NR | DB_NT | DB) {
        files.push(textures::common_textures("common_body"));
    }
    if matches!(game, AC6 | ER | SDT | DS3 | BB | NR | DB_NT | DB) {
        files.push(textures::system_textures());
    }
    files
}

pub(in crate::scene) fn shadows(part: &dyn Object, enabled: bool) -> (bool, bool) {
    if !enabled {
        return (true, true);
    }
    flags(|name| match field(part, name)? {
        Value::Bool(b) => Some(b),
        value => value.as_integer().map(|n| n != 0),
    })
}
fn flags(get: impl Fn(&str) -> Option<bool>) -> (bool, bool) {
    let overridden =
        |flag, value, fallback| get(flag).map(|on| if on { get(value).unwrap_or(fallback) } else { fallback });
    let cast = overridden("OverrideDirLightShadowSrc", "IsDirLightShadowSrc", true)
        .or_else(|| get("IsShadowSrc"))
        .or_else(|| get("ShadowSource"))
        .unwrap_or(true);
    let only = overridden("OverrideShadowOnly", "IsShadowOnly", false).or_else(|| get("IsShadowOnly")).unwrap_or(false);
    let receive = overridden("OverrideShadowDest", "IsShadowDest", true)
        .or_else(|| get("IsShadowDest"))
        .or_else(|| get("ShadowDest"))
        .unwrap_or(true);
    (cast || only, receive)
}

/// A Duskbloods prefab can refer to other prefab maps. Resolve each
/// referenced map at most once per load, even for cyclic references.
pub(super) fn collect_textures(
    project: &sb_project::project_model::ProjectModel,
    assets: Vec<String>,
    settings: &Settings,
    out: &mut std::collections::HashSet<ResourceDescriptor>,
) {
    use crate::companion::prefab;
    let options = sb_maps::read::read_options(project.descriptor.project_type, settings);
    let mut seen = std::collections::HashSet::new();
    let mut pending = assets;
    while let Some(model) = pending.pop() {
        if !seen.insert(model.to_ascii_lowercase()) {
            continue;
        }
        if prefab::is_prefab(&model) {
            match prefab::members(project, &model, &options) {
                Ok(members) => pending.extend(prefab::member_models(&members).map(str::to_owned)),
                Err(e) => tracing::debug!("Prefab {model}: {e}"),
            }
        } else if model.get(..3).is_some_and(|s| s.eq_ignore_ascii_case("aeg")) {
            out.insert(textures::asset_textures(&model));
        } else if model.starts_with('c') {
            out.insert(textures::character_textures(project, &model));
        } else if model.starts_with('o') {
            out.insert(textures::object_textures(&model));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_disabled_override_restores_the_default_instead_of_the_legacy_value() {
        let check = |values: &[(&str, bool)]| flags(|key| values.iter().find(|(k, _)| *k == key).map(|x| x.1));
        assert_eq!(check(&[]), (true, true));
        assert_eq!(check(&[("IsShadowSrc", false), ("ShadowDest", false)]), (false, false));
        assert_eq!(check(&[("OverrideShadowDest", false), ("IsShadowDest", false)]), (true, true));
        assert_eq!(
            check(&[("OverrideDirLightShadowSrc", true), ("IsDirLightShadowSrc", false), ("IsShadowOnly", true)]),
            (true, true)
        );
    }
    #[test]
    fn loader_filters_are_separate_and_leave_out_placeholder_parts() {
        let flags = Options { assets: true, characters: true, reload: false };
        assert_eq!(filter(ProjectType::SDT, "Asset", true, flags), None);
        assert_eq!(filter(ProjectType::ER, "Asset", true, flags), Some(RenderFilter::SpeedTree));
        assert_eq!(filter(ProjectType::ER, "DummyEnemy", false, flags), None);
        assert_eq!(filter(ProjectType::ER, "Enemy", false, Default::default()), None);
        assert_eq!(filter(ProjectType::DS3, "MapPiece", false, Default::default()), Some(RenderFilter::MapPiece));
    }
}
