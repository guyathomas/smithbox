//! The text of a script: its commands and their parts (`MassParamEditRegex.cs`).

use sb_settings::localization::Argument;
use sb_settings::Localization;

use super::help::{self, OperationHelp, OperationKind};
use crate::search_engine::{GivenRowSearch, SearchKind, VarSearch};

/// At most so many parts. A separator behind a `\` is one of the text.
fn split(text: &str, separator: char, most: usize) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut start = 0;
    for (at, _) in text.match_indices(separator) {
        if parts.len() + 1 >= most {
            break;
        }
        if !text[start..at].ends_with('\\') {
            parts.push(&text[start..at]);
            start = at + 1;
        }
    }
    if most > 0 {
        parts.push(&text[start..]);
    }
    parts
}

/// `\;` and `\:` are a `;` and a `:` that separate nothing.
pub(super) fn unescape(text: &str) -> String {
    text.replace(r"\;", ";").replace(r"\:", ":")
}

/// The commands of a script with their numbers. Comments and blank ones count, but aren't given.
pub(super) fn commands(script: &str) -> Vec<(usize, &str)> {
    let commands = split(script, ';', usize::MAX).into_iter().map(without_comments);
    (1..).zip(commands).filter(|(_, command)| !command.is_empty()).collect()
}

/// A line that starts with `##` in front of a command isn't a part of it.
fn without_comments(command: &str) -> &str {
    let mut command = command.trim_start();
    while command.starts_with("##") {
        command = command.split_once(['\n', '\r']).map_or("", |(_, rest)| rest.trim_start());
    }
    command
}

/// A command, read as far as that goes without looking at the params.
#[derive(Debug, PartialEq)]
pub(super) struct Command {
    pub target: Target,
    pub operation: &'static OperationHelp,
    /// As they were written.
    pub args: Vec<String>,
}

/// What a command is for. The texts are searches.
#[derive(Debug, PartialEq)]
pub(super) enum Target {
    Global,
    Vars(String),
    Rows(Rows),
    Fields(Rows, String),
}

#[derive(Debug, PartialEq)]
pub(super) enum Rows {
    /// Those that are selected or copied.
    Given(String),
    Of {
        params: String,
        rows: String,
    },
}

/// What messages need.
pub(super) struct Reader<'a> {
    pub words: &'a Localization,
    /// The number of the command.
    pub line: usize,
    /// Lists the filters of a search.
    pub filters: &'a dyn Fn(SearchKind) -> String,
}

type Result<T> = std::result::Result<T, String>;

impl Reader<'_> {
    pub fn read(&self, text: &str) -> Result<Command> {
        let stages = split(text, ':', 2);
        let first = stages[0].trim();
        let rest = stages.get(1).copied();
        let word = first.split(' ').next().unwrap_or_default();
        if help::find(help::GLOBAL, word).is_some() {
            let (name, args) = operation(text);
            let operation = help::find(help::GLOBAL, name);
            let operation = operation.ok_or_else(|| self.wrong("Global_Op", &[&name, &self.line]))?;
            return Ok(command(Target::Global, operation, args));
        }
        if VarSearch::handles(first) {
            let (name, args) = operation(rest.ok_or_else(|| self.wrong("Cannot_Find_Var_Op", &[&self.line]))?);
            let operation = help::find(help::FIELD, name);
            let operation = operation.ok_or_else(|| self.wrong("Cannot_Find_Var_Op_Symbol", &[&self.line]))?;
            return Ok(command(Target::Vars(unescape(first)), operation, args));
        }
        if GivenRowSearch::handles(first) {
            return self.rows(Rows::Given(unescape(first)), rest);
        }
        if first.is_empty() {
            return Err(self.wrong("Param_Filter_Missing", &[&(self.filters)(SearchKind::Params), &self.line]));
        }
        let rest = rest.ok_or_else(|| self.wrong("Row_Filter_Missing", &[&self.line]))?;
        let stages = split(rest, ':', 2);
        let rows = stages[0].trim();
        if rows.is_empty() {
            return Err(self.wrong("Row_Filter_Missing_Op", &[&(self.filters)(SearchKind::Rows), &self.line]));
        }
        self.rows(Rows::Of { params: unescape(first), rows: unescape(rows) }, stages.get(1).copied())
    }

    /// What is behind the rows: an operation for them, or fields and an operation for those.
    fn rows(&self, rows: Rows, rest: Option<&str>) -> Result<Command> {
        let rest = rest.ok_or_else(|| self.wrong("Cell_Filter_Row_Op_Missing", &[&self.line]))?;
        let (name, args) = operation(rest);
        if let Some(operation) = help::find(help::ROW, name) {
            return Ok(command(Target::Rows(rows), operation, args));
        }
        let stages = split(rest, ':', 2);
        let fields = stages[0].trim();
        if fields.is_empty() {
            return Err(self.wrong("Cell_Filter_Missing", &[&(self.filters)(SearchKind::Fields), &self.line]));
        }
        let rest = stages.get(1).ok_or_else(|| self.wrong("Missing_Cell_Op", &[&self.line]))?;
        let (name, args) = operation(rest);
        let operation = help::find(help::FIELD, name);
        let operation = operation.ok_or_else(|| self.wrong("Cell_Op_Missing_Symbol", &[&self.line]))?;
        Ok(command(Target::Fields(rows, unescape(fields)), operation, args))
    }

    fn wrong(&self, key: &str, args: &[&dyn Argument]) -> String {
        self.words.format(&format!("PARAM_MassEdit_Result_Error_{key}"), args)
    }

    /// When an operation has another number of arguments than it needs.
    pub fn wrong_count(&self, command: &Command) -> String {
        let name = &command.operation.name;
        let args: [&dyn Argument; 4] = [name, &self.line, &command.args.len(), &command.operation.args.len()];
        match (command.operation.kind, &command.target) {
            (OperationKind::Global, _) => self.wrong("Global_Op_Arg_Count", &args),
            (OperationKind::Row, _) => self.wrong("Row_Op_Invalid_Arg_Count", &args),
            (_, Target::Vars(_)) => self.wrong("Var_Op_Arg_Count", &args),
            _ => self.wrong("Cell_Op_Invalid_Arg_Count", &args),
        }
    }
}

/// The name of an operation, and the text behind it.
fn operation(stage: &str) -> (&str, Option<&str>) {
    let stage = stage.trim_start();
    stage.split_once(' ').map_or((stage.trim(), None), |(name, args)| (name.trim(), Some(args)))
}

fn command(target: Target, operation: &'static OperationHelp, args: Option<&str>) -> Command {
    let args = args.map(|args| split(args, ':', operation.args.len())).unwrap_or_default();
    Command { target, operation, args: args.into_iter().map(str::to_owned).collect() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_a_script() {
        let script = "## a; b: c ;\n\n##d\r\n## e: f\n x\\;y: z;;##g\nh";
        assert_eq!(commands(script), [(2, "b: c "), (3, "x\\;y: z"), (5, "h")]);
        assert_eq!(split("a:b\\:c:d:e", ':', 3), ["a", "b\\:c", "d:e"]);
        assert_eq!(split("a:b", ':', 0), [""; 0]);
        assert_eq!(split("a:b", ':', 1), ["a:b"]);
        assert_eq!(split("", ':', 2), [""]);
        assert_eq!(unescape(r"\\;\:\d"), r"\;:\d");
    }
}
