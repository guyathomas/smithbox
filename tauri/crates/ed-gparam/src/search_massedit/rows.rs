//! What the lists of both tools have in common, and how they show a match in the view.

use sb_contract::list::{ListContent, ListSelection};
use sb_contract::{AppError, ListRow, Project, Result};
use sb_core::filter::{Candidate, Filter};
use sb_settings::Localization;
use serde::Deserialize;

use super::found::{Found, Match};
use super::query::RowPart;
use super::target::Resolved;
use crate::ui::GparamViews;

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

/// A row about a match, which is selected when the view shows just that.
pub(super) fn list_row(
    project: &Project,
    view: u32,
    found: &Found,
    id: u32,
    row: Option<(Match, String)>,
) -> Result<ListRow> {
    let Some((found_at, text)) = row else { return Ok(ListRow::gone(id)) };
    let selected = is_shown(project, view, found, found_at)?;
    Ok(ListRow { selected, active: selected, ..ListRow::new(id, vec![text]) })
}

/// Whether the view shows a match, and has the value selected if it is one.
fn is_shown(project: &Project, view: u32, found: &Found, found_at: Match) -> Result<bool> {
    let view = project.parts.get::<GparamViews>()?.get(view)?;
    if view.file() != Some(&found.file(found_at).path) {
        return Ok(false);
    }
    let Some(spots) = found.spots(found_at) else { return Ok(true) };
    let shown = view.shown(project)?;
    let Some(doc) = shown.doc else { return Ok(false) };
    let selected = |Resolved { group, field, row }: Resolved| {
        shown.group.is_some_and(|(shown, _)| shown == group)
            && field.is_none_or(|field| shown.field.is_some_and(|(shown, _)| shown == field))
            && row.is_none_or(|row| view.active(&shown) == Some(row))
    };
    Ok(spots.resolve(doc).is_some_and(selected))
}

/// Shows the match of a row that was clicked. The page then has to open the file, unless it is.
pub(super) fn show(project: &mut Project, view: u32, target: Option<Shown>) -> Result<()> {
    let Some(Shown { path, spots }) = target else { return Ok(()) };
    if GparamViews::jump(project, view, path, spots)? {
        return Ok(());
    }
    Err(AppError::refused(project.shared.get::<Localization>().get("GPARAM_SearchTool_Stale_Result")))
}

/// Where to go.
pub(super) struct Shown {
    path: sb_project::vfs::VfsPath,
    spots: Option<super::target::Spots>,
}

impl Shown {
    pub fn new(found: &Found, found_at: Match) -> Self {
        Self { path: found.file(found_at).path.clone(), spots: found.spots(found_at) }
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

pub(super) fn part_name(words: &Localization, part: RowPart) -> String {
    let key = match part {
        RowPart::Value => "GPARAM_SearchTool_Value_Target_Value",
        RowPart::Id => "GPARAM_SearchTool_Value_Target_ID",
        RowPart::TimeOfDay => "GPARAM_SearchTool_Value_Target_Time_Of_Day",
    };
    words.get(key).to_owned()
}

/// A match with what it was found by.
pub(super) fn text(found: &Found, words: &Localization, found_at: Match, part: RowPart, with_file: bool) -> String {
    let label = found.label(found_at, with_file);
    match found.text(found_at, part) {
        None => label,
        Some(value) if part == RowPart::Value => format!("{label}  = {value}"),
        Some(value) => format!("{label}  {} = {value}", part_name(words, part)),
    }
}
