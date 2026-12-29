//! Local search reads the live maps in this view. Global search also reads the files which are not open.
use super::mass;

use ed_map::session::{MapViews, TaskMaps};
use sb_contract::{Registry, Result, TaskContext};
use sb_maps::meta::MapData;
use sb_maps::query_core::{self, all_sources, open_sources, MapAccess, Query, QueryMatch};
use sb_maps::read::read_options;
use sb_project::project_model::ProjectModel;
use sb_settings::Settings;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

pub fn register(r: &mut Registry) {
    mass::register(r);
    r.task("map/query/find", |cx, request: Find| find(&cx, request));
}

#[derive(Debug, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Find {
    pub view: u32,
    pub global: bool,
    #[serde(default)]
    pub selected_map: bool,
    pub query: Query,
    /// Zero returns all matches.
    pub limit: u32,
}

#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Hit {
    pub map: String,
    pub category: String,
    pub type_name: String,
    pub name: String,
    pub object: Option<u32>,
    pub path: Option<String>,
    pub value: Option<String>,
    pub label: String,
}

impl From<QueryMatch> for Hit {
    fn from(found: QueryMatch) -> Self {
        Hit {
            map: found.map.name.clone(),
            category: format!("{:?}", found.entry.category),
            type_name: found.entry.type_name.to_owned(),
            name: found.entry.name,
            object: found.entry.id,
            path: found.field.as_ref().map(|field| field.info.path.clone()),
            value: found.field.map(|field| field.text()),
            label: found.label,
        }
    }
}

#[derive(Debug, Serialize, TS)]
pub struct Matches {
    pub hits: Vec<Hit>,
    pub truncated: bool,
    pub failed: Vec<String>,
}

/// Release the project lock before touching the file system or walking more than one map.
pub fn with_maps<T>(cx: &TaskContext, view: u32, run: impl FnOnce(&MapAccess, &TaskMaps) -> Result<T>) -> Result<T> {
    let (model, meta) = cx.read(|project| {
        project.parts.get::<MapViews>()?.get(view)?;
        Ok((project.parts.get::<ProjectModel>()?.clone(), project.parts.get::<MapData>()?.meta.clone()))
    })?;
    let options = read_options(model.descriptor.project_type, &cx.shared().get::<Settings>());
    let text = sb_core::app_host::text(cx.shared());
    let editor = TaskMaps::new(cx, Some(view));
    let access = MapAccess { project: &model, names: &*meta, editor: Some(&editor), options: &options, text: &text };
    run(&access, &editor)
}

pub fn find(cx: &TaskContext, request: Find) -> Result<Matches> {
    with_maps(cx, request.view, |access, editor| {
        let mut sources = if request.global { all_sources(access.project, Some(editor)) } else { open_sources(editor) };
        if request.selected_map && !request.global {
            let name = cx.read(|p| {
                p.parts
                    .get::<MapViews>()?
                    .get(request.view)?
                    .map()
                    .map(str::to_owned)
                    .ok_or_else(|| sb_contract::AppError::invalid("Select a map"))
            })?;
            sources.retain(|source| source.map.name == name);
        }
        let mut hits = Vec::new();
        let summary =
            query_core::search(access, &*request.query.filter(), &sources, request.limit as usize, cx, &mut |found| {
                hits.push(Hit::from(found))
            })?;
        let failed = summary.failed.into_iter().map(|f| format!("{}: {}", f.map, f.error)).collect();
        Ok(Matches { hits, failed, truncated: summary.truncated })
    })
}
