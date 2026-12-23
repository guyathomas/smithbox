//! The list of the groups, and what it says about each.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use parking_lot::Mutex;
use sb_contract::list::{ListContent, ListSelection};
use sb_contract::{AppError, DocId, ListRow, ListSource, Project, ProjectId, Result, VanillaStatus};
use sb_params::Column;
use sb_settings::{Localization, Settings};
use serde::Deserialize;
use serde_json::Value as Json;

use super::{group, has_groups, names};
use crate::bank::{ParamBanks, ParamDoc};
use crate::edit_core::{row_groups, ParamViews};
use crate::search_engine::RowSearch;

/// The field with the chance of a row. Any param that has it shows chances, also one that a project adds to the table params.
const WEIGHT: &str = "chanceWeight";

/// The ID of the group that a view shows: that of the row whose fields are shown. When that row was removed, its group stays
/// as long as it has others.
pub fn shown_group(project: &Project, view: u32, doc: &ParamDoc) -> Result<Option<i32>> {
    let view = project.parts.get::<ParamViews>()?.get(view)?;
    let active = view.active_row().and_then(|row| doc.index(row)).map(|index| doc.param().rows()[index].id);
    let removed = view.removed_id().filter(|id| view.param() == Some(doc.id) && first_row(doc, *id).is_some());
    Ok(active.or(removed))
}

/// For the list of rows: takes those out that aren't of the group that the view shows, when the param is listed by groups.
pub fn only_shown_group(project: &Project, view: u32, doc: &ParamDoc, rows: &mut Vec<u32>) -> Result<()> {
    if has_groups(project, doc)? {
        let group: HashSet<_> = match shown_group(project, view, doc)? {
            Some(id) => rows_of(doc, id).collect(),
            None => HashSet::new(),
        };
        rows.retain(|row| group.contains(row));
    }
    Ok(())
}

pub(super) fn rows_of(doc: &ParamDoc, id: i32) -> impl Iterator<Item = u32> + '_ {
    doc.rows_with_id(id).map(|index| doc.row_uid(index))
}

/// It stands for the group in the list and in commands.
pub(super) fn first_row(doc: &ParamDoc, id: i32) -> Option<u32> {
    rows_of(doc, id).next()
}

pub(super) fn weight_column(doc: &ParamDoc) -> Option<&Column> {
    doc.param().column(WEIGHT).filter(|column| column.array_length() == 1)
}

/// What isn't a whole number counts as 0.
fn weight(doc: &ParamDoc, index: usize, column: &Column) -> i64 {
    let value = doc.param().value(index, column).and_then(|value| value.to_f64()).unwrap_or(0.0).round_ties_even();
    if value.abs() < i64::MAX as f64 {
        value as i64
    } else {
        0
    }
}

fn total_weight(doc: &ParamDoc, id: i32, column: &Column) -> i64 {
    doc.rows_with_id(id).map(|index| weight(doc, index, column)).fold(0, i64::saturating_add)
}

/// How likely each row of the group that a view shows is to be rolled.
pub struct Chances<'a> {
    doc: &'a ParamDoc,
    column: &'a Column,
    id: i32,
    total: i64,
}

impl<'a> Chances<'a> {
    /// `None` when the rows of the param have no chance, or aren't listed by groups.
    pub fn of(project: &Project, view: u32, doc: &'a ParamDoc) -> Result<Option<Self>> {
        let Some(column) = weight_column(doc).filter(|_| has_groups(project, doc).unwrap_or(false)) else {
            return Ok(None);
        };
        let id = shown_group(project, view, doc)?;
        Ok(id.map(|id| Self { doc, column, id, total: total_weight(doc, id, column) }))
    }

    /// The chance in percent, and what it is made of. `0%` is a row without a weight. Both are empty for a row of another
    /// group, such as a pinned one, and when the weights of the group add up to 0.
    pub fn cells(&self, index: usize, words: &Localization) -> [String; 2] {
        if self.total == 0 || self.doc.param().rows()[index].id != self.id {
            return Default::default();
        }
        let weight = weight(self.doc, index, self.column);
        let about = words.format("PARAM_TableWindow_Roll_Chance_TT", &[&weight, &self.total]);
        [percent(weight, self.total), about]
    }
}

fn percent(weight: i64, total: i64) -> String {
    match weight {
        0 => "0%".to_owned(),
        _ => format!("{:.3}%", weight as f32 / total as f32 * 100.0),
    }
}

/// As `N0` of C#: `1,234,567`.
pub(super) fn grouped(number: i64) -> String {
    let digits = number.unsigned_abs().to_string();
    let mut text = String::with_capacity(digits.len() * 4 / 3 + 1);
    if number < 0 {
        text.push('-');
    }
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    text
}

