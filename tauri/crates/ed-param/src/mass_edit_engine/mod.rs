//! The mass edit language: commands that change many rows and fields at once. Package `param-mass-edit-engine`
//! (tauri/docs/map-param-2.md §7).
//!
//! ```text
//! ## Every weapon that costs something costs half
//! param EquipParamWeapon: prop sellValue [1-9].*: sellValue: / 2;
//! selection: Name: prepend "New ";
//! ```
//!
//! `param EquipParamWeapon`, `prop ..` and `sellValue` are searches ([`crate::search_engine`], strict); what follows is an
//! operation with its arguments, `scale 2:100`. An argument can be a function (`vanilla`, `average sellValue all`), a variable
//! (`$x`) or `"a text"`. Rows are also those that are selected or copied, and there are operations for rows (`copy`, `paste`)
//! and for the variables. `\;` and `\:` don't separate anything.
//!
//! Each command sees what those before it did. All of them are one step of the history; when one fails, everything is
//! taken back. A search that fails finds nothing, and is told at the end, because a script for many params can meet some
//! that don't have its fields.
//!
//! Different from the C#, where the results were clearly not meant:
//! - A `##` is for its line. It went on to the next `;`, so without one it hid the command below, or was taken for a part of
//!   it. The scripts that come with Smithbox have such lines. But of a command of several lines, each now needs its own `##`.
//! - A template with a preamble has no `clear` behind it, which a `##` hid in the C#. It would empty what the user copied for
//!   the script.
//! - A space in front of `newvar`, `clear` or `clearvars` was an error, as was a line break behind `copyN` or the name of a
//!   function.
//! - After a script that failed, what it copied and its variables stayed.
//! - A message says what is wrong, where it had the text of an exception with the place in the source. In those about the
//!   number of arguments, those needed and those there were mixed up.
//! - `+` puts exactly the given text behind a text. `+ 007` added a `7`.
//! - `round`, `ceil` and `floor` failed for whole numbers. They leave them as they are.
//! - A number that is too large for a field of a few bits lost its upper bits. It is an error, as in the Fields panel.
//! - `min`, `max` and `randFrom` failed for `ID` and `Name`; `randFrom` gave the name of a type for bytes, and `mode` took
//!   equal bytes for different ones. `randint` couldn't have the greatest number as its maximum.
//! - `vanilla`, `aux` and the like took the first row with the ID. Of several they take the one in the same place, like the
//!   rest of the Param Editor.
//! - A function whose search failed said that there are no elements. Now that search says why.
//! - `selection` and `clipboard` needed a param in the view, and `clipboard` used it for functions like `average`. The
//!   latter works without one, and uses the param that the rows were copied from.
//! - `vanilla` and `aux` leave out the fields that the other param doesn't have because it is of another game version, and the
//!   result names the params. They took what was in this place of the row, of whatever field, or failed.
//! - Fields of params of other projects were changed in memory, but never saved. They are left out; when a command is only
//!   for those, it fails.
//! - `modified` and the like compare with what the commands before made of the rows, not with how it was before the script.
//! - Setting the name of a row that has none to nothing isn't a change.
//! - A row counts once for a param, also when it was pasted over in between.
//! - At most as many rows as a param can have are copied.
//! - A `newvar` without a `:` at the start of a template ends its inputs. The template couldn't be loaded.
//!
//! Rows of a param of another version are cut off or filled with zeroes when they are copied or pasted, as in the C#.
//!
//! `sb_core::pattern` has how the patterns of `replacex` differ from those of .NET.
//!
//! Nothing is refused while the params are saved, as a save has its own copy.
//!
//! Row searches use the same text and Modified Filter matches as the row list (see [`crate::search_engine`]).

mod arguments;
mod commands;
mod copies;
mod help;
mod operations;
mod run;
mod script;
mod template;

use sb_contract::{AppError, Description, Project, Registry, Result};
use sb_edit::Edit;
use sb_params::Value;
use sb_settings::Localization;
use serde::Serialize;
use ts_rs::TS;

pub use commands::{FilterKind, MassEditFilter, MassEditHelp, MassEditOperation, MassEditScript, MassEditVariable};
pub use help::{help, OperationHelp, OperationKind};
pub use operations::check_field;
pub use template::Template;

use crate::edit_core::{Clipboard, HISTORY};
use crate::search_engine::Variables;
use operations::Work;
use run::{on_one_line, run, Done, Stop};

pub fn register(r: &mut Registry) {
    commands::register(r);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "MassEditOutcome")]
pub enum Outcome {
    Success,
    /// A command that can't be understood. Nothing was changed.
    ParseError,
    /// A command that failed. What was done before it was taken back.
    OperationError,
}

/// What a script did, or why it did nothing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct MassEditResult {
    pub outcome: Outcome,
    /// For the user, with line breaks.
    pub text: String,
    /// How many changes were made: of fields, and of rows that were added.
    pub changed: usize,
    /// The params that were changed, the one with the most changes first.
    pub params: Vec<ParamStats>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct ParamStats {
    pub param: String,
    /// Rows with a changed field.
    pub rows: usize,
    pub fields: usize,
    /// Rows that were pasted, new ones and those that replaced one with their ID.
    pub added: usize,
}

/// Runs a script for a view, as one step of the history. A script that fails is an answer, not an error.
pub fn apply(project: &mut Project, view: u32, script: &str) -> Result<MassEditResult> {
    apply_while(project, view, script, || true)
}

