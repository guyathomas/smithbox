//! Params as CSV, and the names of rows as files. Package `param-data-transfer` (tauri/docs/waves.md).
//!
//! An import is planned in a task from copies of the params, outside of any lock, and done as one step that can be
//! undone. When anything in a CSV is wrong, nothing of it is imported. The n-th line with an ID belongs to the n-th row
//! with it.
//!
//! Other than in C#:
//! - An ID, too, is in quotes when it holds the delimiter. The minus of negative IDs made another column.
//! - The delimiter can't be a quote or a line break, and a quote that is never closed is an error. C# made one name of
//!   everything behind it. Spaces between a closing quote and the delimiter are left out.
//! - An export of some rows is in the order of the param. When a row before one of them has the same ID, it is there
//!   too; without it the import would write into that row.
//! - `Name` can be any column. A line with more values than the header has fields, or with one below a column without a
//!   name, is an error, because then its values are in the wrong columns. So is a CSV without any field of the param.
//!   Fields that the param doesn't have are named.
//! - A number that doesn't fit its field is an error with its line. C# cut bits off, and texts that are too long. A
//!   comma is a decimal point, as in the fields of the editor, and not one between thousands.
//! - Several lines with a new ID add that many rows with it. C# gave the later ones other IDs and `_1` behind their
//!   names.
//! - With `Param_CSV_Replace_Row` the n-th line replaces the n-th row. C# replaced the first one again and again.
//! - Of several lines for one row the last one counts. C# compared each with the row as it was.
//! - All files of a folder are one step, and what couldn't be read or written is reported instead of logged as written.
//! - The cells of new rows don't count as affected ones.
//! - "Modified Params" exports only these, also when all that changed is that rows are gone. The file name for the
//!   export is used, for the param it was typed for, and a file is replaced only once the new one is complete.
//! - A project keeps the last export that was too long for the page, to copy and save it as it was.
//! - Names are imported in a step that can be undone. An empty name in the files that come with the program replaces
//!   none; those files have thousands. `Param_RowNameImport_ReplaceEmptyNamesOnly` counts for every kind of file.
//! - Names from CSV are in a file, for which C# asked for a folder and then found none. With a header they can have
//!   quotes and several lines for an ID.
//! - Names in the user's files that no row is there for are counted in the report.
//! - Names in the old text format can be read for one param, and written for all.
//! - Names are edited in exactly the given rows. C# ran mass edits by ID, so other rows with it changed and names with
//!   `;` or `:` broke. Replacing several texts does one after the other. An alias is found by its number (`0100` is
//!   100), and only where its condition on another field is met.
//!
//! Names from the rows and texts that a row refers to need the packages `param-references` and `script-text-core`, and
//! generated names are the package `param-row-name-generator`; none of them is here.

mod csv;
mod export;
mod files;
mod import;
mod names;
mod panels;
mod rename;
#[cfg(test)]
mod tests;

use std::sync::Arc;

use sb_contract::{AppError, Description, DocId, Project, Registry, Result};
use sb_edit::Edit;
use sb_settings::Localization;
use serde::Serialize;
use ts_rs::TS;

use crate::bank::{ParamBanks, ParamDoc};

pub use export::{CsvFields, CsvRows, CsvSource};
pub use import::{CsvChanges, CsvImport, CsvInto};
pub use rename::{adjust, names_from_alias, replace, Adjust};

pub fn register(r: &mut Registry) {
    panels::register(r);
    export::register(r);
    import::register(r);
    names::register(r);
    rename::register(r);
}

/// What an import or export did, in the user's language.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, TS)]
pub struct TransferReport {
    pub message: String,
    /// What there is to know beside it, a sentence each, such as that lines were left out.
    pub notes: Vec<String>,
    /// The files that were left out.
    pub files: Vec<FileProblem>,
    /// How many cells or names changed. 0 for an export.
    pub changed: usize,
    /// How many rows are new.
    pub added: usize,
}

impl TransferReport {
    /// The log keeps what the page shows only until the next one.
    fn logged(self) -> Self {
        tracing::info!(details = self.notes.join("\n"), "{}", self.message);
        if !self.files.is_empty() {
            let line = |file: &FileProblem| match file.kind {
                ProblemKind::NoParam => file.message.clone(),
                ProblemKind::Failed => format!("{}: {}", file.file, file.message),
            };
            let lines: Vec<_> = self.files.iter().map(line).collect();
            tracing::warn!("{}", lines.join("\n"));
        }
        self
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct FileProblem {
    /// The name of the file, or its path when it isn't in the folder that the user picked.
    pub file: String,
    pub kind: ProblemKind,
    pub message: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "FileProblemKind")]
pub enum ProblemKind {
    /// The project has no param for the file.
    NoParam,
    /// It couldn't be read, written or understood.
    Failed,
}

impl FileProblem {
    fn failed(file: impl Into<String>, error: &AppError) -> Self {
        Self { file: file.into(), kind: ProblemKind::Failed, message: error.message.clone() }
    }

    fn no_param(file: impl Into<String>, words: &Localization) -> Self {
        let file = file.into();
        let message = words.format("PARAM_DataTransfer_File_Without_Param", &[&file]);
        Self { file, kind: ProblemKind::NoParam, message }
    }
}

/// A sentence for the notes, when there is something to count.
fn note(notes: &mut Vec<String>, words: &Localization, key: &str, count: usize) {
    if count > 0 {
        notes.push(words.format(key, &[&count]));
    }
}

fn words(project: &Project) -> Arc<Localization> {
    project.shared.get::<Localization>()
}

/// A param of the project.
fn doc_of(project: &Project, param: DocId) -> Result<&ParamDoc> {
    let doc = project.parts.get::<ParamBanks>()?.doc(param);
    let doc = doc.filter(|doc| project.documents().is_open(doc.id));
    doc.ok_or_else(|| AppError::not_found(words(project).get("PARAM_DataTransfer_Log_Missing_Param_Data")))
}

/// For the history: what was done, with a param or folder in the tooltip. An empty one stands for all params.
fn step(words: &Localization, key: &str, details: &str) -> Description {
    let details = Some(details.to_owned()).filter(|details| !details.is_empty());
    Description { name: words.get(key).to_owned(), details }
}
