//! Which fields the search of a view leaves.

use std::collections::HashMap;

use sb_contract::{Part, Project, Result};

use super::fields::Fields;
use super::provider::Object;
use crate::edit_core::ParamViews;
use crate::search_engine::{FieldSearch, SearchField};

/// The searches for the fields of stay params, by view. Those of rows are in [`ParamViews`], one for each param.
#[derive(Default)]
pub struct StaySearches(pub HashMap<u32, String>);

impl Part for StaySearches {}

/// Whether each column passes the search and isn't hidden.
pub struct Found {
    pub shown: Vec<bool>,
    /// How many pass the search, hidden or not.
    pub count: usize,
    /// Why the search doesn't work. Then every field is shown.
    pub error: Option<String>,
}

impl Found {
    pub fn all(fields: &Fields) -> Self {
        Self::of(fields, None, |_| true)
    }

    fn of(fields: &Fields, error: Option<String>, passes: impl Fn(usize) -> bool) -> Self {
        let passed: Vec<_> = (0..fields.columns.len()).map(passes).collect();
        let count = passed.iter().filter(|passed| **passed).count();
        let shown =
            passed.into_iter().enumerate().map(|(column, passed)| passed && !fields.is_hidden(column)).collect();
        Self { shown, count, error }
    }
}

pub fn text_of(project: &Project, view: u32, object: &Object) -> Result<String> {
    Ok(match object {
        Object::Row(..) => project.parts.get::<ParamViews>()?.get(view)?.field_search().to_owned(),
        Object::Stay(_) => {
            let searches = project.parts.get::<StaySearches>().ok();
            searches.and_then(|searches| searches.0.get(&view)).cloned().unwrap_or_default()
        }
    })
}

pub fn run(project: &Project, view: u32, fields: &Fields, id: u32, object: &Object) -> Result<Found> {
    let text = text_of(project, view, object)?;
    if text.trim().is_empty() {
        return Ok(Found::all(fields));
    }
    if let Object::Stay(_) = object {
        let text = text.to_lowercase();
        return Ok(Found::of(fields, None, |column| fields.field(column).internal_name.to_lowercase().contains(&text)));
    }
    Ok(match FieldSearch::parse(&text, true).run(project, view, id) {
        Ok(found) => {
            let found: std::collections::HashSet<_> = found
                .into_iter()
                .filter_map(|field| match field {
                    SearchField::Column(column) => Some(column.field_index()),
                    _ => None,
                })
                .collect();
            Found::of(fields, None, |column| found.contains(&fields.columns[column].field_index()))
        }
        Err(error) => Found::of(fields, Some(error.message), |_| true),
    })
}
