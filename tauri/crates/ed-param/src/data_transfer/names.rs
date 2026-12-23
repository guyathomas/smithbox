//! The names of rows from files and to files: `RowNameHelper.cs`, `ParamRowNameTool.cs`.

use std::collections::{HashMap, HashSet};
use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use indexmap::IndexMap;
use sb_contract::{AppError, DocId, Project, Registry, Result, TaskContext};
use sb_edit::Edit;
use sb_params::{parse_integer, Value};
use sb_project::project_model::ProjectModel;
use sb_project::vfs::Text;
use sb_settings::json::{self, Encoder};
use sb_settings::localization::Argument;
use sb_settings::{Assets, Localization, Settings};
use serde::Deserialize;
use ts_rs::TS;

use super::csv::Record;
use super::import::name_of;
use super::{csv, doc_of, files, note, step, FileProblem, TransferReport};
use crate::assets::{read_json, ParamAssets, RowNameEntry, RowNames};
use crate::bank::{ParamBanks, ParamDoc};
use crate::edit_core::{FieldEdit, ParamField, SetFields, HISTORY};
use crate::ui_fields::fields::{ID, NAME};

pub(super) fn register(r: &mut Registry) {
    r.task("param/names/import", import);
    r.task("param/names/export", export);
}

/// An export makes this folder in the one that the user picked.
const FOLDER: &str = "Row Name Export";

#[derive(Debug, Clone, Deserialize, TS)]
pub struct ImportNames {
    /// Null for every param.
    pub param: Option<DocId>,
    pub from: NamesFrom,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[serde(tag = "kind")]
pub enum NamesFrom {
    /// The names that come with the program, in one of the languages of `param/names/panel`.
    App { language: String },
    /// `<Param>.json` in this folder, or in the folder that an export made in it.
    Json { folder: String },
    /// One file with an ID and a name in each line, for one param. The setting `Param_Import_Delimiter` is between
    /// them, unless there is a header.
    Csv { file: String },
    /// `<Param>.txt` in this folder, as old versions wrote them: the n-th line is for the n-th row.
    Text { folder: String },
}

/// The params to name, copied for work outside of the lock.
struct Job {
    docs: Vec<ParamDoc>,
    is_one: bool,
    version: u32,
    settings: Arc<Settings>,
    words: Arc<Localization>,
    report: TransferReport,
    counts: Counts,
}

/// What to say about the lines of the files.
#[derive(Default)]
struct Counts {
    /// Lines without an ID.
    skipped: usize,
    /// IDs that the param doesn't have.
    missing: usize,
    /// Names beyond the rows with their ID, or beyond all rows.
    unused: usize,
    /// Lines with another ID than the row in their place.
    shifted: usize,
}

/// New names for the rows of a param, by their index.
type Names = Vec<(usize, String)>;

fn import(cx: TaskContext, args: ImportNames) -> Result<TransferReport> {
    let mut job = Job::new(&cx, args.param)?;
    let is_own = matches!(args.from, NamesFrom::App { .. });
    let names = match &args.from {
        NamesFrom::App { language } => job.app_names(&cx, language)?,
        NamesFrom::Json { folder } => job.json_files(&cx, Path::new(folder))?,
        NamesFrom::Csv { file } => job.csv_file(Path::new(file))?,
        NamesFrom::Text { folder } => job.text_files(&cx, Path::new(folder))?,
    };
    let only_empty = job.settings.param_editor.Param_RowNameImport_ReplaceEmptyNamesOnly;
    let mut edits = Vec::new();
    let mut params = HashSet::new();
    let mut lost = 0;
    for (at, names) in names {
        let doc = &job.docs[at];
        for (row, name) in names {
            let old = name_of(doc.param(), row);
            if name == old || only_empty && !old.is_empty() || is_own && name.is_empty() {
                continue;
            }
            lost += usize::from(name.is_empty());
            params.insert(doc.id);
            edits.push(FieldEdit { row: doc.row_uid(row), field: ParamField::Name, value: Value::Text(name) });
        }
    }
    let words = job.words.clone();
    let one = job.docs.first().filter(|_| job.is_one).map(|doc| doc.name.clone()).unwrap_or_default();
    let mut report = job.report;
    report.changed = edits.len();
    report.message = match job.is_one {
        true => words.format("PARAM_RowNames_Changed_In_Param", &[&report.changed, &one]),
        false => words.format("PARAM_RowNames_Changed_In_Params", &[&report.changed, &params.len()]),
    };
    note(&mut report.notes, &words, "PARAM_RowNames_Names_Lost", lost);
    note(&mut report.notes, &words, "PARAM_DataTransfer_Lines_Skipped", job.counts.skipped);
    note(&mut report.notes, &words, "PARAM_RowNames_Missing_IDs", job.counts.missing);
    note(&mut report.notes, &words, "PARAM_RowNames_Without_Row", job.counts.unused);
    note(&mut report.notes, &words, "PARAM_RowNames_Shifted_Lines", job.counts.shifted);
    let version = job.version;
    // Copies of the params make the edit copy them too
    drop(job.docs);
    cx.edit(|project| {
        project.take_back()?;
        params.iter().try_for_each(|doc| project.check_version(*doc, version))?;
        let Some(action) = SetFields::new(project, edits)? else { return Ok(()) };
        let action = action.described(step(&words, "PARAM_RowNames_Step_Import", &one));
        project.execute(HISTORY, Box::new(action))?;
        Ok(())
    })?;
    Ok(report.logged())
}

impl Job {
    fn new(cx: &TaskContext, param: Option<DocId>) -> Result<Self> {
        cx.title(cx.shared().get::<Localization>().get("PARAM_RowNames_Step_Import"));
        cx.edit(|project| {
            project.take_back()?;
            let docs = match param {
                Some(param) => vec![doc_of(project, param)?.clone()],
                None => project.parts.get::<ParamBanks>()?.primary.docs().cloned().collect(),
            };
            Ok(Self {
                docs,
                is_one: param.is_some(),
                version: project.version(),
                settings: project.shared.get::<Settings>(),
                words: project.shared.get::<Localization>(),
                report: TransferReport::default(),
                counts: Counts::default(),
            })
        })
    }