/// The groups that pass a search, each by its first row, in the order they are first seen in the param.
pub(super) struct Groups {
    pub rows: Vec<u32>,
    pub total: usize,
    /// Why the search for rows doesn't work. Then all groups are there.
    pub error: Option<String>,
    /// While rows are searched for: how many each group has that match.
    matches: Option<HashMap<i32, usize>>,
}

impl Groups {
    pub fn find(project: &Project, view: u32, doc: &ParamDoc, search: &str) -> Result<Self> {
        let groups = row_groups(doc.param());
        let total = groups.len();
        let ids = groups.into_iter().map(|(id, rows)| (id, doc.row_uid(rows[0])));
        let all = |error| Self { rows: ids.clone().map(|(_, row)| row).collect(), total, error, matches: None };
        if project.shared.get::<Settings>().param_editor.ParamEditor_Table_List_Search_Rows {
            if search.trim().is_empty() {
                return Ok(all(None));
            }
            let found = match RowSearch::parse(search, true).run(project, view, doc.id) {
                Ok(found) => found,
                Err(error) => return Ok(all(Some(error.message))),
            };
            let mut matches = HashMap::new();
            for index in found.iter().filter_map(|row| doc.index(*row)) {
                *matches.entry(doc.param().rows()[index].id).or_default() += 1;
            }
            let rows = ids.filter(|(id, _)| matches.contains_key(id)).map(|(_, row)| row).collect();
            return Ok(Self { rows, total, error: None, matches: Some(matches) });
        }
        if search.is_empty() {
            return Ok(all(None));
        }
        let search = without_case(search);
        let names = names::of(project, &doc.name);
        let shown = |id: i32| {
            let name = names.and_then(|names| names.get(&id)).filter(|name| !name.is_empty());
            name.map_or_else(|| first_name(doc, id), String::as_str)
        };
        let has = |id: i32| id.to_string().contains(&search) || without_case(shown(id)).contains(&search);
        let rows = ids.filter(|(id, _)| has(*id)).map(|(_, row)| row).collect();
        Ok(Self { rows, total, error: None, matches: None })
    }
}

/// To compare as `OrdinalIgnoreCase` of C# does, which is letter by letter. `to_lowercase` depends on where a sigma is.
fn without_case(text: &str) -> String {
    let upper = |letter: char| {
        let mut upper = letter.to_uppercase();
        upper.next().filter(|_| upper.next().is_none()).unwrap_or(letter)
    };
    text.chars().map(upper).collect()
}

/// The name of the first row that has one. It is shown for a group without a name.
fn first_name(doc: &ParamDoc, id: i32) -> &str {
    let mut names = doc.rows_with_id(id).filter_map(|index| doc.param().rows()[index].name.as_deref());
    names.find(|name| !name.is_empty()).unwrap_or_default()
}

/// A group is changed when one of its rows is.
fn status(banks: &ParamBanks, doc: &ParamDoc, id: i32) -> VanillaStatus {
    let mut status = VanillaStatus::None;
    for row in rows_of(doc, id) {
        status = banks.status(row);
        if status != VanillaStatus::Unchanged {
            break;
        }
    }
    status
}

/// The arguments of the list `param/tables`. The cells of a group are its ID, its name, the name of its first named row if it
/// has none, the number of its rows and the sum of their weights. A weight of 0 is one that can't be rolled; without a field
/// for it the cell is empty.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
struct ListArgs {
    view: u32,
    param: Option<DocId>,
    search: String,
}

/// What the rows of a list that was searched were found with, so that scrolling doesn't search again.
#[derive(PartialEq)]
struct Key(ProjectId, u32, DocId, String);

impl Key {
    fn new(project: &Project, args: &ListArgs, doc: &ParamDoc) -> Self {
        Self(project.id, project.version(), doc.id, args.search.clone())
    }
}

type Matches = Arc<Option<HashMap<i32, usize>>>;

#[derive(Default)]
pub(super) struct TableList {
    /// The last search of each view.
    matches: Mutex<HashMap<u32, (Key, Matches)>>,
}

impl TableList {
    fn find(&self, project: &Project, args: &ListArgs, doc: &ParamDoc) -> Result<(Vec<u32>, Matches)> {
        let Groups { rows, matches, .. } = Groups::find(project, args.view, doc, &args.search)?;
        let matches = Arc::new(matches);
        self.matches.lock().insert(args.view, (Key::new(project, args, doc), matches.clone()));
        Ok((rows, matches))
    }

