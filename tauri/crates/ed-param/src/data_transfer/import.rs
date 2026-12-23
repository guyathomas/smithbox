//! Params from CSV: `ParamIO.ApplyCSV` and `ApplySingleCSV`, `ParamDataImportTab.cs`, `ParamDataImportMenu.cs`.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use indexmap::IndexMap;
use sb_contract::{Action, AppError, Description, DocId, Project, Registry, Result, TaskContext};
use sb_edit::{Compound, Edit};
use sb_params::paramdef::DefType;
use sb_params::{parse_integer, DetachedRow, Param, Value};
use sb_settings::{Localization, Settings};
use serde::Deserialize;
use ts_rs::TS;

use super::csv::{self, Field, Record};
use super::export::fields_of;
use super::{doc_of, files, note, step, words, FileProblem, TransferReport};
use crate::bank::{ParamBanks, ParamDoc};
use crate::edit_core::{
    integer_range, parse_field, FieldEdit, InputRules, InsertRows, NewNames, ParamField, Place, SetFields, HISTORY,
};
use crate::ui_fields::fields::{ID, NAME};

pub(super) fn register(r: &mut Registry) {
    r.task("param/csv/import", import);
    r.task("param/csv/import-folder", import_folder);
}

/// Where the values of a CSV go.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, TS)]
#[serde(tag = "kind")]
pub enum CsvInto {
    /// The fields that its header names. The settings `Param_CSV_…` say what happens with rows that are there already.
    All,
    #[serde(rename_all = "camelCase")]
    One {
        /// The path of a field, or `Name`.
        field: String,
        /// Leave out lines whose row the param doesn't have, instead of failing.
        #[serde(default)]
        ignore_missing_rows: bool,
        /// For names: only of rows without one.
        #[serde(default)]
        only_empty_names: bool,
        /// For names: only of rows that are called as in the game.
        #[serde(default)]
        only_vanilla_names: bool,
        /// Leave out lines that aren't understood, instead of failing.
        #[serde(default)]
        skip_invalid_lines: bool,
    },
}

/// The settings `Param_CSV_…`.
#[derive(Debug, Clone, Copy)]
struct Rules {
    ignore_existing: bool,
    append: bool,
    replace: bool,
}

/// All that is needed to read a CSV for a param outside of the lock.
pub struct CsvImport {
    doc: ParamDoc,
    vanilla: Option<ParamDoc>,
    into: CsvInto,
    delimiter: char,
    rules: Rules,
    words: Arc<Localization>,
}

/// What a CSV changes in a param.
#[derive(Debug)]
pub struct CsvChanges {
    doc: DocId,
    edits: Vec<FieldEdit>,
    rows: Vec<DetachedRow>,
    append: bool,
    message: String,
    notes: Vec<String>,
}

impl CsvImport {
    pub fn new(project: &Project, param: DocId, into: CsvInto) -> Result<Self> {
        let words = words(project);
        let doc = doc_of(project, param)?.clone();
        let settings = project.shared.get::<Settings>();
        let csv = &settings.param_editor;
        let rules = Rules {
            ignore_existing: csv.Param_CSV_Ignore_Existing_Rows,
            append: csv.Param_CSV_Append_Only,
            // The window offers it only together with the other
            replace: csv.Param_CSV_Append_Only && csv.Param_CSV_Replace_Row,
        };
        let vanilla = project.parts.get::<ParamBanks>()?.vanilla.get(&doc.name).cloned();
        let delimiter = csv::delimiter(&settings.Param_Export_Delimiter, &words)?;
        Ok(Self { doc, vanilla, into, delimiter, rules, words })
    }

