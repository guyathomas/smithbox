//! The mass edit language: commands that change many rows and fields at once. Package `param-mass-edit-engine`
//! (tauri/docs/map-param-2.md §7).

use sb_contract::{AppError, Project, Registry, Result};
use sb_params::Value;
use sb_settings::Localization;
use serde::Serialize;
use ts_rs::TS;

pub fn register(_r: &mut Registry) {}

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
    /// How many changes were made: of fields, and of rows that were added or removed.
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
    /// New rows.
    pub added: usize,
}

/// Runs a script for a view, as one step of the history. A script that fails is an answer, not an error.
pub fn apply(_project: &mut Project, _view: u32, _script: &str) -> Result<MassEditResult> {
    Err(AppError::unsupported("Not there yet"))
}

/// What [`apply`] would do. Afterwards everything is as it was, also the copied rows and the variables.
pub fn preview(_project: &mut Project, _view: u32, _script: &str) -> Result<MassEditResult> {
    Err(AppError::unsupported("Not there yet"))
}

/// What an operation makes of the value of a field. `name` is one of [`help`], such as `+` or `replace`. The answer has the
/// type of `value`.
pub fn operate(_name: &str, _value: &Value, _args: &[String], _texts: &Localization) -> Result<Value> {
    Err(AppError::unsupported("Not there yet"))
}

/// What an operation is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OperationKind {
    /// The first word of a command: `clear`, `newvar`.
    Global,
    /// Rows: `copy`, `paste`.
    Row,
    /// The value of a field: `+`, `replace`.
    Field,
    /// The value of a variable.
    Variable,
    /// Gives an argument its value: `self`, `vanilla`, `average`.
    Argument,
}

/// An operation or a function for arguments, for completing what is typed and for help. The texts are localization keys.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OperationHelp {
    pub kind: OperationKind,
    pub name: &'static str,
    /// What each argument is.
    pub args: &'static [&'static str],
    pub text: &'static str,
    /// C# shows it only when there are params of other projects to compare with.
    pub for_others: bool,
}

/// Every operation, in the order of the C#.
pub fn help() -> Vec<OperationHelp> {
    Vec::new()
}
