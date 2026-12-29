//! Discover previewable models from the live project, keeping the VFS stem distinct from an
//! entity's model name. The browser can use either name when searching.
use sb_contract::{Project, Registry, Result, TaskContext};
use sb_core::filter::{Candidate, Filter};
use sb_project::locators::asset_map_id;
use sb_project::project_model::{AliasType, FileKind, ProjectModel};
use sb_render::preview::ModelPreviewKind;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use ts_rs::TS;

use crate::composition::model_choices;

#[derive(Debug, Deserialize, TS)]
pub struct Browse {
    pub kind: ModelPreviewKind,
    pub map: Option<String>,
    pub filter: String,
    pub exact: bool,
}

#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ModelChoice {
    /// File stem, for a thumbnail, editor or transfer.
    pub id: String,
    /// Model name for an entity inside an MSB.
    pub model_name: String,
    pub alias: String,
    pub tags: Vec<String>,
    /// Shared map folder, when a map uses another map's models.
    pub asset_map_id: Option<String>,
}

#[derive(Debug, Serialize, TS)]
struct ModelMap {
    map: String,
    alias: String,
}

impl ModelChoice {
    fn matches(&self, filter: &Filter, exact: bool) -> bool {
        let extra = std::iter::once(self.model_name.as_str())
            .chain(self.tags.iter().filter(|_| !exact).map(String::as_str))
            .collect::<Vec<_>>()
            .join(" ");
        let entry = Candidate::new(&self.id).alias(&self.alias).secondary(&extra).split_text().split_alias();
        filter.matches(&entry)
    }
}

pub fn models(model: &ProjectModel, args: &Browse) -> Vec<ModelChoice> {
    let mut folder = None;
    let list = match args.kind {
        ModelPreviewKind::Character => model_choices::characters(model),
        ModelPreviewKind::Asset => model_choices::assets(model),
        ModelPreviewKind::MapPiece => {
            let Some(map) = &args.map else { return Vec::new() };
            folder = asset_map_id(model, map);
            model_choices::map_pieces(model, map)
        }
    };
    let filter = Filter::parse(&args.filter, args.exact);
    list.into_iter()
        .map(|item| ModelChoice {
            id: item.id,
            alias: item.alias,
            tags: item.tags,
            model_name: item.model_name,
            asset_map_id: folder.clone(),
        })
        .filter(|item| filter.is_empty() || item.matches(&filter, args.exact))
        .collect()
}

fn maps(project: &Project, (): ()) -> Result<Vec<ModelMap>> {
    let model = project.parts.get::<ProjectModel>()?;
    let mut seen = HashSet::new();
    let names = model.locator.list(FileKind::Maps);
    let mut maps: Vec<_> = names
        .iter()
        .filter(|entry| seen.insert(entry.name.to_ascii_lowercase()))
        .map(|entry| {
            let alias = model
                .aliases
                .find(AliasType::MapNames, &entry.name)
                .map(|alias| alias.name.clone())
                .unwrap_or_default();
            ModelMap { map: entry.name.clone(), alias }
        })
        .collect();
    maps.sort_by(|a, b| a.map.cmp(&b.map));
    Ok(maps)
}

pub fn register(r: &mut Registry) {
    r.query("preview/browser/maps", maps);
    r.task("preview/browser/models", |cx: TaskContext, args: Browse| {
        let model = cx.read(|project| Ok(project.parts.get::<ProjectModel>()?.clone()))?;
        Ok(models(&model, &args))
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bindings() {
        sb_contract::bindings::assert_bindings("ed-preview/browser", register);
    }

    #[test]
    fn both_map_piece_names_and_aliases_are_searchable() {
        let item = ModelChoice {
            id: "m10_00_00_00_000100".into(),
            model_name: "m000100".into(),
            alias: "Storm Gate".into(),
            tags: vec!["castle".into()],
            asset_map_id: Some("m10_00_00_00".into()),
        };
        assert!(item.matches(&Filter::parse("m000100", true), true));
        assert!(item.matches(&Filter::parse("m10_00+gate", false), false));
        assert!(item.matches(&Filter::parse("castle|tower", false), false));
        assert!(!item.matches(&Filter::parse("gate+!storm", false), false));
    }
}
