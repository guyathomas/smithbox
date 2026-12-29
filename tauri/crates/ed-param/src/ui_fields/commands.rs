use sb_contract::event::{ViewChange, ViewChanged};
use sb_contract::{AppError, Changes, DocId, Event, Project, Registry, Result, Target};
use sb_core::app_host;
use sb_edit::Edit;
use sb_settings::{Localization, Settings};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::fields::{Fields, Item};
use super::provider::{field_at, fields_named, pins, reset, Object, ROW, STAY};
use super::search::{self, StaySearches};
use crate::assets::ParamAssets;
use crate::bank::{ParamBanks, ParamDoc};
use crate::edit_core::{ParamField, ParamViews, SetFields, HISTORY};

pub fn register(r: &mut Registry) {
    r.query("param/fields/panel", panel);
    r.edit("param/fields/search-stay", search_stay);
    r.edit("param/fields/pin", pin);
    r.edit("param/fields/reset", reset_fields);
    r.edit("param/fields/compare", compare);
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "FieldsOf")]
pub struct Of {
    pub view: u32,
}

/// What the panel shows beside the values. It changes with every `view-changed` of the view, with its `docs` and with the
/// settings.
#[derive(Debug, Clone, Default, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct FieldsPanel {
    /// For the grid. Null when no row is active.
    pub target: Option<Target>,
    /// The name of the param or stay param.
    pub param: Option<String>,
    /// The search box belongs to this document, also while the selection changes.
    pub doc: Option<DocId>,
    pub reveal: Option<RevealField>,
    pub is_stay: bool,
    pub search: String,
    /// Why the search doesn't work. Then every field is shown.
    pub search_error: Option<String>,
    /// How many fields pass the search.
    pub found: usize,
    pub total: usize,
    /// What to know about the param, such as that the game doesn't read it.
    pub notice: Option<String>,
    /// The names of the pinned fields.
    pub pins: Vec<String>,
    /// How many of the selected rows the game has too, for a reset.
    pub resettable: usize,
    pub compare_field: Option<String>,
    pub version: u32,
    pub docs: Vec<DocId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct RevealField {
    pub request: u32,
    pub path: String,
    /// Only this group has to be expanded to show the field.
    pub group: Option<String>,
}

fn panel(project: &Project, args: Of) -> Result<FieldsPanel> {
    let banks = project.parts.get::<ParamBanks>()?;
    let view = project.parts.get::<ParamViews>()?.get(args.view)?;
    let stay = view.stay().and_then(|stay| banks.stay_param(stay.0));
    let mut panel = FieldsPanel {
        is_stay: stay.is_some(),
        doc: view.stay().or_else(|| view.param()),
        version: project.version(),
        docs: view.param().into_iter().chain(view.stay()).collect(),
        ..FieldsPanel::default()
    };
    let doc = view.param().and_then(|param| banks.doc(param));
    panel.param = stay.map(|stay| stay.name.clone()).or_else(|| doc.map(|doc| doc.name.clone()));
    let id = match stay {
        Some(stay) => stay.uid,
        None => match view.active_row() {
            Some(row) => row,
            None => return Ok(panel),
        },
    };
    // The row can have gone in the edit that made the page ask
    let Ok(object) = Object::find(banks, id) else { return Ok(panel) };
    let source = if panel.is_stay { STAY } else { ROW };
    panel.target = Some(Target { source: source.to_owned(), objects: vec![id], view: Some(args.view) });

    let settings = project.shared.get::<Settings>();
    let words = project.shared.get::<Localization>();
    let assets = project.parts.get::<ParamAssets>()?;
    let fields = Fields::new(assets, &settings.param_editor, &words, object.def()?, object.columns());
    let found = search::run(project, args.view, &fields, id, &object)?;
    panel.search = search::text_of(project, args.view, &object)?;
    panel.search_error = found.error;
    panel.found = found.count;
    panel.total = fields.columns.len();
    if let Object::Row(doc, _) = object {
        if let Some((request, _, path)) = view.field_reveal.as_ref().filter(|(_, row, _)| *row == id) {
            let game = app_host::descriptor(project)?.project_type;
            let mut heading = None;
            for item in fields.arrange(game, &found.shown, &[], &|_| String::new()) {
                match item {
                    Item::Heading { path, .. } => heading = Some(path),
                    Item::Field { column, depth } if fields.paths[column] == *path => {
                        panel.reveal = Some(RevealField {
                            request: *request,
                            path: path.clone(),
                            group: if depth == 0 { None } else { heading },
                        });
                        break;
                    }
                    _ => {}
                }
            }
        }
        let notice = fields.meta.map(|meta| meta.notice.as_str()).filter(|notice| !notice.is_empty());
        panel.notice = notice.map(|notice| words.get(notice).to_owned());
        panel.pins = pins(project, &doc.name)?;
        if settings.param_editor.Param_PinGroups_ShowOnlyPinnedFields {
            panel.found = fields.pinned(&panel.pins, &found.shown).len();
        }
        panel.resettable = view.rows().iter().filter(|row| banks.vanilla_row(**row).is_some()).count();
        let field = view.compare_field().and_then(|field| object.def().ok()?.fields.get(field as usize));
        panel.compare_field = field.map(|field| field.internal_name.clone());
    }
    Ok(panel)
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "SearchStayFields")]
pub struct SearchStay {
    pub view: u32,
    #[ts(optional)]
    pub param: Option<DocId>,
    pub text: String,
}

