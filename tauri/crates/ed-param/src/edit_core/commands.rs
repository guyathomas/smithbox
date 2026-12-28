use sb_contract::list::SelectMode;
use sb_contract::{Action, AppError, Changes, DocId, Project, Registry, Result};
use sb_edit::Edit;
use sb_params::param_util::convert_default_value;
use sb_params::Value;
use sb_settings::{Localization, Settings};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::add::{IfTaken, InsertRows, NewNames, Place};
use super::clipboard::{Clipboard, PastePlace};
use super::duplicate::{duplicate, duplicate_targets, duplicate_to, reference_fields, ReferenceField};
use super::fields::{FieldEdit, SetFields};
use super::navigate::go_back;
use super::order::ReorderRows;
use super::remove::DeleteRows;
use super::reset::{reset_rows, ResetToVanilla};
use super::values::{parse_field, InputRules, ParamField};
use super::views::ParamViews;
use super::HISTORY;
use crate::bank::{ParamBanks, ParamDoc};

pub fn register(r: &mut Registry) {
    r.query("param/views", views);
    r.query("param/view/state", state);
    r.edit("param/view/open", |project, (): ()| ParamViews::open(project));
    r.edit("param/view/close", |project, args: OfView| ParamViews::close(project, args.view));
    r.edit("param/view/activate", |project, args: OfView| ParamViews::activate(project, args.view));
    r.edit("param/view/select-param", select_param);
    r.edit("param/view/select-rows", select_rows);
    r.edit("param/view/search", search);
    r.edit("param/view/compare", |project, args: Compare| {
        ParamViews::update(project, args.view, |view| {
            view.set_compare_row(args.row);
            view.set_compare_field(args.field);
        })
    });
    r.edit("param/view/back", |project, args: OfView| go_back(project, args.view));

    r.edit("param/row/add", add);
    r.edit("param/row/duplicate", |project, args: OfRows| {
        with_rows(project, &args, |project, doc, rows| Ok(boxed(duplicate(project, doc, rows)?)))
    });
    r.edit("param/row/duplicate-to", |project, args: DuplicateTo| {
        with_rows(project, &args.rows, |project, doc, rows| {
            let target = project.parts.get::<ParamBanks>()?.doc(args.target).ok_or_else(no_param)?;
            Ok(boxed(duplicate_to(project, doc, rows, target)?))
        })
    });
    r.query("param/row/duplicate-options", duplicate_options);
    r.edit("param/row/delete", |project, args: OfRows| {
        with_rows(project, &args, |project, doc, rows| {
            let action = DeleteRows::new(project, doc.id, rows.to_vec(), Some(args.view));
            Ok(Some(Box::new(action) as Box<dyn Action>))
        })
    });
    r.edit("param/row/copy", |project, args: OfRows| {
        let Some((doc, rows)) = rows_of(project, &args)? else { return Ok(None) };
        Clipboard::copy(project, doc, &rows).map(Some)
    });
    r.query("param/clipboard", |project, (): ()| Ok(Clipboard::info(project)));
    r.edit("param/row/paste", paste);
    r.edit("param/row/move", |project, args: MoveRows| {
        with_rows(project, &args.rows, |project, doc, rows| {
            let target = doc.index(args.target).ok_or_else(no_row)?;
            Ok(boxed(ReorderRows::moved(project, doc, rows, target + usize::from(args.after))))
        })
    });
    r.edit("param/row/sort", sort);
    r.edit("param/row/rename", |project, args: RenameRows| {
        let mut fields = vec![(ParamField::Name, Value::Text(args.name))];
        if let Some(text) = args.id {
            fields.push((ParamField::Id, row_id(project, &text)?));
        }
        set(project, &args.rows, &fields)
    });
    r.edit("param/row/set-id", |project, args: SetRowId| {
        let id = row_id(project, &args.id)?;
        set(project, &args.rows, &[(ParamField::Id, id)])
    });
    r.edit("param/row/reset", |project, args: OfRows| {
        with_rows(project, &args, |project, doc, rows| Ok(boxed(reset_rows(project, doc, rows)?)))
    });
    r.query("param/reset-preview", |project, args: OfParam| {
        let action = ResetToVanilla::new(project, doc_of(project, args.param)?)?;
        Ok(action.map(|action| action.counts()))
    });
    r.edit("param/reset", |project, args: OfParam| {
        project.take_back()?;
        let action = ResetToVanilla::new(project, doc_of(project, args.param)?)?;
        run(project, boxed(action))
    });
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub struct OfView {
    pub view: u32,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub struct OfParam {
    pub param: DocId,
}

/// The rows an edit is for: these, or without them those that the view has selected.
#[derive(Debug, Clone, Deserialize, TS)]
pub struct OfRows {
    pub view: u32,
    pub rows: Option<Vec<u32>>,
}

/// An open view.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct ViewInfo {
    pub view: u32,
    /// The one that links use.
    pub active: bool,
    /// The name of the param or stay param it shows.
    pub shown: Option<String>,
}

/// What a view shows. It changes with every `view-changed` of the view, and with its `docs`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ViewState {
    pub view: u32,
    pub param: Option<DocId>,
    /// Its name.
    pub param_name: Option<String>,
    /// Dark Souls III: a stay param that is shown in place of the rows.
    pub stay: Option<ShownStay>,
    /// The row whose fields are shown.
    pub active_row: Option<u32>,
    pub selected_count: usize,
    pub compare_row: Option<u32>,
    pub compare_field: Option<u32>,
    pub row_search: String,
    pub field_search: String,
    pub can_go_back: bool,
    pub version: u32,
    pub docs: Vec<DocId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct ShownStay {
    pub doc: DocId,
    pub name: String,
    /// Its one object, for the property grid.
    pub object: u32,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub struct SelectParam {
    pub view: u32,
    /// A param or a stay param of the project.
    pub param: DocId,
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct SelectRows {
    pub view: u32,
    /// Rows that are gone are left out.
    pub rows: Vec<u32>,
    pub mode: SelectMode,
    /// The one that was clicked. When several rows replace the selection, the active row stays if it is one of them.
    pub active: Option<u32>,
}

/// Null leaves a search as it is.
#[derive(Debug, Clone, Deserialize, TS)]
pub struct Search {
    pub view: u32,
    /// The param displayed when the user typed. Omit for commands aimed at the current selection.
    #[ts(optional)]
    pub param: Option<DocId>,
    pub rows: Option<String>,
    pub fields: Option<String>,
}

/// Null ends the comparison.
#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub struct Compare {
    pub view: u32,
    pub row: Option<u32>,
    /// Its index in the paramdef.
    pub field: Option<u32>,
}

/// A new row with the values that the paramdef gives for one.
#[derive(Debug, Clone, Deserialize, TS)]
pub struct AddRow {
    pub view: u32,
    /// Null for the next free one after the active row. One that is taken moves to the next free one too.
    pub id: Option<String>,
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct DuplicateTo {
    #[serde(flatten)]
    pub rows: OfRows,
    pub target: DocId,
}

/// For the Duplicate menu. The page sets what the user picks in the settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct DuplicateOptions {
    pub fields: Vec<ReferenceField>,
    /// Params that the rows can be copied into.
    pub targets: Vec<Target>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "DuplicateTarget")]
pub struct Target {
    pub param: DocId,
    pub name: String,
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct PasteRows {
    pub view: u32,
    pub place: PastePlace,
    /// Whether the new rows are selected then.
    pub select: bool,
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct MoveRows {
    #[serde(flatten)]
    pub rows: OfRows,
    /// They go before this row, or behind it.
    pub target: u32,
    pub after: bool,
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct RenameRows {
    #[serde(flatten)]
    pub rows: OfRows,
    pub name: String,
    /// When the Edit dialog changed both values, apply and undo them together.
    #[ts(optional)]
    pub id: Option<String>,
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct SetRowId {
    #[serde(flatten)]
    pub rows: OfRows,
    /// As it was typed.
    pub id: String,
}

fn views(project: &Project, (): ()) -> Result<Vec<ViewInfo>> {
    let (views, banks) = (project.parts.get::<ParamViews>()?, project.parts.get::<ParamBanks>()?);
    let info = |(number, view): (u32, &super::ParamView)| ViewInfo {
        view: number,
        active: number == views.active(),
        shown: match view.stay() {
            Some(stay) => banks.stay_param(stay.0).map(|stay| stay.name.clone()),
            None => view.param().and_then(|doc| banks.doc(doc)).map(|doc| doc.name.clone()),
        },
    };
    Ok(views.open_views().map(info).collect())
}

fn state(project: &Project, args: OfView) -> Result<ViewState> {
    let view = project.parts.get::<ParamViews>()?.get(args.view)?;
    let banks = project.parts.get::<ParamBanks>()?;
    let stay = view.stay().and_then(|stay| banks.stay_param(stay.0));
    Ok(ViewState {
        view: args.view,
        param: view.param(),
        param_name: view.param().and_then(|doc| banks.doc(doc)).map(|doc| doc.name.clone()),
        stay: stay.map(|stay| ShownStay { doc: stay.id, name: stay.name.clone(), object: stay.uid }),
        active_row: view.active_row(),
        selected_count: view.rows().len(),
        compare_row: view.compare_row().filter(|row| banks.find(*row).is_some()),
        compare_field: view.compare_field(),
        row_search: view.row_search().to_owned(),
        field_search: view.field_search().to_owned(),
        can_go_back: view.can_go_back(),
        version: project.version(),
        docs: view.param().into_iter().chain(view.stay()).collect(),
    })
}

fn select_param(project: &mut Project, args: SelectParam) -> Result<()> {
    let banks = project.parts.get::<ParamBanks>()?;
    let is_primary = |doc: DocId| project.documents().is_open(doc);
    let is_stay = banks.stay_param(args.param.0).is_some();
    if !is_primary(args.param) || !is_stay && banks.doc(args.param).is_none() {
        return Err(no_param());
    }
    ParamViews::update(project, args.view, |view| match is_stay {
        true => view.select_stay(args.param),
        false => view.select_param(args.param),
    })?;
    ParamViews::activate(project, args.view)
}

fn select_rows(project: &mut Project, args: SelectRows) -> Result<()> {
    let view = project.parts.get::<ParamViews>()?.get(args.view)?;
    let Some(doc) = view.param() else { return Ok(()) };
    let doc = project.parts.get::<ParamBanks>()?.doc(doc).ok_or_else(no_param)?;
    let rows: Vec<_> = args.rows.iter().copied().filter(|row| doc.index(*row).is_some()).collect();
    // The rows that were meant are gone, which isn't the wish to select nothing
    if rows.is_empty() && !args.rows.is_empty() {
        return Err(no_row());
    }
    ParamViews::update(project, args.view, |view| view.select(&rows, args.mode, args.active))
}

fn search(project: &mut Project, args: Search) -> Result<()> {
    if let Some(param) = args.param {
        let view = project.parts.get::<ParamViews>()?.get(args.view)?;
        if view.param() != Some(param) || view.stay().is_some() {
            return Ok(());
        }
    }
    ParamViews::update(project, args.view, |view| {
        if let Some(text) = args.rows {
            view.set_row_search(text);
        }
        if let Some(text) = args.fields {
            view.set_field_search(text);
        }
    })
}

fn doc_of(project: &Project, param: DocId) -> Result<&ParamDoc> {
    let doc = project.parts.get::<ParamBanks>()?.doc(param);
    doc.filter(|doc| project.documents().is_open(doc.id)).ok_or_else(no_param)
}

/// The rows of one param. `None` when nothing is selected, or what is selected isn't shown.
fn rows_of(project: &Project, args: &OfRows) -> Result<Option<(DocId, Vec<u32>)>> {
    let banks = project.parts.get::<ParamBanks>()?;
    if let Some(rows) = &args.rows {
        let there: Vec<_> = rows.iter().copied().filter(|row| banks.find(*row).is_some()).collect();
        let doc = there.first().and_then(|row| banks.doc_of(*row));
        return match doc {
            Some(doc) if there.iter().all(|row| banks.doc_of(*row) == Some(doc)) => Ok(Some((doc, there))),
            Some(_) => Err(AppError::invalid("The rows are of several params")),
            None if rows.is_empty() => Ok(None),
            None => Err(no_row()),
        };
    }
    let view = project.parts.get::<ParamViews>()?.get(args.view)?;
    let param = view.param().filter(|_| view.stay().is_none() && !view.rows().is_empty());
    Ok(param.map(|param| (param, view.rows().to_vec())))
}

fn boxed<A: Action + 'static>(action: Option<A>) -> Option<Box<dyn Action>> {
    action.map(|action| Box::new(action) as Box<dyn Action>)
}

fn run(project: &mut Project, action: Option<Box<dyn Action>>) -> Result<Option<Changes>> {
    action.map(|action| project.execute(HISTORY, action)).transpose()
}

/// Null when there is nothing to do.
fn with_rows(
    project: &mut Project,
    args: &OfRows,
    action: impl FnOnce(&Project, &ParamDoc, &[u32]) -> Result<Option<Box<dyn Action>>>,
) -> Result<Option<Changes>> {
    // Before the action is made, or it takes a value that is only shown for the old one
    project.take_back()?;
    let Some((doc, rows)) = rows_of(project, args)? else { return Ok(None) };
    let action = action(project, doc_of(project, doc)?, &rows)?;
    run(project, action)
}

fn row_id(project: &Project, text: &str) -> Result<Value> {
    let words = project.shared.get::<Localization>();
    let rules = InputRules::of(&project.shared.get::<Settings>(), None);
    parse_field(&ParamField::Id, text, rules, &words)
}

fn set(project: &mut Project, args: &OfRows, fields: &[(ParamField, Value)]) -> Result<Option<Changes>> {
    with_rows(project, args, |project, _, rows| {
        let edits = rows.iter().flat_map(|&row| {
            fields.iter().map(move |(field, value)| FieldEdit { row, field: *field, value: value.clone() })
        });
        Ok(boxed(SetFields::new(project, edits.collect())?))
    })
}

fn add(project: &mut Project, args: AddRow) -> Result<Option<Changes>> {
    project.take_back()?;
    let view = project.parts.get::<ParamViews>()?.get(args.view)?;
    let Some(doc) = view.param().filter(|_| view.stay().is_none()) else { return Ok(None) };
    let doc = doc_of(project, doc)?;
    let id = match &args.id {
        Some(text) => {
            let words = project.shared.get::<Localization>();
            parse_field(&ParamField::Id, text, InputRules::default(), &words)?.to_i32()?
        }
        None => view.active_row().and_then(|row| doc.index(row)).map_or(0, |index| doc.param().rows()[index].id),
    };
    let mut row = doc.param().new_row(id, None);
    for column in doc.param().columns() {
        let default = doc.param().field(column).and_then(|field| convert_default_value(field).ok());
        if let Some(default) = default {
            // One that doesn't fit leaves 0
            let _ = column.write(&mut row.data, doc.param().big_endian, &default);
        }
    }
    let action =
        InsertRows::new(doc.id, vec![row], Place::ById(IfTaken::Next(1)), NewNames::Suffix).selected_in(args.view);
    run(project, Some(Box::new(action)))
}

fn duplicate_options(project: &Project, args: OfView) -> Result<DuplicateOptions> {
    let view = project.parts.get::<ParamViews>()?.get(args.view)?;
    let Some(doc) = view.param() else { return Ok(DuplicateOptions { fields: Vec::new(), targets: Vec::new() }) };
    let doc = doc_of(project, doc)?;
    let target = |doc: &ParamDoc| Target { param: doc.id, name: doc.name.clone() };
    Ok(DuplicateOptions {
        fields: reference_fields(project, doc)?,
        targets: duplicate_targets(project, doc)?.into_iter().map(target).collect(),
    })
}

fn paste(project: &mut Project, args: PasteRows) -> Result<Option<Changes>> {
    project.take_back()?;
    let action = Clipboard::paste(project, args.view, &args.place)?;
    let action = if args.select { action.selected_in(args.view) } else { action };
    run(project, Some(Box::new(action)))
}

fn sort(project: &mut Project, args: OfView) -> Result<Option<Changes>> {
    project.take_back()?;
    let Some(doc) = project.parts.get::<ParamViews>()?.get(args.view)?.param() else { return Ok(None) };
    let doc = doc_of(project, doc)?;
    let name = doc.name.clone();
    let changes = run(project, boxed(ReorderRows::sorted(project, doc)))?;
    if changes.is_some() {
        let words = project.shared.get::<Localization>();
        tracing::info!("{}", words.format("PARAM_RowSort_Log_Sort_Rows", &[&name]));
    }
    Ok(changes)
}

fn no_param() -> AppError {
    AppError::not_found("The param isn't open any more")
}

fn no_row() -> AppError {
    AppError::not_found("The row isn't there any more")
}