    /// The param with a name, as an index. A file for another param than the one to name isn't worth a word.
    fn param(&mut self, name: &str, file: &str) -> Option<usize> {
        let found = self.docs.iter().position(|doc| doc.name.eq_ignore_ascii_case(name));
        if found.is_none() && !self.is_one {
            self.report.files.push(FileProblem::no_param(file, &self.words));
        }
        found
    }

    /// For one param there has to be a file.
    fn needs_file(&self, found: bool, extension: &str, folder: &Path) -> Result<()> {
        match self.docs.first().filter(|_| self.is_one && !found && self.report.files.is_empty()) {
            None => Ok(()),
            Some(doc) => {
                let file = folder.join(format!("{}.{extension}", doc.name)).display().to_string();
                Err(AppError::invalid(self.words.format("PARAM_RowNames_Failed_To_Find_Row_Name_Dir", &[&file])))
            }
        }
    }

    fn app_names(&mut self, cx: &TaskContext, language: &str) -> Result<Vec<(usize, Names)>> {
        let (game, folder) = cx.read(|project| {
            let languages = &project.parts.get::<ParamAssets>()?.row_name_languages;
            let folder = languages.iter().find(|other| other.name == language).map(|language| language.folder.clone());
            Ok((project.parts.get::<ProjectModel>()?.descriptor.project_type, folder))
        })?;
        let missing =
            || AppError::invalid(self.words.format("PARAM_RowNames_Failed_To_Find_Row_Name_Dir", &[&language]));
        let folder = folder.ok_or_else(missing)?;
        let words = self.words.clone();
        let text: Text = Arc::new(move |key, arguments| {
            let arguments: Vec<_> = arguments.iter().map(|argument| argument as &dyn Argument).collect();
            words.format(key, &arguments)
        });
        let param = self.docs.first().filter(|_| self.is_one).map(|doc| doc.name.clone());
        let assets = Assets::path("PARAM");
        let (names, warnings) = ParamAssets::read_row_names(game, &assets, &folder, param.as_deref(), &text);
        for warning in warnings {
            let error = AppError::invalid(warning.message);
            self.report.files.push(FileProblem::failed(&*folder, &error));
        }
        self.needs_file(!names.is_empty(), "json", Path::new(&folder))?;
        // They are for other versions of the game too, so names without a row aren't worth a word
        let mut counts = Counts::default();
        let docs = self.docs.iter().enumerate();
        Ok(docs.filter_map(|(at, doc)| Some((at, by_id(doc, names.get(&doc.name)?, &mut counts)))).collect())
    }

