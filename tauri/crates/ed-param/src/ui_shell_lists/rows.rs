//! The list of the rows of a param (`ParamRowWindow.cs`).

use std::collections::HashSet;
use std::fmt::Write;
use std::sync::Arc;

use sb_contract::list::{ListContent, ListSelection, SelectMode};
use sb_contract::{AppError, Availability, Changes, DocId, Editor, ListRow, ListSource, Project, Registry, Result};
use sb_core::app_host;
use sb_edit::Edit;
use sb_settings::{Localization, Settings};
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use ts_rs::TS;

use super::{parsed, pins_changed};
use crate::assets::ParamAssets;
use crate::bank::{Bank, ParamBanks, ParamDoc};
use crate::edit_core::{format_field, InputRules, ParamView, ParamViews, ReorderRows, HISTORY};
use crate::references::RowTexts;
use crate::search_engine::RowSearch;
use crate::ui_fields::fields::Fields;
use crate::ui_tables::{self, Chances};

pub fn register(r: &mut Registry) {
    r.list("param/rows", Arc::new(RowList));
    r.query("param/rows/panel", panel);
    r.query("param/rows/jumps", jumps);
    r.query("param/rows/text", text);
    r.query("param/rows/selected", |project, args: Of| {
        Ok(project.parts.get::<ParamViews>()?.get(args.view)?.rows().to_vec())
    });
    r.edit("param/rows/pin", pin);
    r.edit("param/rows/select-all", select_all);
    r.edit("param/rows/keep-visible", keep_visible);
    r.edit("param/rows/select-id", select_id);
    // Unlike `param/view/compare` it leaves the field that is compared
    r.edit("param/rows/compare", |project, args: CompareRow| {
        ParamViews::update(project, args.view, |view| view.set_compare_row(args.row))
    });
    r.edit("param/rows/step", step);
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "RowsOf")]
pub struct Of {
    pub view: u32,
}

/// What is shown beside the list of rows. It changes with every `view-changed` of the view, with its `docs` and with the
/// settings.
#[derive(Debug, Clone, Default, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct RowsPanel {
    /// Null when no param is shown, or a stay param is.
    pub param: Option<DocId>,
    pub param_name: String,
    /// The stay param that is shown instead. It has no rows.
    pub stay: Option<String>,
    pub search: String,
    /// Why the search doesn't work. Then every row is shown.
    pub search_error: Option<String>,
    /// How many rows pass the search.
    pub found: usize,
    pub total: usize,
    pub active: Option<RowInfo>,
    pub selected: usize,
    /// Selected rows missing from both the filtered list and the visible pins.
    pub hidden_selected: usize,
    /// How many of the selected rows the game has too, for a reset.
    pub resettable: usize,
    pub compare_row: Option<RowInfo>,
    /// The name of the field that the list has a column for.
    pub compare_field: Option<String>,
    /// The IDs of the pinned rows that are there.
    pub pins: Vec<i32>,
    /// Whether any param has a pinned row.
    pub has_pins: bool,
    pub version: u32,
    pub docs: Vec<DocId>,
    /// Whether the list has only the rows of one table group.
    pub in_groups: bool,
    /// The ID of that group. Null while none is chosen.
    pub group: Option<i32>,
    /// Whether the list has a column for how likely a row is rolled in its group.
    pub has_chances: bool,
    pub has_editor_links: bool,
}

/// Another editor can offer a destination for a row without making the Param Editor depend on it.
pub trait RowLink: Editor {
    fn accepts(&self, doc: &ParamDoc) -> bool;
    fn target(&self, bank: &Bank, doc: &ParamDoc, index: usize) -> Option<RowJump>;
}

#[derive(Serialize, TS)]
pub struct RowJump {
    pub label: String,
    pub command: String,
}

fn links(project: &Project, bank: &Bank, doc: &ParamDoc) -> Result<Vec<Arc<dyn RowLink>>> {
    // A comparison bank can have the same param and row IDs as the project.
    if bank.get(&doc.name).is_none_or(|own| own.id != doc.id) {
        return Ok(Vec::new());
    }
    let descriptor = app_host::descriptor(project)?;
    let mut links = project.shared.services::<dyn RowLink>();
    links.retain(|editor| editor.accepts(doc) && editor.available(&descriptor) == Availability::Available);
    Ok(links)
}

fn jumps(project: &Project, row: u32) -> Result<Vec<RowJump>> {
    let banks = project.parts.get::<ParamBanks>()?;
    let Some((doc, index)) = banks.find(row) else { return Ok(Vec::new()) };
    Ok(links(project, &banks.primary, doc)?
        .iter()
        .filter_map(|editor| editor.target(&banks.primary, doc, index))
        .map(|mut jump| {
            write!(jump.command, "/from-param/{row}").unwrap();
            jump
        })
        .collect())
}

