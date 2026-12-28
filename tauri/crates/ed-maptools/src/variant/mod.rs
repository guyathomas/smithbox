//! Model and object variants for the Map and Model editors.
mod bank;
mod colour;
mod fork;
mod lineage;
mod names;
mod object;
mod params;
mod plan;
mod save;
mod shift;
mod sources;
mod swap;
mod tint;

use sb_contract::{HistoryId, Project, Result};
use serde::Deserialize;
use ts_rs::TS;

#[derive(Deserialize, TS)]
#[serde(rename_all = "lowercase")]
enum HostEditor {
    Map,
    Model,
}

#[derive(Deserialize, TS)]
struct HostView {
    editor: HostEditor,
    view: u32,
}
impl HostView {
    fn history(&self, p: &Project) -> Result<HistoryId> {
        let view = self.view;
        match self.editor {
            HostEditor::Map => {
                p.parts.get::<ed_map::session::MapViews>()?.get(view)?;
                Ok(ed_map::session::history(view))
            }
            HostEditor::Model => {
                p.parts.get::<ed_model::model_core::ModelViews>()?.get(view)?;
                Ok(ed_model::model_core::history(view))
            }
        }
    }
}

pub fn register(r: &mut sb_contract::Registry) {
    r.query("map/variant/supported", swap::supported);
    r.query("map/variant/selected", swap::selected);
    r.edit("map/variant/switch", swap::switch);
    r.query("map/variant/family", lineage::family);
    r.task("map/variant/plan", plan::plan);
    r.task("map/variant/create", save::create);
    r.query("map/variant/tints", tint::available);
    r.edit("map/variant/tint", tint::edit);
    r.task("map/variant/sets", shift::sets);
    r.task("map/variant/shift", shift::apply);
}