/// The search for the fields of a row is `param/view/search`.
fn search_stay(project: &mut Project, args: SearchStay) -> Result<()> {
    let view = project.parts.get::<ParamViews>()?.get(args.view)?;
    if args.param.is_some() && args.param != view.stay() {
        return Ok(());
    }
    project.parts.get_or_default::<StaySearches>().0.insert(args.view, args.text);
    changed(project, args.view);
    Ok(())
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct PinFields {
    /// The name of the param.
    pub param: String,
    pub change: PinChange,
}

/// A field is given by its name.
#[derive(Debug, Clone, Deserialize, TS)]
#[serde(tag = "kind")]
pub enum PinChange {
    Pin {
        field: String,
    },
    Unpin {
        field: String,
    },
    Up {
        field: String,
    },
    Down {
        field: String,
    },
    /// All fields of the param.
    Clear,
    /// The pinned fields of every param.
    ClearAll,
}

fn pin(project: &mut Project, args: PinFields) -> Result<()> {
    app_host::edit_descriptor(project, |descriptor| {
        let all = &mut descriptor.pinned_fields;
        if let PinChange::ClearAll = args.change {
            return all.clear();
        }
        let pins = all.entry(args.param.clone()).or_default();
        let place = |field: &String| pins.iter().position(|pin| pin == field);
        match &args.change {
            PinChange::Pin { field } if place(field).is_none() => pins.push(field.clone()),
            PinChange::Unpin { field } => pins.retain(|pin| pin != field),
            PinChange::Up { field } => {
                if let Some(place) = place(field).filter(|place| *place > 0) {
                    pins.swap(place, place - 1);
                }
            }
            PinChange::Down { field } => {
                if let Some(place) = place(field).filter(|place| place + 1 < pins.len()) {
                    pins.swap(place, place + 1);
                }
            }
            PinChange::Clear => pins.clear(),
            PinChange::Pin { .. } | PinChange::ClearAll => {}
        }
        if pins.is_empty() {
            all.shift_remove(&args.param);
        }
    })?;
    let views: Vec<_> = project.parts.get::<ParamViews>()?.open_views().map(|(view, _)| view).collect();
    for view in views {
        changed(project, view);
    }
    Ok(())
}

fn changed(project: &Project, view: u32) {
    let editor = HISTORY.editor.to_owned();
    project.emit(Event::ViewChanged(ViewChanged { project: project.id, editor, view, change: ViewChange::Filter }));
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct CompareField {
    pub view: u32,
    /// The name of the param that the view had when the user chose this.
    pub param: String,
    /// Null for none.
    pub path: Option<String>,
}

/// The list of rows shows the values of this field.
fn compare(project: &mut Project, args: CompareField) -> Result<()> {
    let doc = doc_of(project, args.view, &args.param)?;
    let row = project.parts.get::<ParamViews>()?.get(args.view)?.active_row();
    let object = row.and_then(|row| doc.index(row)).map(|index| Object::Row(doc, index));
    let field = match (&args.path, object) {
        (Some(path), Some(object)) => match field_at(&object, path)? {
            ParamField::Column(column) => Some(column.field_index() as u32),
            _ => return Err(AppError::invalid("Only fields can be compared")),
        },
        _ => None,
    };
    ParamViews::update(project, args.view, |view| view.set_compare_field(field))
}

/// The param of a view, when it is still this one.
fn doc_of<'a>(project: &'a Project, view: u32, param: &str) -> Result<&'a ParamDoc> {
    let view = project.parts.get::<ParamViews>()?.get(view)?;
    let banks = project.parts.get::<ParamBanks>()?;
    let doc = view.param().filter(|_| view.stay().is_none()).and_then(|param| banks.doc(param));
    doc.filter(|doc| doc.name == param).ok_or_else(|| AppError::conflict("Another param is shown now"))
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct ResetFields {
    pub view: u32,
    /// The name of the param that the view had when the user chose this.
    pub param: String,
    pub path: String,
}

/// Puts the game's value into a field of every selected row that the game has too.
fn reset_fields(project: &mut Project, args: ResetFields) -> Result<Option<Changes>> {
    // First, or a value that a drag only shows counts as the old one
    project.take_back()?;
    let banks = project.parts.get::<ParamBanks>()?;
    let view = project.parts.get::<ParamViews>()?.get(args.view)?;
    let doc = doc_of(project, args.view, &args.param)?;
    let rows: Vec<_> = view.rows().iter().filter_map(|row| Some((*row, Object::Row(doc, doc.index(*row)?)))).collect();
    let Some((_, first)) = rows.first() else { return Ok(None) };
    let fields = fields_named(first, &args.path)?;
    let edits = reset(banks, rows.iter().copied(), &fields);
    let Some(action) = SetFields::new(project, edits)? else { return Ok(None) };
    project.execute(HISTORY, Box::new(action)).map(Some)
}