impl RowJump {
    /// Resolve a selection while the project is locked for navigation. A menu link
    /// may already be stale when the last field edit reaches the backend. A direct
    /// link from another editor can still use just the param name and numeric ID.
    pub fn resolve(
        project: &Project,
        editor: &dyn RowLink,
        command: &[&str],
        doc: Option<&ParamDoc>,
    ) -> Result<Option<u32>> {
        let ["select", _, id, rest @ ..] = command else { return Ok(None) };
        if let ["from-param", ..] = rest {
            let stale = || AppError::conflict(project.shared.get::<Localization>().get("PROPS_Gone"));
            let [_, uid] = rest else { return Err(stale()) };
            let source = uid.parse().map_err(|_| stale())?;
            let current = format!("{}/{}", editor.id(), command.join("/"));
            if !jumps(project, source)?.iter().any(|jump| jump.command == current) {
                return Err(stale());
            }
            // Duplicate numeric IDs are legal. Only references to another param,
            // such as a character's face, should look up the first matching ID.
            if doc.is_some_and(|doc| doc.index(source).is_some()) {
                return Ok(Some(source));
            }
        }
        Ok(doc.and_then(|doc| {
            let index = doc.rows_with_id(sb_params::parse_integer(id).ok()?).next()?;
            Some(doc.row_uid(index))
        }))
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct RowInfo {
    pub row: u32,
    pub id: i32,
    pub name: String,
}

impl RowInfo {
    fn new(doc: &ParamDoc, row: u32) -> Option<Self> {
        let data = &doc.param().rows()[doc.index(row)?];
        Some(Self { row, id: data.id, name: data.name.as_deref().unwrap_or_default().to_owned() })
    }
}

fn panel(project: &Project, args: Of) -> Result<RowsPanel> {
    let banks = project.parts.get::<ParamBanks>()?;
    let view = project.parts.get::<ParamViews>()?.get(args.view)?;
    let stay = view.stay().and_then(|stay| banks.stay_param(stay.0));
    let mut panel = RowsPanel {
        stay: stay.map(|stay| stay.name.clone()),
        version: project.version(),
        docs: view.param().into_iter().chain(view.stay()).collect(),
        ..RowsPanel::default()
    };
    let Some(doc) = shown(project, view)? else { return Ok(panel) };
    let (found, error) = found(project, args.view, doc, view.row_search())?;
    panel.docs.extend(searched(project, doc, view.row_search()));
    panel.param = Some(doc.id);
    panel.has_editor_links = !links(project, &banks.primary, doc)?.is_empty();
    panel.param_name = doc.name.clone();
    panel.search = view.row_search().to_owned();
    panel.search_error = error;
    panel.found = found.len();
    panel.total = doc.rows().len();
    panel.active = view.active_row().and_then(|row| RowInfo::new(doc, row));
    panel.selected = view.rows().len();
    panel.resettable = view.rows().iter().filter(|row| banks.vanilla_row(**row).is_some()).count();
    panel.compare_row = view.compare_row().and_then(|row| RowInfo::new(doc, row));
    let settings = project.shared.get::<Settings>();
    let words = project.shared.get::<Localization>();
    panel.compare_field = compared(project, doc, view, &settings, &words)?.map(|(fields, at)| fields.label(at, false));
    let ids = |row: &u32| doc.param().rows()[doc.index(*row)?].id.into();
    let pins = pinned(project, doc)?;
    panel.pins = pins.iter().filter_map(ids).collect();
    if panel.selected > 0 && panel.found != panel.total {
        let visible = visible_selection(view, &found, &pins, settings.param_editor.Param_PinGroups_ShowOnlyPinnedRows);
        panel.hidden_selected = panel.selected.saturating_sub(visible.len());
    }
    panel.has_pins = app_host::descriptor(project)?.pinned_rows.values().any(|pins| !pins.is_empty());
    panel.in_groups = ui_tables::has_groups(project, doc)?;
    if panel.in_groups {
        panel.group = ui_tables::shown_group(project, args.view, doc)?;
        panel.has_chances = Chances::of(project, args.view, doc)?.is_some();
    }
    Ok(panel)
}

/// The texts that a search for rows looks in.
fn searched(project: &Project, doc: &ParamDoc, search: &str) -> Vec<DocId> {
    match search {
        "" => Vec::new(),
        _ => RowTexts::searched(project, &doc.name).docs().collect(),
    }
}

/// The param whose rows a view shows.
fn shown<'a>(project: &'a Project, view: &ParamView) -> Result<Option<&'a ParamDoc>> {
    let banks = project.parts.get::<ParamBanks>()?;
    Ok(view.param().filter(|_| view.stay().is_none()).and_then(|param| banks.doc(param)))
}

