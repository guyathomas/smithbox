//! What the pages show beside the settings.

use sb_contract::{AppError, DocId, Project, Registry, Result};
use sb_settings::Settings;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::rename::alias_type;
use super::words;
use crate::assets::{Language, ParamAssets};
use crate::bank::{Against, ParamBanks, ParamDoc};
use crate::edit_core::{OfRows, ParamView, ParamViews};
use crate::ui_fields::fields::Fields;

pub(super) fn register(r: &mut Registry) {
    r.query("param/csv/panel", csv);
    r.query("param/names/panel", names);
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "TransferOf")]
pub struct Of {
    pub view: u32,
}

/// For the export and import of CSV. It changes with every `view-changed` of the view, with its `docs` and with the
/// settings.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct CsvPanel {
    /// Null when no param is shown, or a stay param is, which has no rows.
    pub param: Option<DocId>,
    pub param_name: String,
    pub rows: usize,
    /// How many rows differ from the game's.
    pub modified: usize,
    pub selected: usize,
    /// Those that this version of the param has, in their order. The name of the row is not among them.
    pub fields: Vec<FieldChoice>,
    pub version: u32,
    pub docs: Vec<DocId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct FieldChoice {
    /// What the commands take.
    pub path: String,
    /// The name as the settings want it to be shown.
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "RowNameLanguage")]
pub struct LanguageChoice {
    /// What the import takes.
    pub name: String,
    pub label: String,
}

/// For the names of rows. It changes like [`CsvPanel`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct NamesPanel {
    /// Null when no param is shown, or a stay param is, which has no rows.
    pub param: Option<DocId>,
    pub param_name: String,
    pub selected: usize,
    /// The languages that the program has names in, for this game. Empty when it has none.
    pub languages: Vec<LanguageChoice>,
    /// The fields whose values have names in a list of aliases.
    pub alias_fields: Vec<FieldChoice>,
    /// Fields that reference other rows, directly or through a group.
    pub row_fields: Vec<FieldChoice>,
    /// Fields with a link to an FMG entry.
    pub text_fields: Vec<FieldChoice>,
    /// Whether the list can show texts of the rows themselves.
    pub row_texts: bool,
    pub version: u32,
    pub docs: Vec<DocId>,
}

/// The param of a view whose rows are shown.
fn shown(project: &Project, view: u32) -> Result<(&ParamView, Option<&ParamDoc>)> {
    let banks = project.parts.get::<ParamBanks>()?;
    let view = project.parts.get::<ParamViews>()?.get(view)?;
    let doc = view.param().filter(|_| view.stay().is_none()).and_then(|param| banks.doc(param));
    Ok((view, doc))
}

fn csv(project: &Project, args: Of) -> Result<CsvPanel> {
    let (view, doc) = shown(project, args.view)?;
    let docs = view.param().into_iter().collect();
    let panel = CsvPanel { version: project.version(), docs, ..CsvPanel::default() };
    let Some(doc) = doc else { return Ok(panel) };
    Ok(CsvPanel {
        param: Some(doc.id),
        param_name: doc.name.clone(),
        rows: doc.rows().len(),
        modified: project.parts.get::<ParamBanks>()?.changed_rows(doc.id, Against::Vanilla).len(),
        selected: view.rows().len(),
        fields: choices(project, doc, |_, _| true)?,
        ..panel
    })
}

fn names(project: &Project, args: OfRows) -> Result<NamesPanel> {
    let (view, shown) = shown(project, args.view)?;
    // A context dialog keeps the rows it was opened for even if a link navigates the view.
    let (doc, owner, selected) = if let Some(rows) = &args.rows {
        let banks = project.parts.get::<ParamBanks>()?;
        let (doc, _) = rows
            .first()
            .and_then(|row| banks.find(*row))
            .ok_or_else(|| AppError::not_found("The selected row is no longer available"))?;
        if rows.iter().skip(1).any(|row| banks.find(*row).is_none_or(|(other, _)| other.id != doc.id)) {
            return Err(AppError::invalid("The selected rows must belong to one param"));
        }
        (Some(doc), Some(doc.id), rows.len())
    } else {
        (shown, view.param(), view.rows().len())
    };
    let words = words(project);
    let choice = |language: &Language| LanguageChoice {
        name: language.name.clone(),
        label: if words.has(&language.key) { words.get(&language.key) } else { &language.name }.to_owned(),
    };
    let panel = NamesPanel {
        languages: project.parts.get::<ParamAssets>()?.row_name_languages.iter().map(choice).collect(),
        version: project.version(),
        docs: owner.into_iter().collect(),
        ..NamesPanel::default()
    };
    let Some(doc) = doc else { return Ok(panel) };
    let texts = crate::references::RowTexts::shown(project, &doc.name);
    Ok(NamesPanel {
        param: Some(doc.id),
        param_name: doc.name.clone(),
        selected,
        alias_fields: choices(project, doc, |fields, column| {
            fields.meta(column).is_some_and(|meta| alias_type(meta).is_some())
        })?,
        row_fields: choices(project, doc, |fields, column| {
            fields.meta(column).is_some_and(|meta| !meta.refs.is_empty() || meta.ref_group.is_some())
        })?,
        text_fields: choices(project, doc, |fields, column| {
            fields.meta(column).is_some_and(|meta| !meta.fmg_refs.is_empty())
        })?,
        row_texts: !texts.is_empty(),
        docs: panel.docs.iter().copied().chain(texts.docs()).collect(),
        ..panel
    })
}

fn choices(project: &Project, doc: &ParamDoc, filter: impl Fn(&Fields, usize) -> bool) -> Result<Vec<FieldChoice>> {
    let Some(def) = doc.param().applied_paramdef() else { return Ok(Vec::new()) };
    let settings = project.shared.get::<Settings>();
    let words = words(project);
    let assets = project.parts.get::<ParamAssets>()?;
    let fields = Fields::new(assets, &settings.param_editor, &words, def, doc.param().columns());
    let choice = |column: usize| FieldChoice { path: fields.paths[column].clone(), label: fields.label(column, false) };
    Ok((0..fields.columns.len()).filter(|column| filter(&fields, *column)).map(choice).collect())
}
