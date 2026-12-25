//! What the lists of both tools have in common, and how they show a match in the view.

use sb_contract::list::{ListContent, ListSelection};
use sb_contract::{ListRow, Project, Result};
use sb_core::filter::{Candidate, Filter};
use serde::Deserialize;

use super::found::{Found, Match};
use super::refused;
use crate::model_core::{ModelBank, ModelViews};
use crate::ui_lists::{go_to, is_root_selected, Target};

/// Of all rows of a list, those that a text for the search box finds.
pub(super) fn matching(
    count: usize,
    search: &str,
    exact: bool,
    text: impl Fn(usize) -> String,
) -> impl Iterator<Item = u32> {
    let filter = (!search.is_empty()).then(|| Filter::parse(search, exact));
    let is_match = move |row: &usize| filter.as_ref().is_none_or(|filter| filter.matches(&Candidate::new(&text(*row))));
    (0..count).filter(is_match).map(|row| row as u32)
}

pub(super) fn content(rows: impl Iterator<Item = u32>) -> ListContent {
    ListContent { rows: rows.collect(), docs: Vec::new() }
}

/// A row about a match, which is selected when the view shows just that. The second cell is the alias of the file.
pub(super) fn list_row(
    project: &Project,
    view: u32,
    found: &Found,
    id: u32,
    row: Option<(&Match, String)>,
) -> Result<ListRow> {
    let Some((found_at, text)) = row else { return Ok(ListRow::gone(id)) };
    let selected = is_shown(project, view, found, found_at)?;
    let cells = vec![text, found.model(found_at).alias.clone()];
    Ok(ListRow { selected, active: selected, ..ListRow::new(id, cells) })
}

/// Whether the view shows a match, and has the object selected if it is one.
fn is_shown(project: &Project, view: u32, found: &Found, found_at: &Match) -> Result<bool> {
    let shown = project.parts.get::<ModelViews>()?.get(view)?;
    let doc = shown.model().and_then(|model| project.parts.get::<ModelBank>().ok()?.doc(model));
    let Some(doc) = doc else { return Ok(false) };
    let model = found.model(found_at);
    if doc.container != model.container || !doc.name.eq_ignore_ascii_case(&model.name) {
        return Ok(false);
    }
    Ok(match (found_at.kind.and_then(super::Kind::object_kind), found_at.now(doc)) {
        (None, _) => found_at.kind.is_none() || is_root_selected(project, view)?,
        (Some(_), object) => object.is_some_and(|object| shown.selection() == [object]),
    })
}

/// Shows the match of a row that was clicked. The page then has to load the model, unless it is shown.
pub(super) fn show(project: &mut Project, view: u32, target: Option<Shown>) -> Result<()> {
    let Some(Shown { file, name, target }) = target else { return Ok(()) };
    let stale = refused(project, "MODEL_SearchTool_Stale_Result");
    go_to(project, view, (file, &name), target).map_err(|_| stale)
}

/// Where to go.
pub(super) struct Shown {
    file: u32,
    name: String,
    target: Option<Target>,
}

impl Shown {
    pub fn new(found: &Found, found_at: &Match) -> Self {
        let model = found.model(found_at);
        let target = found_at.kind.map(|kind| match kind.object_kind() {
            Some(kind) => Target::Object { kind, index: found_at.index, id: found_at.id },
            None => Target::Root,
        });
        Self { file: model.container, name: model.name.clone(), target }
    }
}

pub(super) fn clicked(selection: &ListSelection) -> Option<usize> {
    selection.active.or(selection.ids.first().copied()).map(|row| row as usize)
}

/// Which rows of a list to show.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub(super) struct Search {
    /// With the syntax of every search box.
    pub search: String,
    pub exact: bool,
}
