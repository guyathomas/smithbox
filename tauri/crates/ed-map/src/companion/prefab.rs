//! AEP prefab models place a second map's parts under one transform.

use crate::entities::Transform;
use sb_containers::{read_file_with, ReadOptions};
use sb_contract::{ProjectType, Result};
use sb_io::Matrix4x4;
use sb_msb::db_nt;
use sb_project::project_model::{FileKind, ProjectModel};
use std::collections::HashSet;

#[derive(Debug, Clone, PartialEq)]
pub struct Member {
    pub name: String,
    pub model: String,
    /// Relative to the placing prefab part.
    pub world: Matrix4x4,
}

pub fn is_prefab(name: &str) -> bool {
    name.get(..3).is_some_and(|s| s.eq_ignore_ascii_case("aep"))
}

/// Read on a worker thread. Cache results for the duration of the build so a saved prefab is
/// picked up the next time, including one that was unavailable in a previous build.
pub fn members(project: &ProjectModel, name: &str, options: &ReadOptions) -> Result<Vec<Member>> {
    if !matches!(project.descriptor.project_type, ProjectType::DB_NT | ProjectType::DB) || !is_prefab(name) {
        return Ok(Vec::new());
    }
    let file = format!("{name}_000");
    let maps = project.locator.list(FileKind::Maps);
    let Some(entry) = maps.iter().find(|e| e.name.eq_ignore_ascii_case(&file)) else {
        return Ok(Vec::new());
    };
    let Some(bytes) = project.files.fs().try_read(&entry.path)? else {
        return Ok(Vec::new());
    };
    let (map, _) = read_file_with::<db_nt::MapFile>(&bytes, options)?;
    Ok(placed(map))
}

fn placed(map: db_nt::MapFile) -> Vec<Member> {
    map.parts
        .entries
        .into_iter()
        .filter_map(|part| {
            let model = part.model_name.filter(|s| !s.is_empty())?;
            let mut transform = Transform::new(part.position, part.rotation * std::f32::consts::PI / 180.);
            transform.scale = part.scale;
            Some(Member { name: part.name, model, world: transform.matrix() })
        })
        .collect()
}

pub fn member_models(members: &[Member]) -> impl Iterator<Item = &str> {
    let mut seen = HashSet::new();
    members.iter().filter_map(move |m| seen.insert(m.model.to_ascii_lowercase()).then_some(m.model.as_str()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use sb_io::Vector3;
    use sb_msb::Entry;

    #[test]
    fn member_transforms_are_local_and_duplicate_models_share_one_load() {
        assert!(is_prefab("AeP120_345"));
        assert!(!is_prefab("AEG120_345"));
        let mut map = db_nt::MapFile::default();
        for model in ["AEG120_345", "", "aeg120_345", "AEG120_346"] {
            let mut part = db_nt::parts::Part::new_of(0);
            part.model_name = Some(model.to_owned());
            part.position = Vector3::new(1., 2., 3.);
            part.scale = Vector3::splat(2.);
            part.rotation = Vector3::new(0., 90., 0.);
            map.parts.entries.push(part);
        }
        let items = placed(map);
        assert_eq!(items.len(), 3);
        assert_eq!(member_models(&items).collect::<Vec<_>>(), ["AEG120_345", "AEG120_346"]);
        let v = Vector3::UNIT_X.transform(&items[0].world);
        assert!((v - Vector3::new(1., 2., 1.)).length() < 0.0001);
    }
}