/// The rows that pass a search, in their order. All of them when it doesn't work. Of a table param only those of the group that
/// the view shows.
fn found(project: &Project, view: u32, doc: &ParamDoc, search: &str) -> Result<(Vec<u32>, Option<String>)> {
    let all = || doc.rows().to_vec();
    let (mut rows, error) = match search.trim().is_empty() {
        true => (all(), None),
        false => match RowSearch::parse(search, true).run(project, view, doc.id) {
            Ok(rows) => (rows, None),
            Err(error) => (all(), Some(error.message)),
        },
    };
    ui_tables::only_shown_group(project, view, doc, &mut rows)?;
    if project.shared.get::<Settings>().param_editor.Param_PinGroups_ShowOnlyPinnedRows {
        let shown: HashSet<_> = rows.into_iter().collect();
        rows = pinned(project, doc)?.into_iter().filter(|row| shown.contains(row)).collect();
    }
    Ok((rows, error))
}

/// The rows of the main list, in their order. The pinned ones are in a list of their own unless the setting is off; then they
/// are here, before the others, wherever they are in the param.
struct Shown {
    pins: Vec<u32>,
    others: Vec<u32>,
}

fn in_list(project: &Project, view: u32, doc: &ParamDoc, search: &str) -> Result<Shown> {
    let (mut others, _) = found(project, view, doc, search)?;
    if project.shared.get::<Settings>().param_editor.Param_PinGroups_ShowOnlyPinnedRows {
        return Ok(Shown { pins: others, others: Vec::new() });
    }
    let mut pins = Vec::new();
    if !project.shared.get::<Settings>().param_editor.ParamEditor_Row_List_Pinned_Stay_Visible {
        pins = pinned(project, doc)?;
        let hidden: HashSet<_> = pins.iter().collect();
        others.retain(|row| !hidden.contains(row));
    }
    Ok(Shown { pins, others })
}

/// Pins are IDs. Of several rows with one, the first is shown.
fn pinned(project: &Project, doc: &ParamDoc) -> Result<Vec<u32>> {
    let pins = app_host::descriptor(project)?;
    let Some(pins) = pins.pinned_rows.get(&doc.name) else { return Ok(Vec::new()) };
    let mut seen = HashSet::new();
    let first = |id: &i32| doc.rows_with_id(*id).next().map(|index| doc.row_uid(index));
    Ok(pins.iter().filter(|id| seen.insert(**id)).filter_map(first).collect())
}

