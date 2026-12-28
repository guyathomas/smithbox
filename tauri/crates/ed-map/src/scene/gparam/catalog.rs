//! Default area selection for the GPARAM preview. In particular the prefix of
//! an overworld GPARAM does not need to be the prefix of an actual tile.
use sb_contract::{Project, Result};
use sb_maps::read::maps;
use sb_project::project_model::ProjectModel;

use crate::scene::lighting::Parameters;

pub fn list(project: &Project) -> Result<Vec<(String, String)>> {
    let model = project.parts.get::<ProjectModel>()?;
    if !model.descriptor.enable_map_editor {
        return Ok(Vec::new());
    }
    let mut maps: Vec<_> = maps(model).into_iter().map(|m| (m.name, m.alias)).collect();
    maps.sort_by_cached_key(|(name, _)| name.to_ascii_lowercase());
    maps.dedup_by(|a, b| a.0.eq_ignore_ascii_case(&b.0));
    Ok(maps)
}

/// Prefer the base map, then a matching block at the base variant, then any
/// variant in the same area. Only use regulation and overworld aliases when
/// the area has no matching MSB of its own.
pub fn for_file(file: &str, maps: &[(String, String)], params: &Parameters) -> Option<String> {
    let area = file.get(..6)?.to_ascii_lowercase();
    if !area.starts_with('m') {
        return None;
    }
    let base = format!("{area}_00_00");
    let names = || maps.iter().map(|(name, _)| name.as_str());
    let prefix = format!("{area}_");
    let direct = || names().filter(|name| name.get(..prefix.len()).is_some_and(|s| s.eq_ignore_ascii_case(&prefix)));
    let in_area = || names().filter(|name| params.area(name).as_ref() == Some(&area));
    names()
        .find(|name| name.eq_ignore_ascii_case(&base))
        .or_else(|| direct().find(|name| name.ends_with("_00")))
        .or_else(|| direct().next())
        .or_else(|| in_area().find(|name| name.ends_with("_00")))
        .or_else(|| in_area().next())
        .map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn block_precedence_and_overworld_mapping() {
        let p = Parameters::default();
        let list = ["m10_00_00_01", "M10_00_00_00", "m10_00_01_03", "m10_00_02_00", "m60_34_35_01", "m60_45_47_00"]
            .map(|name| (name.to_string(), String::new()));
        let selected = |name: &str, ids: &[(String, String)]| for_file(name, ids, &p);
        assert_eq!(selected("m10_00_0001", &list).as_deref(), Some("M10_00_00_00"));
        assert_eq!(selected("M10_00_0100", &list[2..]).as_deref(), Some("m10_00_02_00"));
        assert_eq!(selected("M10_00", &list[2..3]).as_deref(), Some("m10_00_01_03"));
        assert_eq!(selected("m60_00_0000", &list).as_deref(), Some("m60_45_47_00"));
        assert_eq!(selected("m60_00_0000", &list[..5]).as_deref(), Some("m60_34_35_01"));
        assert!(selected("m10", &list).is_none());
        assert!(selected("shared", &list).is_none());
        assert!(selected("m19_00_0000", &list).is_none());
    }
}