    fn json_files(&mut self, cx: &TaskContext, folder: &Path) -> Result<Vec<(usize, Names)>> {
        let mut paths = files::files_in(folder, "json", &self.words)?;
        if paths.is_empty() && folder.join(FOLDER).is_dir() {
            paths = files::files_in(&folder.join(FOLDER), "json", &self.words)?;
        }
        let mut found = Vec::new();
        self.each_file(cx, &paths, |job, path, file| {
            let words = &job.words;
            let read = files::read_text(path, words).and_then(|text| read_json::<RowNames>(text.as_bytes()));
            let names = read.map_err(|error| AppError {
                message: format!(
                    "{} {}",
                    words.format("PARAM_RowNames_Failed_to_Load_Row_Name_Import", &[&file]),
                    error.message
                ),
                ..error
            })?;
            let name = if names.name.is_empty() { files::stem(path) } else { names.name.clone() };
            if let Some(at) = job.param(&name, file) {
                job.check_first(&found, at)?;
                found.push((at, by_id(&job.docs[at], &names, &mut job.counts)));
            }
            Ok(())
        })?;
        self.needs_file(!found.is_empty(), "json", folder)?;
        Ok(found)
    }

    fn text_files(&mut self, cx: &TaskContext, folder: &Path) -> Result<Vec<(usize, Names)>> {
        let paths = files::files_in(folder, "txt", &self.words)?;
        let mut found = Vec::new();
        self.each_file(cx, &paths, |job, path, file| {
            let Some(at) = job.param(&files::stem(path), file) else { return Ok(()) };
            job.check_first(&found, at)?;
            let text = files::read_text(path, &job.words)?;
            found.push((at, by_line(&job.docs[at], &text, &mut job.counts)));
            Ok(())
        })?;
        self.needs_file(!found.is_empty(), "txt", folder)?;
        Ok(found)
    }

    fn csv_file(&mut self, path: &Path) -> Result<Vec<(usize, Names)>> {
        let doc = self.docs.first().filter(|_| self.is_one);
        let doc = doc.ok_or_else(|| AppError::invalid(self.words.get("PARAM_CSV_No_Param_Selected")))?;
        let text = files::read_text(path, &self.words)?;
        let delimiter = &self.settings.param_editor.Param_Import_Delimiter;
        let lines = lines_of(&text, delimiter, &self.words, &mut self.counts)?;
        Ok(vec![(0, by_lines(doc, lines, &mut self.counts))])
    }

    /// One that fails doesn't stop the others.
    fn each_file(
        &mut self,
        cx: &TaskContext,
        paths: &[PathBuf],
        mut read: impl FnMut(&mut Self, &Path, &str) -> Result<()>,
    ) -> Result<()> {
        for (at, path) in paths.iter().enumerate() {
            cx.progress(at, paths.len())?;
            let file = files::file_name(path);
            if self.is_one && !self.docs.iter().any(|doc| doc.name.eq_ignore_ascii_case(&files::stem(path))) {
                continue;
            }
            if let Err(error) = read(self, path, &file) {
                self.report.files.push(FileProblem::failed(file, &error));
            }
        }
        Ok(())
    }

