//! Values that stand for something no param has: the same number in other params means the same
//! (`VirtualParamReferenceHelper`).

use sb_contract::{Decoration, Project, Result};
use serde::Deserialize;
use serde_json::json;
use ts_rs::TS;

use super::decorate::Field;
use crate::edit_core::{navigate, ParamViews};

/// One entry for each field, of any param, that has such values too.
pub fn entries(of: &Field) -> Vec<Decoration> {
    let Some(name) = &of.field.virtual_ref else { return Vec::new() };
    let mut entries = Vec::new();
    for doc in of.rows.banks.primary.docs() {
        let (Some(meta), Some(def)) = (of.rows.meta(doc), doc.param().applied_paramdef()) else { continue };
        let fields = def.fields.iter().zip(&meta.fields).filter(|(_, meta)| meta.virtual_ref.as_ref() == Some(name));
        entries.extend(fields.map(|(field, _)| Decoration::Action {
            label:
                of.words.format("PARAM_FieldDecorator_VirtParamRef_Search_Action", &[&doc.name, &field.internal_name]),
            tip: None,
            command: "param/references/search".to_owned(),
            args: json!({ "param": doc.name, "field": field.internal_name, "value": of.value.to_string() }),
        }));
    }
    entries
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "SearchValue")]
pub struct Search {
    /// The name of the param.
    pub param: String,
    pub field: String,
    pub value: String,
}

/// Shows the rows of a param whose field has the value, in the active view.
pub fn search(project: &mut Project, args: Search) -> Result<()> {
    navigate(project, &["select", "-1", &args.param])?;
    let view = project.parts.get::<ParamViews>()?.active();
    // A space ends the name of a field in a search
    let field = args.field.replace(' ', "\\s");
    ParamViews::update(project, view, |view| view.set_row_search(format!("prop {field} ^{}$", args.value)))
}
