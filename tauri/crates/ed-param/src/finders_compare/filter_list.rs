//! The rows that the Modified Filter matches, by param.

use sb_contract::list::{ListContent, ListSelection};
use sb_contract::{DocId, ListRow, ListSource, Project, Result};
use sb_settings::Localization;
use serde::Deserialize;
use serde_json::Value as Json;

use super::filter::matches;
use super::finds::in_order;
use super::{parsed, show};
use crate::bank::{ParamBanks, ParamDoc};
use crate::edit_core::ParamViews;

/// So many rows of a param are listed.
const LISTED: usize = 500;

/// The arguments of the list `param/filter/results`. There is a row with the id of the param for each param that has rows,
/// with its name and their number; below it, when it is in `open`, its rows with ID and name. When there are more rows than are
/// listed, the last has one cell that says how many.
///
/// The rows depend on the documents of the list and on the rules. The page adds `FilterPanel::round` to the arguments, so that
/// they are another list after a change of the rules.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
struct ListArgs {
    open: Vec<DocId>,
}

pub(super) struct ResultList;

/// The line that says that there are more rows has the id of the game's param, which nothing else in the list has.
fn more_id(banks: &ParamBanks, doc: &ParamDoc) -> Option<u32> {
    banks.vanilla.get(&doc.name).map(|vanilla| vanilla.id.0)
}

impl ListSource for ResultList {
    fn build(&self, project: &Project, args: &Json) -> Result<ListContent> {
        let args: ListArgs = parsed(args)?;
        let banks = project.parts.get::<ParamBanks>()?;
        let mut rows = Vec::new();
        for doc in in_order(banks) {
            let Some(found) = matches(project, doc)?.filter(|found| !found.rows.is_empty()) else { continue };
            rows.push(doc.id.0);
            if !args.open.contains(&doc.id) {
                continue;
            }
            let mut found = found.rows.clone();
            found.sort_by_key(|row| doc.index(*row).map(|index| doc.param().rows()[index].id));
            let more = found.len() > LISTED;
            rows.extend(found.into_iter().take(LISTED));
            rows.extend(more_id(banks, doc).filter(|_| more));
        }
        Ok(ListContent { rows, docs: banks.primary.docs().map(|doc| doc.id).collect() })
    }

    fn rows(&self, project: &Project, args: &Json, ids: &[u32]) -> Result<Vec<ListRow>> {
        let args: ListArgs = parsed(args)?;
        let banks = project.parts.get::<ParamBanks>()?;
        let views = project.parts.get::<ParamViews>()?;
        let view = views.get(views.active())?;
        let words = project.shared.get::<Localization>();
        let row = |id: &u32| -> Result<ListRow> {
            if let Some((doc, index)) = banks.find(*id) {
                let row = &doc.param().rows()[index];
                let cells = vec![row.id.to_string(), row.name.clone().unwrap_or_default()];
                let is_shown = view.param() == Some(doc.id) && view.active_row() == Some(*id);
                return Ok(ListRow { depth: 1, selected: is_shown, active: is_shown, ..ListRow::new(*id, cells) });
            }
            let Some(doc) = banks.doc(DocId(*id)) else { return Ok(ListRow::gone(*id)) };
            let own = banks.primary.get(&doc.name).filter(|own| own.id != doc.id);
            if let Some(own) = own {
                let count = matches(project, own)?.map_or(0, |found| found.rows.len());
                let text = words.format("PARAM_ModifiedFilter_Result_Truncated", &[&count.saturating_sub(LISTED)]);
                return Ok(ListRow { depth: 1, ..ListRow::new(*id, vec![text]) });
            }
            let count = matches(project, doc)?.map_or(0, |found| found.rows.len());
            let open = Some(args.open.contains(&doc.id));
            // No heading: a click on it shows the param
            Ok(ListRow { open, ..ListRow::new(*id, vec![doc.name.clone(), count.to_string()]) })
        };
        ids.iter().map(row).collect()
    }

    /// Shows the param, or the row in it.
    fn select(&self, project: &mut Project, _args: &Json, selection: ListSelection) -> Result<()> {
        let Some(id) = selection.active.or(selection.ids.last().copied()) else { return Ok(()) };
        let banks = project.parts.get::<ParamBanks>()?;
        let place = match banks.find(id) {
            Some((doc, _)) => Some((doc.id, Some(id))),
            None => banks.primary.docs().find(|doc| doc.id.0 == id).map(|doc| (doc.id, None)),
        };
        place.map(|(doc, row)| show(project, doc, row)).transpose().map(|_| ())
    }
}