    /// Reads all of the CSV before anything changes. `check` is asked now and then whether to go on.
    pub fn read(&self, text: &str, check: &dyn Fn(usize, usize) -> Result<()>) -> Result<CsvChanges> {
        let records = csv::read(text, self.delimiter, &self.words)?;
        let Some(first) = records.first() else {
            return Err(AppError::invalid(self.words.get("PARAM_CSV_Empty_File")));
        };
        // It is what users get wrong
        if let Some(other) = other_delimiter(first.text(0)) {
            return Err(self.no_header(Some(other)));
        }
        let mut changes = CsvChanges {
            doc: self.doc.id,
            edits: Vec::new(),
            rows: Vec::new(),
            append: self.rules.append,
            message: String::new(),
            notes: Vec::new(),
        };
        let fields = fields_of(&self.doc, &self.words)?;
        match &self.into {
            CsvInto::All => self.all_fields(&records, &fields, &mut changes, check)?,
            CsvInto::One { field, .. } => {
                let Some((name, field)) = fields.get_key_value(field) else {
                    return Err(self.error("PARAM_CSV_Failed_to_Locate_Field", field));
                };
                self.one_field(&records, name, *field, &mut changes, check)?;
            }
        }
        let (changed, added) = (changes.edits.len(), changes.rows.len());
        changes.message = match self.into {
            CsvInto::All => self.words.format("PARAM_CSV_Result_Effect", &[&changed, &added]),
            CsvInto::One { .. } => self.words.format("PARAM_CSV_Row_Result_Effect", &[&changed]),
        };
        Ok(changes)
    }

    fn all_fields(
        &self,
        records: &[Record],
        fields: &IndexMap<String, ParamField>,
        changes: &mut CsvChanges,
        check: &dyn Fn(usize, usize) -> Result<()>,
    ) -> Result<()> {
        let (header, records) = records.split_first().ok_or_else(|| self.no_header(None))?;
        if header.fields.len() < 2 || header.text(0) != ID {
            return Err(self.no_header(None));
        }
        let columns = self.columns(header, fields, changes)?;
        let named = header.named();
        let mut rows = Rows::of(&self.doc);
        // By the index of the row
        let mut existing: IndexMap<usize, Vec<&Record>> = IndexMap::new();
        let (mut short, mut ignored) = (0, 0);
        for (at, record) in records.iter().enumerate() {
            if at % 256 == 0 {
                check(at, records.len() * 2)?;
            }
            if record.fields.len() < 2 {
                short += 1;
                continue;
            }
            self.check_places(record, &named)?;
            let id = self.id(record)?;
            match rows.next(id).or_first() {
                Some(_) if self.rules.ignore_existing => ignored += 1,
                Some(row) => existing.entry(row).or_default().push(record),
                None => changes.rows.push(self.new_row(id, record, &columns)?),
            }
        }
        for (at, (row, records)) in existing.iter().enumerate() {
            if at % 256 == 0 {
                check(existing.len() + at, existing.len() * 2)?;
            }
            self.change_row(*row, records, &columns, changes)?;
        }
        let repeated = existing.values().map(|records| records.len() - 1).sum();
        note(&mut changes.notes, &self.words, "PARAM_DataTransfer_Lines_Repeated", repeated);
        note(&mut changes.notes, &self.words, "PARAM_DataTransfer_Lines_Skipped", short);
        note(&mut changes.notes, &self.words, "PARAM_DataTransfer_Rows_Ignored", ignored);
        Ok(())
    }

    /// The fields to set, each with its place in the CSV. Without one it becomes 0, because the whole row is replaced.
    fn columns(
        &self,
        header: &Record,
        fields: &IndexMap<String, ParamField>,
        changes: &mut CsvChanges,
    ) -> Result<Vec<(ParamField, Option<usize>)>> {
        let mut places = HashMap::new();
        let mut unknown = Vec::new();
        for (place, name) in header.fields.iter().enumerate().skip(1).filter(|(_, name)| !name.text.is_empty()) {
            if !fields.contains_key(&*name.text) {
                unknown.push(shown(&name.text));
            } else if places.insert(&*name.text, place).is_some() {
                return Err(self.error("PARAM_DataTransfer_Field_Twice", &name.text));
            }
        }
        // The names of rows alone don't show that it is for this param
        if !unknown.is_empty() && !places.keys().any(|name| *name != NAME) {
            return Err(self.error("PARAM_DataTransfer_No_Known_Field", &self.doc.name));
        }
        if !unknown.is_empty() {
            let unknown = unknown.join(", ");
            changes.notes.push(self.words.format("PARAM_DataTransfer_Unknown_Fields", &[&self.doc.name, &unknown]));
        }
        let place = |(name, field): (&String, &ParamField)| {
            let place = places.get(name.as_str()).copied();
            let is_set = place.is_some() || self.rules.replace && *field != ParamField::Name;
            is_set.then_some((*field, place))
        };
        Ok(fields.iter().filter_map(place).collect())
    }

