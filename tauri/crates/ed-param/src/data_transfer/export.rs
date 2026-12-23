//! Params as CSV: `ParamIO.GenerateCSV`, `ParamDataExportTab.cs`, `ParamDataExportMenu.cs`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Arc;

use indexmap::IndexMap;
use sb_contract::services::Platform;
use sb_contract::{AppError, DocId, Part, Project, Registry, Result, TaskContext};
use sb_settings::{Localization, Settings};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::{csv, doc_of, files, note, words, FileProblem, TransferReport};
use crate::bank::{Against, ParamBanks, ParamDoc};
use crate::edit_core::{ParamField, ParamViews};
use crate::ui_fields::fields::{paths, NAME};

pub(super) fn register(r: &mut Registry) {
    r.task("param/csv/text", text);
    r.task("param/csv/copy", copy);
    r.task("param/csv/copy-kept", copy_kept);
    r.task("param/csv/save", save);
    r.task("param/csv/save-kept", save_kept);
    r.task("param/csv/save-all", save_all);
}

/// What to export.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, TS)]
pub struct CsvSource {
    pub param: DocId,
    pub rows: CsvRows,
    pub fields: CsvFields,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, TS)]
#[serde(tag = "kind")]
pub enum CsvRows {
    All,
    /// Those that differ from the game's. A row that only has another name doesn't.
    Modified,
    /// Those that are selected in a view.
    Selected {
        view: u32,
    },
}

/// Fields are given by their paths (`param/csv/panel`), and `Name` is the name of the row.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, TS)]
#[serde(tag = "kind")]
pub enum CsvFields {
    All,
    /// In the order of the param, whatever the order here is.
    Chosen {
        name: bool,
        fields: Vec<String>,
    },
    One {
        field: String,
    },
}

/// The fields that CSV has a column for, by their names there. The first one is the name of the row.
pub(super) fn fields_of(doc: &ParamDoc, words: &Localization) -> Result<IndexMap<String, ParamField>> {
    let columns = doc.param().columns();
    let def = doc.param().applied_paramdef();
    let def = def.ok_or_else(|| AppError::unsupported(words.get("PARAM_CSV_Invalid_Data_Type_Parse")))?;
    let fields = paths(def, columns).into_iter().zip(columns.iter().copied().map(ParamField::Column));
    Ok([(NAME.to_owned(), ParamField::Name)].into_iter().chain(fields).collect())
}

/// A part of a param, copied so that it can be written outside of the lock.
struct Export {
    doc: ParamDoc,
    /// The indices of the rows.
    rows: Vec<usize>,
    /// How many of them are there only because a row behind them has their ID.
    before: usize,
    fields: Vec<(String, ParamField)>,
    delimiter: char,
}

impl Export {
    fn new(project: &Project, source: &CsvSource) -> Result<Self> {
        let words = words(project);
        let doc = doc_of(project, source.param)?;
        let mut rows: BTreeSet<_> = rows_of(project, doc, source.rows)?.into_iter().collect();
        let wanted = rows.len();
        // The last one of each ID. Thousands of rows can have the same
        let last: BTreeMap<_, _> = rows.iter().map(|row| (doc.param().rows()[*row].id, *row)).collect();
        for (id, row) in last {
            rows.extend(doc.rows_with_id(id).take_while(|other| *other < row));
        }
        Ok(Self {
            before: rows.len() - wanted,
            rows: rows.into_iter().collect(),
            fields: chosen(fields_of(doc, &words)?, &source.fields, &words)?,
            delimiter: csv::delimiter(&project.shared.get::<Settings>().Param_Export_Delimiter, &words)?,
            doc: doc.clone(),
        })
    }

    /// `check` is asked now and then whether to go on.
    fn text(&self, check: &dyn Fn(usize) -> Result<()>) -> Result<String> {
        let mut out = String::new();
        csv::push_field(&mut out, "ID", self.delimiter);
        for (name, _) in &self.fields {
            out.push(self.delimiter);
            csv::push_field(&mut out, name, self.delimiter);
        }
        out.push('\n');
        let param = self.doc.param();
        for (at, row) in self.rows.iter().enumerate() {
            if at % 256 == 0 {
                check(at)?;
            }
            csv::push_field(&mut out, &param.rows()[*row].id.to_string(), self.delimiter);
            for (_, field) in &self.fields {
                out.push(self.delimiter);
                let text = field.value(param, *row)?.to_string();
                match field {
                    ParamField::Name => csv::push_name(&mut out, &text, self.delimiter),
                    _ => csv::push_field(&mut out, &text, self.delimiter),
                }
            }
            out.push('\n');
        }
        Ok(out)
    }

    fn notes(&self, words: &Localization) -> Vec<String> {
        let mut notes = Vec::new();
        note(&mut notes, words, "PARAM_DataTransfer_Export_Rows_Before", self.before);
        notes
    }
}