/// Check the caller's lease between commands and just before the grouped
/// action commits. A lost lease rolls back earlier commands, copied rows
/// and variables through the same path as a failed command.
pub fn apply_while(
    project: &mut Project,
    view: u32,
    script: &str,
    keep_running: impl Fn() -> bool,
) -> Result<MassEditResult> {
    if !keep_running() {
        return Err(AppError::cancelled());
    }
    let words = project.shared.get::<Localization>();
    let name = words.format("PARAM_Action_Name_Mass_Edit", &[&on_one_line(script, 60)]);
    let description = Description { name, details: Some(script.trim().to_owned()) };
    let before = Kept::of(project);
    let mut failed = None;
    let done = project.group(HISTORY, description, |project| {
        run(project, view, script, keep_running).map_err(|stop| match stop {
            Stop::Error(error) => error,
            Stop::Failed { outcome, text, has_changed } => {
                failed = Some((outcome, text, has_changed));
                AppError::invalid("The script failed")
            }
        })
    });
    match done {
        Ok((done, _)) => Ok(success(done, &words)),
        Err(error) => {
            before.put_back(project);
            let (outcome, text, has_changed) = failed.ok_or_else(|| error.clone())?;
            Ok(failure(outcome, text, has_changed, error.details.as_deref(), &words))
        }
    }
}

/// What [`apply`] would do. Afterwards everything is as it was, also the copied rows and the variables.
pub fn preview(project: &mut Project, view: u32, script: &str) -> Result<MassEditResult> {
    let words = project.shared.get::<Localization>();
    let before = Kept::of(project);
    let done = project.trial(|project| Ok(run(project, view, script, || true)));
    before.put_back(project);
    match done? {
        Ok(done) => {
            let result = success(done, &words);
            let text = format!("{}\n{}", words.get("PARAM_MassEdit_Result_Preview_Header"), result.text);
            Ok(MassEditResult { text, ..result })
        }
        Err(Stop::Error(error)) => Err(error),
        Err(Stop::Failed { outcome, text, has_changed }) => Ok(failure(outcome, text, has_changed, None, &words)),
    }
}

/// What an operation makes of the value of a field. `name` is one of [`help`], such as `+` or `replace`. The answer has the
/// type of `value`, of which a field can have fewer bits: ask [`check_field`] before writing it.
pub fn operate(name: &str, value: &Value, args: &[String], texts: &Localization) -> Result<Value> {
    let operation = help::find(help::FIELD, name);
    let operation = operation.ok_or_else(|| AppError::invalid(format!("There is no operation {name}")))?;
    if args.len() != operation.args.len() {
        let hints: Vec<_> = operation.args.iter().map(|key| texts.get(key)).collect();
        let hints = hints.join(", ");
        return Err(AppError::invalid(
            texts.format("PARAM_SE_Error_Missing_Args", &[&name, &operation.args.len(), &hints]),
        ));
    }
    Work::new(name, args, texts)?.on(value, texts)
}

/// What a script changes beside the params, which the history doesn't put back.
struct Kept {
    clipboard: Option<Clipboard>,
    variables: Option<Variables>,
}

impl Kept {
    fn of(project: &Project) -> Self {
        Self { clipboard: project.parts.get().ok().cloned(), variables: project.parts.get().ok().cloned() }
    }

    fn put_back(self, project: &mut Project) {
        match self.clipboard {
            Some(clipboard) => project.parts.insert(clipboard),
            None => project.parts.remove(),
        };
        match self.variables {
            Some(variables) => project.parts.insert(variables),
            None => project.parts.remove(),
        };
    }
}

fn success(done: Done, words: &Localization) -> MassEditResult {
    const MOST_PARAMS: usize = 8;
    const MOST_WARNINGS: usize = 5;
    let mut lines = vec![words.format("PARAM_MassEdit_Result_Success_Cells_Affected", &[&done.changed])];
    lines.extend(done.params.iter().take(MOST_PARAMS).map(|stats| {
        let ParamStats { param, rows, fields, added } = stats;
        let text = match added {
            0 => words.format("PARAM_MassEdit_Result_Param_Stats", &[param, rows, fields]),
            _ => words.format("PARAM_MassEdit_Result_Param_Stats_Added", &[param, rows, fields, added]),
        };
        format!("  {text}")
    }));
    if done.params.len() > MOST_PARAMS {
        lines.push(format!("  ... (+{})", done.params.len() - MOST_PARAMS));
    }
    for (header, details) in [
        ("PARAM_MassEdit_Result_Search_Warnings", &done.warnings),
        ("PARAM_ME_Result_Other_Versions", &done.other_versions),
    ] {
        if !details.is_empty() {
            lines.push(words.get(header).to_owned());
            lines.extend(details.iter().take(MOST_WARNINGS).map(|detail| format!("- {detail}")));
        }
        if details.len() > MOST_WARNINGS {
            lines.push(format!("- ... (+{})", details.len() - MOST_WARNINGS));
        }
    }
    MassEditResult { outcome: Outcome::Success, text: lines.join("\n"), changed: done.changed, params: done.params }
}

/// `not_undone` is what went wrong when the commands before were undone.
fn failure(
    outcome: Outcome,
    mut text: String,
    has_changed: bool,
    not_undone: Option<&str>,
    words: &Localization,
) -> MassEditResult {
    if has_changed {
        text.push('\n');
        text.push_str(&match not_undone {
            None => words.get("PARAM_MassEdit_Result_Rolled_Back").to_owned(),
            Some(why) => words.format("PARAM_MassEdit_Result_Rollback_Failed", &[&why]),
        });
    }
    MassEditResult { outcome, text, changed: 0, params: Vec::new() }
}