    /// Of several records the last one counts that has the field.
    fn change_row(
        &self,
        row: usize,
        records: &[&Record],
        columns: &[(ParamField, Option<usize>)],
        changes: &mut CsvChanges,
    ) -> Result<()> {
        let param = self.doc.param();
        let zeros = if self.rules.replace { zeros(param) } else { Vec::new() };
        for (field, place) in columns {
            let old = field.value(param, row)?;
            let text = place.and_then(|place| {
                records.iter().rev().find_map(|record| Some((record.line, record.fields.get(place)?)))
            });
            let new = match (text, field) {
                (Some((line, text)), _) => {
                    self.changed(field, text, &old).map_err(|error| self.bad(line, field, text, &error))?
                }
                (None, ParamField::Column(column)) if self.rules.replace => {
                    Some(column.read(&zeros, param.big_endian)?).filter(|zero| *zero != old)
                }
                _ => None,
            };
            changes.edits.extend(new.map(|value| FieldEdit { row: self.doc.row_uid(row), field: *field, value }));
        }
        Ok(())
    }

    /// What the CSV doesn't have is 0.
    fn new_row(&self, id: i32, record: &Record, columns: &[(ParamField, Option<usize>)]) -> Result<DetachedRow> {
        let param = self.doc.param();
        let mut row = param.new_row(id, Some(String::new()));
        for (field, place) in columns {
            let Some(text) = place.and_then(|place| record.fields.get(place)) else { continue };
            let ParamField::Column(column) = field else {
                row.name = Some(text.name().to_owned());
                continue;
            };
            let old = column.read(&row.data, param.big_endian)?;
            let value = self.value(field, text, &old);
            if let Some(value) = value.map_err(|error| self.bad(record.line, field, text, &error))? {
                column.write(&mut row.data, param.big_endian, &value)?;
            }
        }
        Ok(row)
    }

    fn one_field(
        &self,
        records: &[Record],
        name: &str,
        field: ParamField,
        changes: &mut CsvChanges,
        check: &dyn Fn(usize, usize) -> Result<()>,
    ) -> Result<()> {
        let CsvInto::One { ignore_missing_rows, skip_invalid_lines, .. } = self.into else { return Ok(()) };
        let mut place = 1;
        let mut named = vec![true; 2];
        let mut records = records;
        // Without a header the value is the second one
        if let Some((header, others)) = records.split_first().filter(|(first, _)| first.text(0) == ID) {
            let found = header.fields.iter().position(|field| field.text == name);
            place = found.ok_or_else(|| AppError::invalid(self.words.get("PARAM_CSV_Wrong_Field_Name")))?;
            named = header.named();
            records = others;
        }
        let mut rows = Rows::of(&self.doc);
        let (mut skipped, mut missing) = (0, 0);
        for (at, record) in records.iter().enumerate() {
            if at % 256 == 0 {
                check(at, records.len())?;
            }
            let read = || {
                let text = record.fields.get(place);
                let text =
                    text.ok_or_else(|| self.at_line(record.line, self.words.get("PARAM_CSV_Wrong_Value_Count")))?;
                self.check_places(record, &named)?;
                Ok((self.id(record)?, text))
            };
            let (id, text) = match read() {
                Ok(read) => read,
                Err(_) if skip_invalid_lines => {
                    skipped += 1;
                    continue;
                }
                Err(error) => return Err(error),
            };
            let Found { row, occurrence, .. } = rows.next(id);
            let Some(row) = row else {
                if !ignore_missing_rows {
                    return Err(self.no_row(record.line, id, occurrence));
                }
                missing += 1;
                continue;
            };
            if !self.is_wanted(&field, row, id, occurrence) {
                continue;
            }
            match self.changed(&field, text, &field.value(self.doc.param(), row)?) {
                Ok(new) => {
                    let row = self.doc.row_uid(row);
                    changes.edits.extend(new.map(|value| FieldEdit { row, field, value }));
                }
                Err(_) if skip_invalid_lines => skipped += 1,
                Err(error) => return Err(self.bad(record.line, &field, text, &error)),
            }
        }
        note(&mut changes.notes, &self.words, "PARAM_DataTransfer_Lines_Skipped", skipped);
        note(&mut changes.notes, &self.words, "PARAM_DataTransfer_Rows_Missing", missing);
        Ok(())
    }