fn rows_of(project: &Project, doc: &ParamDoc, rows: CsvRows) -> Result<Vec<usize>> {
    let indices = |rows: &mut dyn Iterator<Item = &u32>| rows.filter_map(|row| doc.index(*row)).collect();
    Ok(match rows {
        CsvRows::All => (0..doc.rows().len()).collect(),
        CsvRows::Modified => {
            let modified = project.parts.get::<ParamBanks>()?.changed_rows(doc.id, Against::Vanilla);
            indices(&mut modified.iter())
        }
        CsvRows::Selected { view } => {
            let view = project.parts.get::<ParamViews>()?.get(view)?;
            if view.param() != Some(doc.id) || view.stay().is_some() {
                return Err(AppError::conflict(words(project).get("PARAM_DataTransfer_Other_Param")));
            }
            indices(&mut view.rows().iter())
        }
    })
}

fn chosen(
    mut all: IndexMap<String, ParamField>,
    fields: &CsvFields,
    words: &Localization,
) -> Result<Vec<(String, ParamField)>> {
    let wanted: Vec<_> = match fields {
        CsvFields::All => return Ok(all.into_iter().collect()),
        CsvFields::One { field } => vec![field.as_str()],
        CsvFields::Chosen { name, fields } => {
            name.then_some(NAME).into_iter().chain(fields.iter().map(String::as_str)).collect()
        }
    };
    if let Some(field) = wanted.iter().find(|field| !all.contains_key(**field)) {
        return Err(AppError::not_found(words.format("PARAM_CSV_Failed_to_Locate_Field", &[field])));
    }
    let wanted: std::collections::HashSet<_> = wanted.into_iter().collect();
    all.retain(|name, _| wanted.contains(name.as_str()));
    Ok(all.into_iter().collect())
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct CsvToText {
    pub source: CsvSource,
    /// The most bytes that the page can show.
    pub limit: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct CsvText {
    /// Null when it is longer than the limit. Then only a file or the clipboard can take it.
    pub text: Option<String>,
    /// Such a long one, for `param/csv/copy-kept` and `param/csv/save-kept`. The project has it until there is another.
    pub kept: Option<u32>,
    pub bytes: usize,
    pub rows: usize,
    pub notes: Vec<String>,
}

fn text(cx: TaskContext, args: CsvToText) -> Result<CsvText> {
    let words = cx.shared().get::<Localization>();
    cx.title(words.get("PARAM_DataTransfer_Header_Export_CSV"));
    let export = cx.read(|project| Export::new(project, &args.source))?;
    let text = export.text(&|at| cx.progress(at, export.rows.len()))?;
    let (bytes, rows, notes) = (text.len(), export.rows.len(), export.notes(&words));
    if bytes <= args.limit {
        return Ok(CsvText { text: Some(text), kept: None, bytes, rows, notes });
    }
    let (param, text) = (export.doc.name, Arc::new(text));
    let kept = cx.edit(|project| {
        let id = project.new_id();
        project.parts.insert(Kept { id, param, rows: args.source.rows, text });
        Ok(id)
    })?;
    Ok(CsvText { text: None, kept: Some(kept), bytes, rows, notes })
}

/// The last export that was too long for the page. Made again it could be another one, because the user went on.
#[derive(Clone)]
struct Kept {
    id: u32,
    /// The name of the param.
    param: String,
    rows: CsvRows,
    text: Arc<String>,
}

impl Part for Kept {}

impl Kept {
    fn get(cx: &TaskContext, id: u32) -> Result<Self> {
        cx.read(|project| {
            let kept = project.parts.get::<Self>().ok().filter(|kept| kept.id == id);
            kept.cloned().ok_or_else(|| AppError::not_found(words(project).get("PARAM_DataTransfer_Not_Kept")))
        })
    }
}

/// So that the text doesn't have to go through the page, however long it is.
fn copy(cx: TaskContext, source: CsvSource) -> Result<TransferReport> {
    let words = cx.shared().get::<Localization>();
    cx.title(words.get("PARAM_DataTransfer_Header_Export_CSV"));
    let export = cx.read(|project| Export::new(project, &source))?;
    let text = export.text(&|at| cx.progress(at, export.rows.len()))?;
    let message = to_clipboard(&cx, source.rows, &text)?;
    Ok(TransferReport { message, notes: export.notes(&words), ..TransferReport::default() }.logged())
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub struct KeptCsv {
    pub kept: u32,
}

fn copy_kept(cx: TaskContext, KeptCsv { kept }: KeptCsv) -> Result<TransferReport> {
    cx.title(cx.shared().get::<Localization>().get("PARAM_DataTransfer_Header_Export_CSV"));
    let kept = Kept::get(&cx, kept)?;
    let message = to_clipboard(&cx, kept.rows, &kept.text)?;
    Ok(TransferReport { message, ..TransferReport::default() }.logged())
}

/// Gives what to say about it.
fn to_clipboard(cx: &TaskContext, rows: CsvRows, text: &str) -> Result<String> {
    let platform = cx.shared().service::<dyn Platform>();
    let platform = platform.ok_or_else(|| AppError::unsupported("This isn't available here"))?;
    platform.write_clipboard(text)?;
    let key = match rows {
        CsvRows::All => "PARAM_DataTransfer_Saved_Selected_Param_CSV_to_Clipboard",
        CsvRows::Modified => "PARAM_DataTransfer_Saved_Modified_Rows_CSV_to_Clipboard",
        CsvRows::Selected { .. } => "PARAM_DataTransfer_Saved_Selected_Rows_CSV_to_Clipboard",
    };
    Ok(cx.shared().get::<Localization>().get(key).to_owned())
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct SaveCsv {
    pub source: CsvSource,
    pub folder: String,
    /// The name of the file, with or without `.csv`. Null or blank for the name of the param.
    pub file: Option<String>,
}

fn save(cx: TaskContext, args: SaveCsv) -> Result<TransferReport> {
    let words = cx.shared().get::<Localization>();
    cx.title(words.get("PARAM_DataTransfer_Header_Export_CSV"));
    let folder = files::export_folder(&args.folder, &words)?;
    let export = cx.read(|project| Export::new(project, &args.source))?;
    let file = files::csv_file(&folder, args.file.as_deref(), &export.doc.name, &words)?;
    let text = export.text(&|at| cx.progress(at, export.rows.len()))?;
    let message = to_file(&cx, &file, args.source.rows, &text)?;
    Ok(TransferReport { message, notes: export.notes(&words), ..TransferReport::default() }.logged())
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct SaveKeptCsv {
    pub kept: u32,
    /// The file in it is called like the param.
    pub folder: String,
}

fn save_kept(cx: TaskContext, args: SaveKeptCsv) -> Result<TransferReport> {
    let words = cx.shared().get::<Localization>();
    cx.title(words.get("PARAM_DataTransfer_Header_Export_CSV"));
    let folder = files::export_folder(&args.folder, &words)?;
    let kept = Kept::get(&cx, args.kept)?;
    let file = files::csv_file(&folder, None, &kept.param, &words)?;
    let message = to_file(&cx, &file, kept.rows, &kept.text)?;
    Ok(TransferReport { message, ..TransferReport::default() }.logged())
}

/// Gives what to say about it.
fn to_file(cx: &TaskContext, file: &Path, rows: CsvRows, text: &str) -> Result<String> {
    let words = cx.shared().get::<Localization>();
    cx.check()?;
    files::write_text(file, text, &words)?;
    let key = match rows {
        CsvRows::All => "PARAM_DataTransfer_Saved_Selected_Param_CSV_to_File",
        CsvRows::Modified => "PARAM_DataTransfer_Saved_Modified_Rows_CSV_to_File",
        CsvRows::Selected { .. } => "PARAM_DataTransfer_Saved_Selected_Rows_CSV_to_File",
    };
    Ok(words.format(key, &[&file.display().to_string()]))
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct SaveAllCsv {
    pub folder: String,
    /// Only the params that differ from the game's. Whole ones, not only the rows that do.
    pub modified: bool,
}

/// A file for each param. One that can't be written doesn't stop the others.
fn save_all(cx: TaskContext, args: SaveAllCsv) -> Result<TransferReport> {
    let words = cx.shared().get::<Localization>();
    cx.title(words.get("PARAM_DataTransfer_Header_Export_CSV"));
    let folder = files::export_folder(&args.folder, &words)?;
    let all: Vec<_> =
        cx.read(|project| Ok(project.parts.get::<ParamBanks>()?.primary.docs().map(|doc| doc.id).collect()))?;
    let docs = if args.modified { modified(&cx, all)? } else { all };
    let mut report = TransferReport::default();
    let mut written = 0;
    for (at, doc) in docs.iter().enumerate() {
        cx.progress(at, docs.len())?;
        let source = CsvSource { param: *doc, rows: CsvRows::All, fields: CsvFields::All };
        let export = cx.read(|project| Export::new(project, &source))?;
        cx.message(&export.doc.name);
        let file = files::csv_file(&folder, None, &export.doc.name, &words)?;
        let text = export.text(&|_| cx.check())?;
        match files::write_text(&file, &text, &words) {
            Ok(()) => written += 1,
            Err(error) => report.files.push(FileProblem::failed(files::file_name(&file), &error)),
        }
    }
    report.message = words.format("PARAM_DataTransfer_Exported_Files", &[&written, &folder.display().to_string()]);
    Ok(report.logged())
}

/// The params with rows that changed, are new or are gone, and those that the game doesn't have.
fn modified(cx: &TaskContext, mut docs: Vec<DocId>) -> Result<Vec<DocId>> {
    ParamBanks::refresh_diffs(cx, &docs)?;
    cx.read(|project| {
        let banks = project.parts.get::<ParamBanks>()?;
        docs.retain(|doc| {
            let vanilla = banks.doc(*doc).and_then(|doc| banks.vanilla.get(&doc.name));
            vanilla.is_none_or(|vanilla| {
                !banks.changed_rows(*doc, Against::Vanilla).is_empty()
                    || !banks.changed_rows(vanilla.id, Against::Project).is_empty()
            })
        });
        Ok(docs)
    })
}
