//! The variables of mass edit (`VarSearchEngine.cs`).

use sb_contract::Result;

use super::context::SearchContext;
use super::language::{self, handles, Command, Condition, Given, Outcome, Test};

pub(super) const VARS: &str = "vars";
pub(super) const COMMANDS: &[Command] = &[Command::new(VARS, &["PARAM_VSE_Vars_Hint"], "PARAM_VSE_Vars_TT")];

/// `vars count.*`
#[derive(Debug, Clone)]
pub struct VarSearch {
    conditions: Vec<Condition>,
    lenient: bool,
}

impl VarSearch {
    /// Whether the first stage of a mass edit command is one of these.
    pub fn handles(text: &str) -> bool {
        handles(COMMANDS, text)
    }

    /// Mistakes in the text come out when it is run.
    pub fn parse(text: &str, lenient: bool) -> Self {
        Self { conditions: language::parse(COMMANDS, text), lenient }
    }

    /// The names, in the order the variables were made.
    pub fn run(&self, cx: &SearchContext) -> Result<Vec<String>> {
        let names = cx.variables.map(|variables| variables.0.keys().cloned().collect()).unwrap_or_default();
        language::prepare(cx, &self.conditions, self.lenient, filter)?.run(names)
    }
}

fn filter<'a>(mut given: Given<'a>) -> Outcome<Test<'a, String>> {
    if let Some(name) = given.args[0].strip_prefix('$') {
        given.args[0] = name.to_owned();
    }
    let (cx, pattern) = (given.cx, given.pattern(0)?);
    Ok(Box::new(move |name| Ok(cx.is_match(&pattern, name)?)))
}