    /// Whether the name of a row is one of those to change.
    fn is_wanted(&self, field: &ParamField, row: usize, id: i32, occurrence: usize) -> bool {
        let CsvInto::One { only_empty_names, only_vanilla_names, .. } = self.into else { return true };
        if *field != ParamField::Name {
            return true;
        }
        let name = name_of(self.doc.param(), row);
        let is_vanilla = || {
            let row = self.vanilla.as_ref().and_then(|doc| Some((doc, doc.rows_with_id(id).nth(occurrence)?)));
            row.is_some_and(|(doc, row)| name_of(doc.param(), row) == name)
        };
        (!only_empty_names || name.is_empty()) && (!only_vanilla_names || is_vanilla())
    }

    /// The new value, if it is another one.
    fn changed(&self, field: &ParamField, text: &Field, old: &Value) -> Result<Option<Value>> {
        Ok(self.value(field, text, old)?.filter(|new| new != old))
    }

    /// None when it is the text of the old one, which is allowed even where it couldn't be typed: a param can hold what
    /// its paramdef doesn't allow.
    fn value(&self, field: &ParamField, text: &Field, old: &Value) -> Result<Option<Value>> {
        match field {
            ParamField::Name => Ok(Some(Value::Text(text.name().to_owned()))),
            _ if text.text == old.to_string() => Ok(None),
            field => self.parse(field, &text.text).map(Some),
        }
    }

    fn parse(&self, field: &ParamField, text: &str) -> Result<Value> {
        let ParamField::Column(column) = field else {
            return parse_field(field, text, InputRules::default(), &self.words);
        };
        // The value of a bitfield of a signed type is the whole number that it shares with others (`Column::read`)
        let is_signed = matches!(column.display_type(), DefType::S8 | DefType::S16 | DefType::S32 | DefType::B32);
        if column.is_bit_field() && is_signed {
            return Ok(column.parse_value(text.trim())?);
        }
        // The text of the editor also says what happens when the field is left
        let value =
            parse_field(field, text, InputRules::default(), &self.words).map_err(|error| {
                match integer_range(field) {
                    Some((min, max)) => {
                        AppError::invalid(self.words.format("PARAM_DataTransfer_Number_Range", &[&min, &max]))
                    }
                    None => error,
                }
            })?;
        if matches!(value, Value::Text(_)) {
            let mut data = zeros(self.doc.param());
            let big_endian = self.doc.param().big_endian;
            column.write(&mut data, big_endian, &value)?;
            if column.read(&data, big_endian)? != value {
                return Err(AppError::invalid(self.words.get("PARAM_DataTransfer_Text_Too_Long")));
            }
        }
        Ok(value)
    }

    fn id(&self, record: &Record) -> Result<i32> {
        let text = record.text(0);
        parse_integer(text).map_err(|_| {
            AppError::invalid(self.words.format("PARAM_CSV_Invalid_Row_ID", &[&record.line, &shown(text)]))
        })
    }

    /// Where one value has no field, a delimiter in a text can have moved others into wrong ones.
    fn check_places(&self, record: &Record, named: &[bool]) -> Result<()> {
        let Some(place) = record.stray(named) else { return Ok(()) };
        let message = match place < named.len() {
            true => self.words.format("PARAM_DataTransfer_Value_Without_Field", &[&shown(record.text(place))]),
            false => self.words.get("PARAM_CSV_Wrong_Value_Count").to_owned(),
        };
        Err(self.at_line(record.line, &message))
    }

    fn error(&self, key: &str, what: &str) -> AppError {
        AppError::invalid(self.words.format(key, &[&shown(what)]))
    }

    fn at_line(&self, line: usize, message: &str) -> AppError {
        AppError::invalid(self.words.format("PARAM_DataTransfer_Error_In_Line", &[&line, &message]))
    }

