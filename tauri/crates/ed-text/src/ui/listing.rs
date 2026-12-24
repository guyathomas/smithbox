//! The list of entries (`TextEntryList.cs`): which ones it shows, and `text/view-entries`.

use std::sync::Arc;

use sb_contract::list::{ListContent, ListSelection};
use sb_contract::{AppError, ListRow, ListSource, Project, Result, VanillaStatus};
use sb_core::filter::{Candidate, Filter};
use sb_settings::Settings;
use serde_json::Value as Json;

use super::views::{TextSearched, TextView, TextViews};
use super::OfView;
use crate::text_core::{is_compared, FmgDiff, FmgDoc, TextBanks};

/// Which entries of its FMG a view lists. All that works on "the selected entries" asks it, so that nothing happens to what
/// the user can't see.
pub(super) struct Listing {
    shows: Shows,
    with_null: bool,
    /// `None` when there is nothing to compare with, or the user doesn't want to.
    diff: Option<Arc<FmgDiff>>,
    is_compared: bool,
}

enum Shows {
    Matches(Filter),
    /// The search `unique`: those that the game doesn't have.
    Unique,
    /// The search `deleted`: the entries of the game that the project doesn't have any more.
    Deleted,
}

impl Listing {
    pub fn of(project: &Project, view: &TextView) -> Result<Self> {
        let search = view.search(TextSearched::Entries);
        let shows = match search.text.trim().to_ascii_lowercase().as_str() {
            "unique" => Shows::Unique,
            "deleted" => Shows::Deleted,
            _ => Shows::Matches(view.filter(TextSearched::Entries)),
        };
        let banks = project.parts.get::<TextBanks>()?;
        let is_compared = is_compared(project);
        let diff = view.fmg(project)?.filter(|_| is_compared).and_then(|fmg| banks.diff(fmg.id));
        let settings = project.shared.get::<Settings>();
        let with_null = settings.text_editor.TextEditor_Text_Entry_List_Display_Null_Entries;
        Ok(Self { shows, with_null, diff, is_compared })
    }

    /// Whether it has entries of the game instead of those of the project.
    pub fn is_deleted(&self) -> bool {
        matches!(self.shows, Shows::Deleted)
    }

    /// Those of the game's, in their order there.
    pub fn deleted(&self) -> &[u32] {
        self.diff.as_ref().map_or(&[], |diff| &diff.deleted)
    }

    pub fn status(&self, entry: u32) -> VanillaStatus {
        match &self.diff {
            Some(diff) if diff.added.contains(&entry) => VanillaStatus::Added,
            Some(diff) if diff.modified.contains(&entry) => VanillaStatus::Modified,
            Some(_) => VanillaStatus::Unchanged,
            None if self.is_compared => VanillaStatus::NoVanilla,
            None => VanillaStatus::None,
        }
    }

    pub fn has(&self, fmg: &FmgDoc, index: usize) -> bool {
        let (entry, uid) = (&fmg.entries()[index], fmg.uids()[index]);
        if entry.text.is_none() && !self.with_null {
            return false;
        }
        match &self.shows {
            Shows::Matches(filter) if filter.is_empty() => true,
            Shows::Matches(filter) => {
                let (id, status) = (entry.id.to_string(), || self.status(uid));
                let text = entry.text.as_deref().unwrap_or_default();
                filter.matches(&Candidate::new(&id).alias(text).status(&status))
            }
            Shows::Unique => self.status(uid) == VanillaStatus::Added,
            Shows::Deleted => false,
        }
    }

    /// The listed ones of these entries, in the order of the list.
    pub fn listed<'a>(&'a self, fmg: &'a FmgDoc) -> impl Iterator<Item = u32> + 'a {
        (0..fmg.uids().len()).filter(|index| self.has(fmg, *index)).map(|index| fmg.uids()[index])
    }
}

/// `text/view-entries`, with `{ view }`. Cells: the ID, the text as the settings want it, and for a modified entry the text of
/// the game. With the search `deleted` the
/// rows are entries of the game.
pub(super) struct EntryList;

fn view_of(args: &Json) -> Result<u32> {
    let args: OfView = serde_json::from_value(args.clone()).map_err(|error| AppError::invalid(error.to_string()))?;
    Ok(args.view)
}

impl ListSource for EntryList {
    fn build(&self, project: &Project, args: &Json) -> Result<ListContent> {
        let view = project.parts.get::<TextViews>()?.get(view_of(args)?)?;
        let Some(fmg) = view.fmg(project)? else { return Ok(ListContent::default()) };
        let listing = Listing::of(project, view)?;
        let rows = match listing.is_deleted() {
            true => listing.deleted().to_vec(),
            false => listing.listed(fmg).collect(),
        };
        Ok(ListContent { rows, docs: vec![fmg.id] })
    }

    fn rows(&self, project: &Project, args: &Json, ids: &[u32]) -> Result<Vec<ListRow>> {
        let view = project.parts.get::<TextViews>()?.get(view_of(args)?)?;
        let (listing, banks) = (Listing::of(project, view)?, project.parts.get::<TextBanks>()?);
        let settings = project.shared.get::<Settings>();
        let active = view.active(project)?;
        let row = |id: &u32| {
            let Some((fmg, index)) = banks.find(*id) else { return ListRow::gone(*id) };
            let entry = &fmg.entries()[index];
            let text = shown_text(
                entry.text.as_deref(),
                settings.text_editor.TextEditor_Text_Entry_List_Truncate_Name,
                settings.text_editor.TextEditor_Text_Entry_List_Display_Null_Text,
            );
            let vanilla = if listing.is_deleted() { VanillaStatus::None } else { listing.status(*id) };
            let mut cells = vec![entry.id.to_string(), text];
            if vanilla == VanillaStatus::Modified {
                let game = banks.vanilla_entry(*id).and_then(|(fmg, index)| fmg.entries()[index].text.clone());
                cells.push(game.unwrap_or_else(|| "<null>".to_owned()));
            }
            ListRow {
                vanilla,
                selected: view.is_selected(*id),
                active: active == Some(*id),
                ..ListRow::new(*id, cells)
            }
        };
        Ok(ids.iter().map(row).collect())
    }

    fn select(&self, project: &mut Project, args: &Json, selection: ListSelection) -> Result<()> {
        TextViews::select_rows(project, view_of(args)?, &selection)
    }
}

/// `FormatDisplayName`. A row has one line, so without the setting the lines stand one behind another.
fn shown_text(text: Option<&str>, only_first: bool, with_null: bool) -> String {
    let Some(text) = text else { return if with_null { "<null>" } else { "" }.to_owned() };
    match text.split_once('\n') {
        Some((first, _)) if only_first => format!("{} <...>", first.trim_end_matches('\r')),
        Some(_) => text.lines().collect::<Vec<_>>().join(" ⏎ "),
        None => text.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_shows_one_line() {
        assert_eq!(shown_text(None, true, true), "<null>");
        assert_eq!(shown_text(None, true, false), "");
        assert_eq!(shown_text(Some("a\nb"), true, true), "a <...>");
        assert_eq!(shown_text(Some("a\r\nb\n"), false, true), "a ⏎ b");
        assert_eq!(shown_text(Some("a"), true, true), "a");
    }
}