    fn check_first(&self, found: &[(usize, Names)], at: usize) -> Result<()> {
        if found.iter().any(|(other, _)| *other == at) {
            let name = &self.docs[at].name;
            return Err(AppError::invalid(self.words.format("PARAM_DataTransfer_Second_File", &[name])));
        }
        Ok(())
    }
}

/// The n-th name of an ID is for the n-th row with it. Of an ID that is there twice the first one counts.
fn by_id(doc: &ParamDoc, names: &RowNames, counts: &mut Counts) -> Names {
    let mut seen = HashSet::new();
    let mut found = Vec::new();
    for RowNameEntry { id, entries, .. } in &names.entries {
        let is_first = seen.insert(*id);
        let rows = doc.rows_with_id(*id);
        if rows.len() == 0 {
            counts.missing += usize::from(is_first);
            continue;
        }
        let (used, unused) = entries.split_at(if is_first { rows.len().min(entries.len()) } else { 0 });
        counts.unused += named(unused);
        found.extend(rows.zip(used.iter().cloned()));
    }
    found
}

/// How many of them aren't empty.
fn named(names: &[String]) -> usize {
    names.iter().filter(|name| !name.is_empty()).count()
}

/// As .NET reads them: a carriage return alone ends one too.
fn lines_in(text: &str) -> impl Iterator<Item = &str> {
    text.lines().flat_map(|line| line.split('\r'))
}

/// The old text format: `^\d+\s*(.*)$`.
fn by_line(doc: &ParamDoc, text: &str, counts: &mut Counts) -> Names {
    let mut names = Vec::new();
    for (index, line) in lines_in(text).enumerate() {
        let end = line.find(|c: char| !c.is_ascii_digit()).unwrap_or(line.len());
        let (id, name) = line.split_at(end);
        let name = name.trim_start();
        if id.is_empty() {
            counts.skipped += usize::from(!line.trim().is_empty());
        } else if let Some(row) = doc.param().rows().get(index) {
            counts.shifted += usize::from(parse_integer(id).ok() != Some(row.id));
            names.push((index, name.to_owned()));
        } else {
            counts.unused += usize::from(!name.is_empty());
        }
    }
    names
}

/// What stands behind the `ID` that a header begins with. Spreadsheets can put quotes around it.
fn header_delimiter(text: &str) -> Option<char> {
    let rest = text.strip_prefix("\"ID\"").or_else(|| text.strip_prefix(ID))?;
    rest.chars().next().filter(|c| !c.is_alphanumeric() && !matches!(c, '"' | '\r' | '\n'))
}

/// The IDs and names in a CSV. With a header it is one like the export makes, also with other fields.
fn lines_of(text: &str, delimiter: &str, words: &Localization, counts: &mut Counts) -> Result<Vec<(i32, String)>> {
    let mut lines = Vec::new();
    let mut add = |id: &str, name: &str| match parse_integer(id) {
        Ok(id) => lines.push((id, name.to_owned())),
        Err(_) => counts.skipped += 1,
    };
    if let Some(delimiter) = header_delimiter(text) {
        let records = csv::read(text, delimiter, words)?;
        let place = |header: &Record| header.fields.iter().position(|field| field.text == NAME);
        let header = records.split_first().and_then(|(header, others)| Some((header.named(), place(header)?, others)));
        let missing = || AppError::invalid(words.get("PARAM_CSV_Wrong_Field_Name"));
        let (named, place, records) = header.ok_or_else(missing)?;
        for record in records {
            // One with too many values has a name that isn't in quotes, of which this would be a part
            match record.fields.get(place).filter(|_| record.stray(&named).is_none()) {
                Some(name) => add(record.text(0), name.name()),
                None => add("", ""),
            }
        }
    } else {
        let delimiter = if delimiter == "\\t" { "\t" } else { delimiter };
        for line in lines_in(text).filter(|line| !line.trim().is_empty()) {
            match line.split_once(delimiter).filter(|_| !delimiter.is_empty()) {
                Some((id, name)) => add(id, name),
                None => add("", ""),
            }
        }
    }
    Ok(lines)
}

/// One line for an ID is for all rows with it, and of several the n-th is for the n-th row.
fn by_lines(doc: &ParamDoc, lines: Vec<(i32, String)>, counts: &mut Counts) -> Names {
    let mut by_id: IndexMap<i32, Vec<String>> = IndexMap::new();
    for (id, name) in lines {
        by_id.entry(id).or_default().push(name);
    }
    let mut names = Vec::new();
    for (id, mut new) in by_id {
        let rows = doc.rows_with_id(id);
        counts.missing += usize::from(rows.len() == 0);
        if let [name] = &new[..] {
            new = vec![name.clone(); rows.len()];
        } else if rows.len() > 0 {
            counts.unused += named(new.get(rows.len()..).unwrap_or_default());
        }
        names.extend(rows.zip(new));
    }
    names
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct ExportNames {
    /// The files go into a new folder `Row Name Export` in it.
    pub folder: String,
    pub format: NamesFormat,
    /// Null for every param.
    pub param: Option<DocId>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, TS)]
pub enum NamesFormat {
    /// `<Param>.json`, which can be imported.
    Json,
    /// `<Param>.txt`, to read. It can't be imported.
    Text,
}

/// One that can't be written doesn't stop the others.
fn export(cx: TaskContext, args: ExportNames) -> Result<TransferReport> {
    let words = cx.shared().get::<Localization>();
    cx.title(words.get("PARAM_RowNames_Step_Export"));
    let folder = files::export_folder(&args.folder, &words)?.join(FOLDER);
    let docs: Vec<_> = cx.read(|project: &Project| {
        Ok(match args.param {
            Some(param) => vec![doc_of(project, param)?.clone()],
            None => project.parts.get::<ParamBanks>()?.primary.docs().cloned().collect(),
        })
    })?;
    let mut report = TransferReport::default();
    for (at, doc) in docs.iter().enumerate() {
        cx.progress(at, docs.len())?;
        let (extension, text) = match args.format {
            NamesFormat::Json => ("json", json::to_string(&names_of(doc), Encoder::Relaxed)?),
            NamesFormat::Text => ("txt", as_text(&names_of(doc))),
        };
        let file = format!("{}.{extension}", doc.name);
        if let Err(error) = files::write_text(&folder.join(&file), &text, &words) {
            report.files.push(FileProblem::failed(file, &error));
        }
    }
    let written = docs.len() - report.files.len();
    let folder = folder.display().to_string();
    report.message = words.format("PARAM_DataTransfer_Exported_Files", &[&written, &folder]);
    Ok(report.logged())
}

fn names_of(doc: &ParamDoc) -> RowNames {
    let mut names = RowNames { name: doc.name.clone(), ..RowNames::default() };
    let mut places = HashMap::new();
    for (index, row) in doc.param().rows().iter().enumerate() {
        let place = *places.entry(row.id).or_insert(names.entries.len());
        if place == names.entries.len() {
            names.entries.push(RowNameEntry { id: row.id, ..RowNameEntry::default() });
        }
        names.entries[place].entries.push(name_of(doc.param(), index).to_owned());
    }
    names
}

fn as_text(names: &RowNames) -> String {
    let mut text = format!("\n##{}", names.name);
    for entry in &names.entries {
        // Writing to a string can't fail
        let _ = write!(text, "\n{};", entry.id);
        for name in &entry.entries {
            let _ = write!(text, ";{name}");
        }
    }
    text
}