    fn bad(&self, line: usize, field: &ParamField, text: &Field, why: &AppError) -> AppError {
        let field = field.name(self.doc.param());
        let what = self.words.format("PARAM_CSV_Failed_to_Assign_Value_To_Field", &[&shown(&text.text), &field]);
        self.at_line(line, &format!("{what} {}", why.message))
    }

    fn no_row(&self, line: usize, id: i32, occurrence: usize) -> AppError {
        let message = match occurrence {
            0 => self.words.format("PARAM_CSV_Failed_to_Locate_Row", &[&id]),
            _ => self.words.format("PARAM_CSV_Failed_to_Locate_Row_Iteration", &[&id, &(occurrence + 1)]),
        };
        self.at_line(line, &message)
    }

    fn no_header(&self, delimiter: Option<char>) -> AppError {
        let missing = self.words.get("PARAM_CSV_Missing_Header");
        let name = |c: char| if c == '\t' { "\\t".to_owned() } else { c.to_string() };
        AppError::invalid(match delimiter.map(name) {
            Some(other) => {
                let ours = name(self.delimiter);
                format!("{missing} {}", self.words.format("PARAM_DataTransfer_Other_Delimiter", &[&other, &ours]))
            }
            None => missing.to_owned(),
        })
    }
}

impl CsvChanges {
    /// Both can be done in one step. Empty when nothing changes.
    pub fn actions(self, project: &Project) -> Result<Vec<Box<dyn Action>>> {
        let mut actions: Vec<Box<dyn Action>> = Vec::new();
        if let Some(edits) = SetFields::new(project, self.edits)? {
            actions.push(Box::new(edits));
        }
        if !self.rows.is_empty() {
            let count = doc_of(project, self.doc)?.rows().len();
            let (rows, place) = match self.append {
                true => (self.rows, Place::At(count)),
                false => (grouped(self.rows), Place::InGroup),
            };
            actions.push(Box::new(InsertRows::new(self.doc, rows, place, NewNames::Keep)));
        }
        Ok(actions)
    }

    fn report(&self) -> TransferReport {
        TransferReport {
            message: self.message.clone(),
            notes: self.notes.clone(),
            files: Vec::new(),
            changed: self.edits.len(),
            added: self.rows.len(),
        }
    }
}

/// `Place::InGroup` puts each row directly behind the first one with its ID. So those behind the first go in backwards.
fn grouped(rows: Vec<DetachedRow>) -> Vec<DetachedRow> {
    let mut groups: IndexMap<i32, Vec<DetachedRow>> = IndexMap::new();
    for row in rows {
        groups.entry(row.id).or_default().push(row);
    }
    let in_order = |mut group: Vec<DetachedRow>| {
        group[1..].reverse();
        group
    };
    groups.into_values().flat_map(in_order).collect()
}

/// Which row a line belongs to.
struct Rows<'a> {
    doc: &'a ParamDoc,
    /// The rows with an ID, and how many lines had it.
    by_id: HashMap<i32, (Vec<usize>, usize)>,
}

struct Found {
    row: Option<usize>,
    first: Option<usize>,
    /// Which of the lines with this ID it is, from 0.
    occurrence: usize,
}

impl<'a> Rows<'a> {
    fn of(doc: &'a ParamDoc) -> Self {
        Self { doc, by_id: HashMap::new() }
    }

    fn next(&mut self, id: i32) -> Found {
        let (rows, count) = self.by_id.entry(id).or_insert_with(|| (self.doc.rows_with_id(id).collect(), 0));
        *count += 1;
        Found { row: rows.get(*count - 1).copied(), first: rows.first().copied(), occurrence: *count - 1 }
    }
}

impl Found {
    /// A line beyond the rows with its ID is for the first of them.
    fn or_first(self) -> Option<usize> {
        self.row.or(self.first)
    }
}

/// What stands between `ID` and the rest, when it wasn't taken for the delimiter.
fn other_delimiter(first: &str) -> Option<char> {
    first.strip_prefix(ID)?.chars().next().filter(|c| !c.is_alphanumeric())
}

pub(super) fn name_of(param: &Param, row: usize) -> &str {
    param.rows()[row].name.as_deref().unwrap_or_default()
}

fn zeros(param: &Param) -> Vec<u8> {
    param.new_row(0, None).data
}

