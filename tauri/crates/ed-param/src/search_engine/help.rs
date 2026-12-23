use super::language::Commands;
use super::{fields, given, params, rows, vars};

/// What is searched for, in the order of the parts of a mass edit command.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SearchKind {
    /// `selection` and `clipboard`
    GivenRows,
    Vars,
    Params,
    Rows,
    Fields,
}

/// A filter of the search language, for completing what is typed and for help. The texts are localization keys.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandHelp {
    pub kind: SearchKind,
    /// Empty for the default filter, which is used when the text starts with no other name.
    pub name: &'static str,
    /// What each argument is. The last one takes the rest of the text.
    pub args: &'static [&'static str],
    pub text: &'static str,
    /// C# shows it only when there are params of other projects to compare with.
    pub for_others: bool,
}

/// Every filter, also those that aren't there yet.
pub fn help() -> Vec<CommandHelp> {
    let kinds: [(SearchKind, Commands); 5] = [
        (SearchKind::GivenRows, given::COMMANDS),
        (SearchKind::Vars, vars::COMMANDS),
        (SearchKind::Params, params::COMMANDS),
        (SearchKind::Rows, rows::COMMANDS),
        (SearchKind::Fields, fields::COMMANDS),
    ];
    let all = kinds.into_iter().flat_map(|(kind, commands)| commands.iter().map(move |command| (kind, command)));
    all.map(|(kind, command)| CommandHelp {
        kind,
        name: command.name,
        args: command.args,
        text: command.text,
        for_others: command.for_others,
    })
    .collect()
}