/// The field that has a column, as an index into the columns.
fn compared<'a>(
    project: &'a Project,
    doc: &'a ParamDoc,
    view: &ParamView,
    settings: &'a Settings,
    words: &'a Localization,
) -> Result<Option<(Fields<'a>, usize)>> {
    let (Some(field), Some(def)) = (view.compare_field(), doc.param().applied_paramdef()) else { return Ok(None) };
    let columns = doc.param().columns();
    let place = columns.iter().position(|column| column.field_index() == field as usize);
    let assets = project.parts.get::<ParamAssets>()?;
    Ok(place.map(|place| (Fields::new(assets, &settings.param_editor, words, def, columns), place)))
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub enum RowText {
    Ids,
    Names,
    /// `1000;Kusabimaru`
    IdsAndNames,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub struct TextOfRows {
    pub view: u32,
    pub text: RowText,
}

/// The selected rows as text.
fn text(project: &Project, args: TextOfRows) -> Result<String> {
    let view = project.parts.get::<ParamViews>()?.get(args.view)?;
    let Some(doc) = shown(project, view)? else { return Ok(String::new()) };
    Ok(rows_text(doc, view.rows(), args.text))
}

/// Rows as text, one in each line, in the order of the param.
pub fn rows_text(doc: &ParamDoc, rows: &[u32], what: RowText) -> String {
    let mut rows: Vec<_> = rows.iter().filter_map(|row| doc.index(*row)).collect();
    rows.sort_unstable();
    let mut text = String::new();
    for row in rows {
        let row = &doc.param().rows()[row];
        let name = row.name.as_deref().unwrap_or_default();
        let _ = match what {
            RowText::Ids => writeln!(text, "{}", row.id),
            RowText::Names => writeln!(text, "{name}"),
            RowText::IdsAndNames => writeln!(text, "{};{name}", row.id),
        };
    }
    text
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct PinRows {
    pub view: u32,
    pub change: RowPinChange,
}

/// The rows are the selected ones.
#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub enum RowPinChange {
    Pin,
    Unpin,
    /// All rows of the param.
    Clear,
    /// The pinned rows of every param.
    ClearAll,
}

fn pin(project: &mut Project, args: PinRows) -> Result<()> {
    let view = project.parts.get::<ParamViews>()?.get(args.view)?;
    let Some(doc) = shown(project, view)? else { return Ok(()) };
    let id = |row: &u32| Some(doc.param().rows()[doc.index(*row)?].id);
    let ids: Vec<_> = view.rows().iter().filter_map(id).collect();
    app_host::edit_descriptor(project, |descriptor| {
        let all = &mut descriptor.pinned_rows;
        if let RowPinChange::ClearAll = args.change {
            return all.clear();
        }
        let pins = all.entry(doc.name.clone()).or_default();
        match args.change {
            RowPinChange::Pin => {
                let mut there: HashSet<_> = pins.iter().copied().collect();
                pins.extend(ids.into_iter().filter(|id| there.insert(*id)));
            }
            RowPinChange::Unpin => {
                let gone: HashSet<_> = ids.into_iter().collect();
                pins.retain(|id| !gone.contains(id));
            }
            RowPinChange::Clear | RowPinChange::ClearAll => pins.clear(),
        }
        if pins.is_empty() {
            all.shift_remove(&doc.name);
        }
    })?;
    pins_changed(project)
}

/// Adds every row that passes the search to the selection.
fn select_all(project: &mut Project, args: Of) -> Result<()> {
    let view = project.parts.get::<ParamViews>()?.get(args.view)?;
    let Some(doc) = shown(project, view)? else { return Ok(()) };
    let (rows, _) = found(project, args.view, doc, view.row_search())?;
    ParamViews::update(project, args.view, |view| view.select(&rows, SelectMode::Add, None))
}

fn visible_selection(view: &ParamView, found: &[u32], pins: &[u32], only_pinned: bool) -> HashSet<u32> {
    let extra = pins.iter().filter(|_| !only_pinned);
    found.iter().chain(extra).copied().filter(|row| view.is_selected(*row)).collect()
}

/// Filtering leaves the selection intact until the user narrows it. Use the
/// current search and group, including a pinned row even when it fails the search.
fn keep_visible(project: &mut Project, args: Of) -> Result<()> {
    let view = project.parts.get::<ParamViews>()?.get(args.view)?;
    let Some(doc) = shown(project, view)? else { return Ok(()) };
    let (found, _) = found(project, args.view, doc, view.row_search())?;
    let only_pinned = project.shared.get::<Settings>().param_editor.Param_PinGroups_ShowOnlyPinnedRows;
    let visible = visible_selection(view, &found, &pinned(project, doc)?, only_pinned);
    let rows: Vec<_> = view.rows().iter().copied().filter(|row| visible.contains(row)).collect();
    if rows.len() == view.rows().len() {
        return Ok(());
    }
    ParamViews::update(project, args.view, |view| view.select(&rows, SelectMode::Replace, None))
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub struct SelectId {
    pub view: u32,
    pub id: i32,
}

/// Selects the first row with an ID. The answer is the row, or null when there is none.
fn select_id(project: &mut Project, args: SelectId) -> Result<Option<u32>> {
    let view = project.parts.get::<ParamViews>()?.get(args.view)?;
    let Some(doc) = shown(project, view)? else { return Ok(None) };
    let Some(row) = doc.rows_with_id(args.id).next().map(|index| doc.row_uid(index)) else { return Ok(None) };
    ParamViews::update(project, args.view, |view| view.select_row(Some(row)))?;
    Ok(Some(row))
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub struct CompareRow {
    pub view: u32,
    /// Null ends the comparison.
    pub row: Option<u32>,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub struct StepRows {
    pub view: u32,
    pub down: bool,
}

/// Moves the selected rows, as one block, past the next row that the search shows. Null when there is none. Pinned rows at
/// the top of the list aren't in their place, so nothing moves past them.
fn step(project: &mut Project, args: StepRows) -> Result<Option<Changes>> {
    project.take_back()?;
    let view = project.parts.get::<ParamViews>()?.get(args.view)?;
    let Some(doc) = shown(project, view)? else { return Ok(None) };
    let rows = in_list(project, args.view, doc, view.row_search())?.others;
    let is_selected = |row: &u32| view.is_selected(*row);
    let neighbour = match args.down {
        true => rows.iter().rposition(is_selected).and_then(|last| rows.get(last + 1)),
        false => rows.iter().position(is_selected).filter(|first| *first > 0).map(|first| &rows[first - 1]),
    };
    let Some(index) = neighbour.and_then(|row| doc.index(*row)) else { return Ok(None) };
    let action = ReorderRows::moved(project, doc, view.rows(), index + usize::from(args.down));
    action.map(|action| project.execute(HISTORY, Box::new(action))).transpose()
}

/// The arguments of the list `param/rows`. The cells of a row are its ID, its name, the value of the field to compare, and
/// the game's text for the row. The last two are empty or missing when there are none. In a table group whose rows have a
/// weight, the chance of the row and what that is made of are before the text.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
struct ListArgs {
    view: u32,
    param: Option<DocId>,
    search: String,
    /// Only the pinned rows, whatever the search is.
    pinned: bool,
}

struct RowList;

impl ListSource for RowList {
    fn build(&self, project: &Project, args: &Json) -> Result<ListContent> {
        let args: ListArgs = parsed(args)?;
        let doc = args.param.and_then(|param| project.parts.get::<ParamBanks>().ok()?.doc(param));
        let Some(doc) = doc else { return Ok(ListContent::default()) };
        let rows = match args.pinned {
            true => pinned(project, doc)?,
            false => {
                let Shown { mut pins, others } = in_list(project, args.view, doc, &args.search)?;
                pins.extend(others);
                pins
            }
        };
        let mut docs = vec![doc.id];
        docs.extend(RowTexts::shown(project, &doc.name).docs());
        docs.extend(searched(project, doc, &args.search));
        Ok(ListContent { rows, docs })
    }

    fn rows(&self, project: &Project, args: &Json, ids: &[u32]) -> Result<Vec<ListRow>> {
        let args: ListArgs = parsed(args)?;
        let banks = project.parts.get::<ParamBanks>()?;
        let view = project.parts.get::<ParamViews>()?.get(args.view)?;
        let Some(doc) = args.param.and_then(|param| banks.doc(param)) else {
            return Ok(ids.iter().map(|id| ListRow::gone(*id)).collect());
        };
        let settings = project.shared.get::<Settings>();
        let words = project.shared.get::<Localization>();
        let is_shown = view.param() == Some(doc.id);
        let compared = match is_shown {
            true => compared(project, doc, view, &settings, &words)?,
            false => None,
        };
        let chances = Chances::of(project, args.view, doc)?;
        let texts = RowTexts::shown(project, &doc.name);
        let row = |id: &u32| {
            let Some(index) = doc.index(*id) else { return ListRow::gone(*id) };
            let row = &doc.param().rows()[index];
            let mut cells = vec![row.id.to_string(), row.name.as_deref().unwrap_or_default().to_owned()];
            if let Some((fields, column)) = &compared {
                let rules = InputRules::of(&settings, fields.meta(*column));
                let value = doc.param().value(index, &doc.param().columns()[*column]);
                cells.push(value.map(|value| format_field(&value, rules)).unwrap_or_default());
            }
            if let Some(chances) = &chances {
                cells.resize(3, String::new());
                cells.extend(chances.cells(index, &words));
            }
            if let Some(text) = texts.text(row.id) {
                cells.resize(cells.len().max(3), String::new());
                cells.push(text.to_owned());
            }
            ListRow {
                vanilla: banks.status(*id),
                selected: is_shown && view.is_selected(*id),
                active: is_shown && view.active_row() == Some(*id),
                ..ListRow::new(*id, cells)
            }
        };
        Ok(ids.iter().map(row).collect())
    }

    /// Answers a click in the list of a param that was left meanwhile with nothing.
    fn select(&self, project: &mut Project, args: &Json, selection: ListSelection) -> Result<()> {
        let args: ListArgs = parsed(args)?;
        let view = project.parts.get::<ParamViews>()?.get(args.view)?;
        let Some(doc) = shown(project, view)?.filter(|doc| Some(doc.id) == args.param) else { return Ok(()) };
        let is_all = selection.active.is_none() && !selection.ids.is_empty();
        let rows: Vec<_> = match is_all && !args.pinned {
            // What is searched for now, which the list may not show yet: the next key can be Delete
            true => found(project, args.view, doc, view.row_search())?.0,
            false => selection.ids.iter().copied().filter(|row| doc.index(*row).is_some()).collect(),
        };
        if rows.is_empty() && !selection.ids.is_empty() && !is_all {
            return Ok(());
        }
        ParamViews::update(project, args.view, |view| view.select(&rows, selection.mode, selection.active))?;
        ParamViews::activate(project, args.view)
    }
}
