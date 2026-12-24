use sb_contract::Registry;
use sb_project::project_model::ProjectModel;
use serde::Deserialize;
use ts_rs::TS;

use super::generator::{can_generate, generate};

#[derive(Debug, Deserialize, TS)]
struct GenerateBreakData {
    /// The names of maps, open or not. Null for all maps of the project.
    maps: Option<Vec<String>>,
}

pub fn register(r: &mut Registry) {
    r.query("map/break-data/available", |project, (): ()| {
        Ok(can_generate(project.parts.get::<ProjectModel>()?.descriptor.project_type))
    });
    r.task("map/break-data/generate", |cx, args: GenerateBreakData| generate(&cx, args.maps.as_deref()));
}
