//! Run the same global query as the Map Editor, with live unsaved
//! sources and cancellation. No project turn is held while files load.
use super::*;
use sb_contract::AppError;
use sb_maps::{
    meta::MapData,
    query_core::{self, Comparison, MapAccess, Monitor, Query, QueryCategory},
    read::read_options,
};
use sb_project::project_model::ProjectModel;
use sb_settings::Settings;
use session::TaskMaps;

struct Watch<'a> {
    call: &'a ToolCall,
    start: Instant,
}

impl Watch<'_> {
    fn expired(&self) -> bool {
        self.start.elapsed() >= Duration::from_secs(180)
    }
}

impl Monitor for Watch<'_> {
    fn check(&self) -> sb_contract::Result<()> {
        if self.call.is_cancelled() || self.expired() {
            Err(AppError::cancelled())
        } else {
            Ok(())
        }
    }
    fn progress(&self, done: usize, all: usize) {
        self.call.progress(&format!("Searched {done} of {all} maps"), Some(done as f32 / all.max(1) as f32));
    }
}

fn query(c: &ToolCall) -> ToolResult<Query> {
    let category = match c.text("category").trim().to_ascii_lowercase().as_str() {
        "" | "all" => QueryCategory::All,
        "parts" => QueryCategory::Parts,
        "regions" => QueryCategory::Regions,
        "events" => QueryCategory::Events,
        _ => {
            return Err(ToolError::new(format!(
                "Unknown category '{}'. Use all, parts, regions or events.",
                c.text("category")
            )))
        }
    };
    let comparison=match c.text("comparison").trim().to_ascii_lowercase().as_str() {
        "contains"=>Comparison::Contains,
        "equals"=>Comparison::Equals,
        "notequals"=>Comparison::NotEquals,
        "less"=>Comparison::Less,
        "lessorequal"=>Comparison::LessOrEqual,
        "greater"=>Comparison::Greater,
        "greaterorequal"=>Comparison::GreaterOrEqual,
        "between"=>Comparison::Between,
        _=>return Err(ToolError::new(format!("Unknown comparison '{}'. Use contains, equals, notEquals, less, lessOrEqual, greater, greaterOrEqual or between.",c.text("comparison"))))
    };
    Ok(Query {
        map: c.text("map").into(),
        category,
        kind: c.text("type").into(),
        name: c.text("name").into(),
        field: c.text("field").into(),
        value: c.text("value").into(),
        comparison,
        value2: c.text("value2").into(),
        exact: c.flag("exact") == Some(true),
        ignore_dummies: c.flag("ignoreDummies") == Some(true),
    })
}

pub(super) fn query_maps(c: &ToolCall) -> ToolResult<Value> {
    let query = query(c)?;
    let limit = c.limit("limit", 2000);
    let (id, v, instance, model, meta) = c.read(|p| {
        let v = view(p)?;
        Ok((
            p.id,
            v,
            p.parts.get::<MapViews>()?.get(v)?.instance(),
            p.parts.get::<ProjectModel>()?.clone(),
            p.parts.get::<MapData>()?.meta.clone(),
        ))
    })?;
    let ctx = TaskContext::detached(c.host(), Some(id));
    let options = read_options(model.descriptor.project_type, &ctx.shared().get::<Settings>());
    let text = sb_core::app_host::text(ctx.shared());
    let editor = TaskMaps::new(&ctx, Some(v));
    let access = MapAccess { project: &model, names: &*meta, editor: Some(&editor), options: &options, text: &text };
    let sources = query_core::all_sources(&model, Some(&editor));
    let mut results = Vec::new();
    let watch = Watch { call: c, start: Instant::now() };
    let run = query_core::search(&access, &*query.filter(), &sources, limit, &watch, &mut |hit| {
        let alias = (!hit.entry.alias.trim().is_empty()).then_some(hit.entry.alias.as_ref());
        let field = hit.field.as_ref().map(|field| &field.info.path);
        let value = hit.field.as_ref().map(|field| field.shown());
        results.push(json!({"map":hit.map.name,"mapName":alias,"name":hit.entry.name,"category":format!("{:?}",hit.entry.category),"type":hit.entry.type_name,"field":field,"value":value}));
    });
    if watch.expired() {
        return Err(ToolError::new("The map query took too long. Narrow it with 'map', 'type' or 'name'."));
    }
    let run = run.map_err(refused)?;
    c.read_at(id, |p| {
        if p.parts.get::<MapViews>()?.get(v)?.instance() != instance {
            return Err(ToolError::new("The Map Editor view changed during the query."));
        }
        Ok(())
    })?;
    let truncated = (run.truncated || results.len() >= limit).then_some(true);
    Ok(json!({"mapsSearched":sources.len(),"count":results.len(),"truncated":truncated,"results":results}))
}
