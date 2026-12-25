//! A script's text with what is found in it (`HavokScript.Index`).

use std::collections::HashMap;
use std::sync::{LazyLock, OnceLock};

use fancy_regex::Regex;
use sb_contract::ProjectType;
use sb_lua::lua_lang::shift_jis::{find_unencodable, LuaUnencodable};

use super::annotations::Annotations;

pub(super) fn regex(pattern: &str) -> Regex {
    Regex::new(pattern).expect("a constant pattern")
}

#[derive(Debug, Default)]
pub struct ScriptText {
    text: String,
    /// Where each line starts and ends, in bytes.
    lines: Vec<(usize, usize)>,
    /// The functions in order, each with its line (from 0).
    functions: Vec<(String, usize)>,
    /// The lines that have a string, by the string.
    literals: HashMap<String, Vec<usize>>,
    /// The first definition of each function.
    definitions: HashMap<String, usize>,
    /// The number of the function that each line is in.
    in_function: Vec<Option<usize>>,
    unencodable: OnceLock<Option<LuaUnencodable>>,
    official: OnceLock<usize>,
}

impl ScriptText {
    /// Lines end with `\n`.
    pub fn new(text: String) -> Self {
        static LITERAL: LazyLock<Regex> = LazyLock::new(|| regex(r#""((?:[^"\\]|\\.)*)"|'((?:[^'\\]|\\.)*)'"#));
        static DEFINITION: LazyLock<Regex> = LazyLock::new(|| {
            regex(
                r"^(\s*)(?:local\s+)?function\s+([A-Za-z_][\w\.:]*)\s*\(|^(\s*)([A-Za-z_][\w\.]*)\s*=\s*function\s*\(",
            )
        });
        let mut found = Self::default();
        let mut start = 0;
        // The decompiler puts every function at the start of a line, so this is the one around a line
        let mut current = None;
        for (at, line) in text.split('\n').enumerate() {
            found.lines.push((start, start + line.len()));
            start += line.len() + 1;
            if let Ok(Some(definition)) = DEFINITION.captures(line) {
                let group = |a, b| definition.get(a).or_else(|| definition.get(b)).map_or("", |found| found.as_str());
                let (indent, name) = (group(1, 3), group(2, 4));
                found.functions.push((name.to_owned(), at));
                found.definitions.entry(name.to_owned()).or_insert(at);
                if indent.is_empty() {
                    current = Some(found.functions.len() - 1);
                }
            }
            found.in_function.push(current);
            if !line.contains(['"', '\'']) {
                continue;
            }
            for literal in LITERAL.captures_iter(line).flatten() {
                let value = literal.get(1).or_else(|| literal.get(2)).map_or("", |found| found.as_str());
                let lines = found.literals.entry(value.to_owned()).or_default();
                if lines.last() != Some(&at) {
                    lines.push(at);
                }
            }
        }
        found.text = text;
        found
    }

    pub fn as_str(&self) -> &str {
        &self.text
    }

    pub fn line(&self, line: usize) -> &str {
        self.lines.get(line).map_or("", |(start, end)| &self.text[*start..*end])
    }

    pub fn functions(&self) -> &[(String, usize)] {
        &self.functions
    }

    /// The strings that are in it.
    pub fn literals(&self) -> impl Iterator<Item = &str> {
        self.literals.keys().map(String::as_str)
    }

    /// The lines that have this string.
    pub fn lines_of(&self, literal: &str) -> &[usize] {
        self.literals.get(literal).map_or(&[], Vec::as_slice)
    }

    /// The line that a function is defined on.
    pub fn definition_of(&self, function: &str) -> Option<usize> {
        self.definitions.get(function).copied()
    }

    /// The function that a line is in.
    pub fn function_at(&self, line: usize) -> Option<&str> {
        let function = (*self.in_function.get(line)?)?;
        Some(&self.functions[function].0)
    }

    /// The first character that Shift-JIS doesn't have.
    pub(super) fn unencodable(&self) -> Option<&LuaUnencodable> {
        self.unencodable.get_or_init(|| find_unencodable(&self.text)).as_ref()
    }

    /// How many calls [`Annotations::replace_official_names`] would change.
    pub(super) fn official_names(&self, game: ProjectType) -> usize {
        *self.official.get_or_init(|| Annotations::of(game).map_or(0, |names| names.count_official_names(&self.text)))
    }
}