/// A text from a file in a message. It can be anything, such as half the file.
fn shown(text: &str) -> String {
    match text.char_indices().nth(80) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.to_owned(),
    }
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct ImportCsv {
    pub param: DocId,
    pub from: CsvFrom,
    pub into: CsvInto,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[serde(tag = "kind")]
pub enum CsvFrom {
    Text { text: String },
    File { path: String },
}

fn import(cx: TaskContext, args: ImportCsv) -> Result<TransferReport> {
    let words = cx.shared().get::<Localization>();
    cx.title(words.get("PARAM_DataTransfer_Header_Import_CSV"));
    let (import, version) = cx.edit(|project| {
        project.take_back()?;
        Ok((CsvImport::new(project, args.param, args.into)?, project.version()))
    })?;
    let text = match args.from {
        CsvFrom::Text { text } => text,
        CsvFrom::File { path } => files::read_text(Path::new(&path), &words)?,
    };
    let changes = import.read(&text, &|done, all| cx.progress(done, all))?;
    let report = changes.report();
    let description = step(&words, "PARAM_DataTransfer_Header_Import_CSV", &import.doc.name);
    // Copies of the param make the edit copy it too
    drop((text, import));
    apply(&cx, vec![(version, changes)], description)?;
    Ok(report.logged())
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct ImportCsvFolder {
    /// Has a file `<Param>.csv` for each param to change.
    pub folder: String,
    pub into: CsvInto,
}

/// Takes the files that are right, all in one step, and says which weren't.
fn import_folder(cx: TaskContext, args: ImportCsvFolder) -> Result<TransferReport> {
    let words = cx.shared().get::<Localization>();
    cx.title(words.get("PARAM_DataTransfer_Header_Import_CSV"));
    let paths = files::files_in(Path::new(&args.folder), "csv", &words)?;
    cx.edit(|project| project.take_back())?;
    let mut report = TransferReport::default();
    let mut all: Vec<(u32, CsvChanges)> = Vec::new();
    for (at, path) in paths.iter().enumerate() {
        cx.progress(at, paths.len())?;
        let (file, name) = (files::file_name(path), files::stem(path));
        cx.message(&file);
        let start = |project: &Project| {
            let doc = project.parts.get::<ParamBanks>()?.primary.get(&name).map(|doc| doc.id);
            doc.map(|doc| Ok((CsvImport::new(project, doc, args.into.clone())?, project.version()))).transpose()
        };
        let Some((import, version)) = cx.read(start)? else {
            report.files.push(FileProblem::no_param(file, &words));
            continue;
        };
        let read = match all.iter().any(|(_, other)| other.doc == import.doc.id) {
            true => Err(AppError::invalid(words.format("PARAM_DataTransfer_Second_File", &[&import.doc.name]))),
            false => files::read_text(path, &words).and_then(|text| import.read(&text, &|_, _| cx.check())),
        };
        cx.check()?;
        match read {
            Ok(changes) => {
                report.changed += changes.edits.len();
                report.added += changes.rows.len();
                let note = |note: &String| format!("{file}: {note}");
                report.notes.extend(changes.notes.iter().map(note));
                all.push((version, changes));
            }
            Err(error) => report.files.push(FileProblem::failed(file, &error)),
        }
    }
    let count = all.len();
    apply(&cx, all, step(&words, "PARAM_DataTransfer_Header_Import_CSV", &args.folder))?;
    let effect = words.format("PARAM_CSV_Result_Effect", &[&report.changed, &report.added]);
    report.message = format!("{} {effect}", words.format("PARAM_DataTransfer_Imported_Files", &[&count]));
    Ok(report.logged())
}

/// Does all of them as one step, or nothing. A param that was changed since its version was read is a conflict.
fn apply(cx: &TaskContext, all: Vec<(u32, CsvChanges)>, description: Description) -> Result<()> {
    cx.edit(|project| {
        project.take_back()?;
        let mut actions = Vec::new();
        for (version, changes) in all {
            project.check_version(changes.doc, version)?;
            actions.extend(changes.actions(project)?);
        }
        if !actions.is_empty() {
            project.execute(HISTORY, Box::new(Compound::new(description, actions)))?;
        }
        Ok(())
    })
}
