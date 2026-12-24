//! What all searches share: the text, its conditions, and running them (`SearchEngine.cs`).

use sb_contract::{AppError, Result};
use sb_settings::localization::Argument;

use super::context::SearchContext;
use sb_core::pattern::Pattern;

/// A filter. The texts are localization keys.
#[derive(Debug)]
pub(super) struct Command {
    /// Empty for the default filter.
    pub name: &'static str,
    pub args: &'static [&'static str],
    pub text: &'static str,
    /// Of no use without params of another project to compare with.
    pub for_others: bool,
}

impl Command {
    pub const fn new(name: &'static str, args: &'static [&'static str], text: &'static str) -> Self {
        Self { name, args, text, for_others: false }
    }

    pub const fn for_others(name: &'static str, args: &'static [&'static str], text: &'static str) -> Self {
        Self { name, args, text, for_others: true }
    }
}

/// The filters of one kind of search.
pub(super) type Commands = &'static [Command];

fn find(commands: Commands, name: &str) -> Option<&'static Command> {
    commands.iter().find(|command| command.name == name)
}

/// Whether a text starts with one of the filters, but not the default one (`HandlesCommand`).
pub(super) fn handles(commands: Commands, text: &str) -> bool {
    let text = text.strip_prefix('!').unwrap_or(text);
    let name = text.split(' ').next().unwrap_or_default();
    !name.is_empty() && find(commands, name).is_some()
}

#[derive(Debug, Clone)]
pub(super) struct Condition {
    /// As the user wrote it, for the message.
    text: String,
    not: bool,
    /// `None` when there is no default filter.
    command: Option<&'static Command>,
    args: Vec<String>,
}

/// The conditions up to the first empty one.
pub(super) fn parse(commands: Commands, text: &str) -> Vec<Condition> {
    let conditions = text.split("&&").map(str::trim).take_while(|text| !text.is_empty());
    conditions.map(|text| condition(commands, text)).collect()
}

fn condition(commands: Commands, text: &str) -> Condition {
    let (not, rest) = match text.strip_prefix('!') {
        Some(rest) => (true, rest),
        None => (false, text),
    };
    let (name, args) = rest.split_once(' ').map_or((rest, None), |(name, args)| (name, Some(args)));
    let named = Some(name).filter(|name| !name.is_empty()).and_then(|name| find(commands, name));
    let (command, args) = match named {
        Some(command) => (Some(command), args),
        None => (find(commands, ""), Some(rest)),
    };
    let count = command.map_or(0, |command| command.args.len());
    let args =
        args.filter(|_| count > 0).map(|args| args.splitn(count, ' ').map(|arg| arg.trim().to_owned()).collect());
    Condition { text: text.to_owned(), not, command, args: args.unwrap_or_default() }
}

/// Why a condition failed.
#[derive(Debug)]
pub(super) struct Failure {
    error: AppError,
    /// The message says which condition it is.
    is_complete: bool,
}

impl<E: Into<AppError>> From<E> for Failure {
    fn from(error: E) -> Self {
        Self { error: error.into(), is_complete: false }
    }
}

pub(super) type Outcome<T> = std::result::Result<T, Failure>;

/// Passes on the error of a search inside of a search.
pub(super) fn nested<T>(result: Result<T>) -> Outcome<T> {
    result.map_err(|error| Failure { error, is_complete: true })
}

/// Whether something matches a condition.
pub(super) type Test<'a, T> = Box<dyn Fn(&T) -> Outcome<bool> + 'a>;

/// A search whose arguments were read, for as many things as needed.
pub(super) struct Prepared<'a, T> {
    cx: &'a SearchContext<'a>,
    steps: Vec<(Condition, Test<'a, T>)>,
}

/// What a filter gets.
pub(super) struct Given<'a> {
    pub cx: &'a SearchContext<'a>,
    pub name: &'static str,
    pub args: Vec<String>,
    pub lenient: bool,
}

impl<'a> Given<'a> {
    pub fn pattern(&self, index: usize) -> Outcome<Pattern> {
        Ok(Pattern::new(&self.args[index], self.lenient).map_err(|error| self.cx.pattern_error(&error))?)
    }

    /// `double.Parse`
    pub fn number(&self, index: usize) -> Outcome<f64> {
        let text = &self.args[index];
        let number = sb_params::Value::Text(text.clone()).to_f64();
        Ok(number.map_err(|_| self.cx.invalid("PARAM_SE_Error_Not_A_Number", &[text]))?)
    }
}

pub(super) fn prepare<'a, T>(
    cx: &'a SearchContext<'a>,
    conditions: &[Condition],
    lenient: bool,
    filter: impl Fn(Given<'a>) -> Outcome<Test<'a, T>>,
) -> Result<Prepared<'a, T>> {
    let mut steps = Vec::with_capacity(conditions.len());
    for condition in conditions {
        let test = arguments(cx, condition)
            .and_then(|(command, args)| filter(Given { cx, name: command.name, args, lenient }))
            .map_err(|failure| in_condition(cx, condition, failure))?;
        steps.push((condition.clone(), test));
    }
    Ok(Prepared { cx, steps })
}

fn arguments(cx: &SearchContext, condition: &Condition) -> Outcome<(&'static Command, Vec<String>)> {
    let Some(command) = condition.command else {
        let name = condition.text.trim_start_matches('!').split(' ').next().unwrap_or_default().to_owned();
        return Err(cx.invalid("PARAM_SE_Error_Unknown_Command", &[&name]).into());
    };
    if condition.args.len() < command.args.len() {
        let names: Vec<_> = command.args.iter().map(|key| cx.texts.get(key)).collect();
        let args: [&dyn Argument; 3] = [&command.name, &command.args.len(), &names.join(", ")];
        return Err(cx.invalid("PARAM_SE_Error_Missing_Args", &args).into());
    }
    let value = |arg: &String| match arg.strip_prefix('$') {
        // Its argument is the name of a variable itself
        _ if command.name == super::vars::VARS => Ok(arg.clone()),
        Some(name) => {
            let value = cx.variables.and_then(|variables| variables.0.get(name));
            let value = value.ok_or_else(|| cx.invalid("PARAM_SE_Error_Unknown_Variable", &[&name]))?;
            Ok(value.to_string())
        }
        None => Ok(arg.clone()),
    };
    Ok((command, condition.args.iter().map(value).collect::<Result<_>>()?))
}

fn in_condition(cx: &SearchContext, condition: &Condition, failure: Failure) -> AppError {
    let mut error = failure.error;
    if !failure.is_complete {
        error.message = cx.texts.format("PARAM_SE_Error_Condition", &[&condition.text, &error.message]);
    }
    error
}

impl<T> Prepared<'_, T> {
    /// Those that match every condition, in their order. When something fails, it is in the first condition that does.
    pub fn run(&self, mut items: Vec<T>) -> Result<Vec<T>> {
        for (condition, test) in &self.steps {
            let mut failure = None;
            items.retain(|item| {
                failure.is_none()
                    && match test(item) {
                        Ok(matches) => matches != condition.not,
                        Err(error) => {
                            failure = Some(error);
                            false
                        }
                    }
            });
            if let Some(failure) = failure {
                return Err(in_condition(self.cx, condition, failure));
            }
        }
        Ok(items)
    }

    /// The same for one thing.
    pub fn matches(&self, item: &T) -> Result<bool> {
        for (condition, test) in &self.steps {
            if test(item).map_err(|failure| in_condition(self.cx, condition, failure))? == condition.not {
                return Ok(false);
            }
        }
        Ok(true)
    }
}