    fn matches(&self, project: &Project, args: &ListArgs, doc: &ParamDoc) -> Result<Matches> {
        if args.search.is_empty() || !project.shared.get::<Settings>().param_editor.ParamEditor_Table_List_Search_Rows {
            return Ok(Arc::default());
        }
        let key = Key::new(project, args, doc);
        let known = self.matches.lock().get(&args.view).filter(|(known, _)| *known == key).map(|known| known.1.clone());
        known.map_or_else(|| Ok(self.find(project, args, doc)?.1), Ok)
    }
}

fn parsed(args: &Json) -> Result<ListArgs> {
    ListArgs::deserialize(args).map_err(|error| AppError::invalid(format!("The list was opened wrongly: {error}")))
}

impl ListSource for TableList {
    fn build(&self, project: &Project, args: &Json) -> Result<ListContent> {
        let args = parsed(args)?;
        let doc = args.param.and_then(|param| project.parts.get::<ParamBanks>().ok()?.doc(param));
        let Some(doc) = doc.filter(|doc| has_groups(project, doc).unwrap_or(false)) else {
            return Ok(ListContent::default());
        };
        let docs = std::iter::once(doc.id).chain(names::doc(project, &doc.name)).collect();
        Ok(ListContent { rows: self.find(project, &args, doc)?.0, docs })
    }

    fn rows(&self, project: &Project, args: &Json, ids: &[u32]) -> Result<Vec<ListRow>> {
        let args = parsed(args)?;
        let banks = project.parts.get::<ParamBanks>()?;
        let Some(doc) = args.param.and_then(|param| banks.doc(param)) else {
            return Ok(ids.iter().map(|id| ListRow::gone(*id)).collect());
        };
        let (names, matches) = (names::of(project, &doc.name), self.matches(project, &args, doc)?);
        let (shown, column) = (shown_group(project, args.view, doc)?, weight_column(doc));
        let row = |row: &u32| {
            let Some(index) = doc.index(*row) else { return ListRow::gone(*row) };
            let id = doc.param().rows()[index].id;
            let name = names.and_then(|names| names.get(&id)).cloned().unwrap_or_default();
            let placeholder = if name.is_empty() { first_name(doc, id).to_owned() } else { String::new() };
            let count = doc.rows_with_id(id).len();
            let count = match &*matches {
                Some(matches) => format!("{} / {count}", matches.get(&id).copied().unwrap_or(0)),
                None => count.to_string(),
            };
            let weight = column.map(|column| grouped(total_weight(doc, id, column))).unwrap_or_default();
            ListRow {
                vanilla: status(banks, doc, id),
                selected: shown == Some(id),
                active: shown == Some(id),
                ..ListRow::new(*row, vec![id.to_string(), name, placeholder, count, weight])
            }
        };
        Ok(ids.iter().map(row).collect())
    }

    /// Answers a click in the list of a param that was left meanwhile with nothing.
    fn select(&self, project: &mut Project, args: &Json, selection: ListSelection) -> Result<()> {
        let args = parsed(args)?;
        let Some(row) = selection.active.or(selection.ids.first().copied()) else { return Ok(()) };
        let view = project.parts.get::<ParamViews>()?.get(args.view)?;
        let Some(param) = view.param().filter(|param| view.stay().is_none() && Some(*param) == args.param) else {
            return Ok(());
        };
        let Ok((doc, id)) = group(project, row) else { return Ok(()) };
        if doc.id != param {
            return Ok(());
        }
        // Its rows stay selected as they are
        if view.active_row().is_none() || shown_group(project, args.view, doc)? != Some(id) {
            let first = first_row(doc, id);
            ParamViews::update(project, args.view, |view| view.select_row(first))?;
        }
        ParamViews::activate(project, args.view)
    }
}

#[cfg(test)]
mod tests {
    use serde::Deserialize;

    use super::{grouped, percent};

    #[derive(Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct Numbers {
        percents: Vec<String>,
    }

    #[test]
    fn percentages_as_in_the_csharp() {
        let numbers: Numbers =
            serde_json::from_str(include_str!("../../tests/fixtures/ui_tables/numbers.json")).unwrap();
        for line in &numbers.percents {
            let [weight, total, expected] = line.split(' ').collect::<Vec<_>>()[..] else { panic!("{line}") };
            assert_eq!(percent(weight.parse().unwrap(), total.parse().unwrap()), format!("{expected}%"), "{line}");
        }
    }

    #[test]
    fn thousands_are_separated() {
        let texts = [0, 12, 999, 1000, 65_535, 1_234_567, -1000, i64::MIN].map(grouped);
        let expected = ["0", "12", "999", "1,000", "65,535", "1,234,567", "-1,000", "-9,223,372,036,854,775,808"];
        assert_eq!(texts, expected);
    }
}
