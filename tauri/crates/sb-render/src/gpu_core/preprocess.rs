use std::borrow::Cow;
use std::collections::{BTreeSet, HashMap};

/// A shader file's name and text
pub type ShaderFile = (&'static str, &'static str);
/// The files of one package
pub type ShaderFiles = &'static [ShaderFile];

/// WGSL has no variants and no includes, so these come first:
///
/// - `#include "Name.wgsl"`: the file, the first time it is asked for. Names are the same everywhere, without folders.
/// - `#define NAME`, `#ifdef NAME`, `#ifndef NAME`, `#else`, `#endif`
/// - `#if` and `#elif` with `defined(NAME)`, `!`, `&&`, `||` and parentheses
///
/// Names have no values: write `const` or `override` for those. `enable`, `requires` and `diagnostic` must be the first in a
/// shader, so they are moved there from included files.
pub(super) struct Preprocessed {
    pub text: String,
    /// The file and line of each line of `text`
    lines: Vec<(&'static str, usize)>,
}

impl Preprocessed {
    /// The file and line that a line of the text comes from, both counted from 1
    pub fn place(&self, line: usize) -> Option<(&'static str, usize)> {
        self.lines.get(line.checked_sub(1)?).copied()
    }
}

pub(super) fn preprocess<'a>(
    files: &HashMap<&'static str, &'static str>,
    name: &str,
    defines: impl IntoIterator<Item = &'a str>,
) -> Result<Preprocessed, String> {
    let mut state = State {
        files,
        defines: defines.into_iter().map(str::to_owned).collect(),
        included: BTreeSet::new(),
        first: Vec::new(),
        rest: Vec::new(),
    };
    state.include(name)?;

    let lines = || state.first.iter().chain(&state.rest);
    let mut text = String::with_capacity(lines().map(|line| line.text.len() + 1).sum());
    for line in lines() {
        text.push_str(line.text);
        text.push('\n');
    }
    Ok(Preprocessed { lines: lines().map(|line| (line.file, line.number)).collect(), text })
}

struct Line {
    file: &'static str,
    number: usize,
    text: &'static str,
}

struct State<'a> {
    files: &'a HashMap<&'static str, &'static str>,
    defines: BTreeSet<String>,
    included: BTreeSet<&'static str>,
    first: Vec<Line>,
    rest: Vec<Line>,
}

/// An `#if` that isn't closed yet
struct Condition {
    line: usize,
    /// The part being read is used
    active: bool,
    /// Some part was used, so the others aren't
    taken: bool,
    /// The `#if` itself is in a part that is used
    outer: bool,
    /// `#else` was read
    last: bool,
}

impl State<'_> {
    fn include(&mut self, name: &str) -> Result<(), String> {
        let (&file, &source) =
            self.files.get_key_value(name).ok_or_else(|| format!("there is no shader file {name}"))?;
        if !self.included.insert(file) {
            return Ok(());
        }
        let mut conditions: Vec<Condition> = Vec::new();
        // How many block comments are open, and where the first began
        let (mut comments, mut comment_line) = (0, 0);
        for (number, text) in (1..).zip(source.lines()) {
            let error = |message: String| format!("{file}:{number}: {message}");
            let active = conditions.last().is_none_or(|condition| condition.active);
            let in_comment = comments > 0;
            let code = without_comments(text, &mut comments);
            if !in_comment {
                comment_line = number;
            }
            let Some(directive) = code.trim_start().strip_prefix('#').filter(|_| !in_comment) else {
                if active {
                    let first = !in_comment && comments == 0 && is_global_directive(&code);
                    let lines = if first { &mut self.first } else { &mut self.rest };
                    lines.push(Line { file, number, text });
                }
                continue;
            };
            if comments > 0 {
                return Err(error("a comment behind a directive must end in the same line".to_owned()));
            }

            let directive = directive.trim();
            let word_end = directive.find(|c: char| !c.is_ascii_alphabetic()).unwrap_or(directive.len());
            let (word, argument) = (&directive[..word_end], directive[word_end..].trim());
            match word {
                "if" | "ifdef" | "ifndef" => {
                    // What isn't used isn't looked at either, so it can't be wrong
                    let used = active && self.holds(word, argument).map_err(error)?;
                    conditions.push(Condition { line: number, active: used, taken: used, outer: active, last: false });
                }
                "else" | "endif" if !argument.is_empty() => {
                    return Err(error(format!("unexpected {argument} after #{word}")));
                }
                "elif" | "else" => {
                    let condition = conditions.last_mut().filter(|condition| !condition.last);
                    let condition = condition.ok_or_else(|| error(format!("#{word} without #if")))?;
                    let may = condition.outer && !condition.taken;
                    condition.active = may && (word == "else" || self.holds("if", argument).map_err(error)?);
                    condition.taken |= condition.active;
                    condition.last = word == "else";
                }
                "endif" => {
                    conditions.pop().ok_or_else(|| error("#endif without #if".to_owned()))?;
                }
                "include" | "define" if !active => {}
                "include" => {
                    let name = argument.strip_prefix('"').and_then(|name| name.strip_suffix('"'));
                    let name = name.ok_or_else(|| error(format!("#include needs a name in quotes, not {argument}")))?;
                    self.include(name).map_err(|message| {
                        // An error inside the file says where already
                        if self.files.contains_key(name) {
                            message
                        } else {
                            error(message)
                        }
                    })?;
                }
                "define" => {
                    let name = identifier(argument).map_err(error)?;
                    self.defines.insert(name.to_owned());
                }
                _ => return Err(error(format!("unknown directive #{directive}"))),
            }
        }
        if comments > 0 {
            return Err(format!("{file}:{comment_line}: the comment isn't closed"));
        }
        match conditions.last() {
            Some(condition) => Err(format!("{file}:{}: #if without #endif", condition.line)),
            None => Ok(()),
        }
    }

    fn holds(&self, word: &str, argument: &str) -> Result<bool, String> {
        match word {
            "ifdef" => Ok(self.defines.contains(identifier(argument)?)),
            "ifndef" => Ok(!self.defines.contains(identifier(argument)?)),
            _ => {
                let mut expression = Expression { rest: argument, defines: &self.defines };
                let holds = expression.any()?;
                match expression.rest.trim() {
                    "" => Ok(holds),
                    rest => Err(format!("unexpected {rest}")),
                }
            }
        }
    }
}

fn identifier(text: &str) -> Result<&str, String> {
    let good = !text.is_empty()
        && text.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        && !text.starts_with(|c: char| c.is_ascii_digit());
    if good {
        Ok(text)
    } else {
        Err(format!("a single name is needed, not \"{text}\""))
    }
}

/// The line without its comments. `open` is the number of block comments, which can be nested, that are open before it, and
/// then after it.
fn without_comments<'a>(line: &'a str, open: &mut usize) -> Cow<'a, str> {
    if *open == 0 && !line.contains('/') {
        return line.into();
    }
    let mut code = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(c) = rest.chars().next() {
        let mut len = c.len_utf8();
        if rest.starts_with("/*") {
            *open += 1;
            len = 2;
        } else if *open > 0 && rest.starts_with("*/") {
            *open -= 1;
            len = 2;
            code.push(' ');
        } else if *open == 0 {
            if rest.starts_with("//") {
                break;
            }
            code.push(c);
        }
        rest = &rest[len..];
    }
    code.into()
}

/// Takes a line without comments
fn is_global_directive(line: &str) -> bool {
    let Some(statement) = line.trim().strip_suffix(';') else { return false };
    if let Some(argument) = statement.strip_prefix("diagnostic") {
        return argument.trim_start().starts_with('(');
    }
    let Some(("enable" | "requires", names)) = statement.split_once(char::is_whitespace) else { return false };
    let names = names.trim();
    names.strip_suffix(',').unwrap_or(names).split(',').all(|name| identifier(name.trim()).is_ok())
}

struct Expression<'a> {
    rest: &'a str,
    defines: &'a BTreeSet<String>,
}

impl Expression<'_> {
    fn skip(&mut self, token: &str) -> bool {
        match self.rest.trim_start().strip_prefix(token) {
            Some(rest) => {
                self.rest = rest;
                true
            }
            None => false,
        }
    }

    fn expect(&mut self, token: &str) -> Result<(), String> {
        if self.skip(token) {
            Ok(())
        } else {
            Err(format!("{token} is missing before \"{}\"", self.rest.trim()))
        }
    }

    fn any(&mut self) -> Result<bool, String> {
        let mut holds = self.all()?;
        while self.skip("||") {
            holds |= self.all()?;
        }
        Ok(holds)
    }

    fn all(&mut self) -> Result<bool, String> {
        let mut holds = self.one()?;
        while self.skip("&&") {
            holds &= self.one()?;
        }
        Ok(holds)
    }

    fn one(&mut self) -> Result<bool, String> {
        if self.skip("!") {
            return Ok(!self.one()?);
        }
        if self.skip("(") {
            let holds = self.any()?;
            self.expect(")")?;
            return Ok(holds);
        }
        self.expect("defined")?;
        self.expect("(")?;
        let (name, rest) = self.rest.split_once(')').ok_or("defined( isn't closed")?;
        self.rest = rest;
        Ok(self.defines.contains(identifier(name.trim())?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(files: &[ShaderFile], defines: &[&str]) -> Result<String, String> {
        preprocess(&files.iter().copied().collect(), files[0].0, defines.iter().copied()).map(|shader| shader.text)
    }

    fn one(source: &'static str, defines: &[&str]) -> Result<String, String> {
        run(&[("A.wgsl", source)], defines)
    }

    #[test]
    fn includes_a_file_once() {
        let files = [
            ("A.wgsl", "#include \"B.wgsl\"\n#include \"C.wgsl\" // twice\na"),
            ("B.wgsl", "#include \"C.wgsl\"\nb"),
            ("C.wgsl", "#include \"A.wgsl\"\nc"),
        ];
        assert_eq!(run(&files, &[]).unwrap(), "c\nb\na\n");
    }

    #[test]
    fn global_directives_come_first() {
        let files = [
            ("A.wgsl", "enable f16;\na\n#include \"B.wgsl\""),
            ("B.wgsl", "diagnostic(off, derivative_uniformity);\nenable wgpu_binding_array, f16; // tables\n// enable x;\nenable the fog;"),
        ];
        let text = run(&files, &[]).unwrap();
        assert_eq!(
            text.lines().collect::<Vec<_>>(),
            [
                "enable f16;",
                "diagnostic(off, derivative_uniformity);",
                "enable wgpu_binding_array, f16; // tables",
                "a",
                "// enable x;",
                "enable the fog;"
            ]
        );
    }

    #[test]
    fn chooses_the_part_that_holds() {
        const SOURCE: &str =
            "#ifdef A\na\n#elif defined(B) && !defined(C)\nb\n#elif defined(C)\nc\n#else\nd\n#endif\nend";
        for (defines, expected) in
            [(&["A", "B", "C"][..], "a\nend\n"), (&["B"], "b\nend\n"), (&["B", "C"], "c\nend\n"), (&[], "d\nend\n")]
        {
            assert_eq!(one(SOURCE, defines).unwrap(), expected, "{defines:?}");
        }
    }

    #[test]
    fn what_is_not_used_does_nothing() {
        const SOURCE: &str = "#ifdef A\nenable f16;\n#if broken\na\n#elif broken too\n#endif\n#endif\nend";
        assert_eq!(one(SOURCE, &[]).unwrap(), "end\n");
        assert!(one(SOURCE, &["A"]).unwrap_err().contains(":3: "));
    }

    #[test]
    fn nested_parts_need_all_around_them() {
        const SOURCE: &str =
            "#ifdef A\n#ifdef B\nab\n#else\na\n#endif\n#else\n#ifndef B\nneither\n#else\nb\n#endif\n#endif";
        assert_eq!(one(SOURCE, &["A", "B"]).unwrap(), "ab\n");
        assert_eq!(one(SOURCE, &["A"]).unwrap(), "a\n");
        assert_eq!(one(SOURCE, &["B"]).unwrap(), "b\n");
        assert_eq!(one(SOURCE, &[]).unwrap(), "neither\n");
    }

    #[test]
    fn conditions_bind_as_in_c() {
        for (condition, expected) in [
            ("defined(A) || defined(B) && defined(C)", true),
            ("(defined(A) || defined(B)) && defined(C)", false),
            ("!(defined(B)||defined(C))", true),
            ("!!defined( A )", true),
        ] {
            let source: &'static str = format!("#if {condition}\nyes\n#endif").leak();
            assert_eq!(one(source, &["A"]).unwrap() == "yes\n", expected, "{condition}");
        }
    }

    #[test]
    fn defines_reach_later_files() {
        let files = [
            ("A.wgsl", "#define FAST\n#ifdef NEVER\n#define OFF\n#endif\n#include \"B.wgsl\""),
            ("B.wgsl", "#ifdef FAST\nfast\n#endif\n#ifdef OFF\noff\n#endif"),
        ];
        assert_eq!(run(&files, &[]).unwrap(), "fast\n");
    }

    #[test]
    fn what_is_in_a_comment_does_nothing() {
        let files = [
            (
                "A.wgsl",
                "/* names /* of */\n#include \"B.wgsl\"\nenable x;\n#any text */ a\n#include \"B.wgsl\" /* now */",
            ),
            ("B.wgsl", "/* half */ enable f16; /* half */\n// /*\n#ifdef A // */\n#endif\nb /* // */"),
        ];
        assert_eq!(
            run(&files, &[]).unwrap(),
            "/* half */ enable f16; /* half */\n/* names /* of */\n#include \"B.wgsl\"\nenable x;\n#any text */ a\n// /*\nb /* // */\n"
        );
    }

    #[test]
    fn global_directives_are_found_as_wgsl_allows_them() {
        for (line, expected) in [
            ("enable f16;", true),
            ("  enable\tf16 , subgroups, ;", true),
            ("requires a;", true),
            ("diagnostic (off, a.b);", true),
            ("enable;", false),
            ("enabled f16;", false),
            ("enable f16", false),
            ("diagnostics = 1;", false),
        ] {
            assert_eq!(is_global_directive(line), expected, "{line}");
        }
    }

    #[test]
    fn mistakes_say_where() {
        for (source, expected) in [
            ("\n#include \"B.wgsl\"", "A.wgsl:2: there is no shader file B.wgsl"),
            ("#include B.wgsl", "A.wgsl:1: #include needs a name in quotes, not B.wgsl"),
            ("#ifdef A\n#else\n#else\n#endif", "A.wgsl:3: #else without #if"),
            ("#endif", "A.wgsl:1: #endif without #if"),
            ("a\n#ifdef A\n#endif\n#ifdef B", "A.wgsl:4: #if without #endif"),
            ("#define SIZE 4", "A.wgsl:1: a single name is needed, not \"SIZE 4\""),
            ("#if A", "A.wgsl:1: defined is missing before \"A\""),
            ("#if defined(A) B", "A.wgsl:1: unexpected B"),
            ("#pragma once", "A.wgsl:1: unknown directive #pragma once"),
            // Also where they are in a part that isn't used
            ("#ifdef A\n#else if defined(B)\n#endif", "A.wgsl:2: unexpected if defined(B) after #else"),
            ("#ifdef A\n#elseif defined(B)\n#endif", "A.wgsl:2: unknown directive #elseif defined(B)"),
            ("#ifdef A\n#endif A", "A.wgsl:2: unexpected A after #endif"),
            ("a\n/* b\nc", "A.wgsl:2: the comment isn't closed"),
            ("#define B /* b\n*/", "A.wgsl:1: a comment behind a directive must end in the same line"),
        ] {
            assert_eq!(one(source, &[]).unwrap_err(), expected);
        }
        let files = [("A.wgsl", "#include \"B.wgsl\""), ("B.wgsl", "\n#endif")];
        assert_eq!(run(&files, &[]).unwrap_err(), "B.wgsl:2: #endif without #if");
    }

    #[test]
    fn lines_keep_their_place() {
        let files = [("A.wgsl", "a\n#include \"B.wgsl\"\nb"), ("B.wgsl", "enable f16;\n#ifdef X\n#endif\nc")];
        let shader = preprocess(&files.into_iter().collect(), "A.wgsl", []).unwrap();
        assert_eq!(shader.text, "enable f16;\na\nc\nb\n");
        let places: Vec<_> = (0..6).map(|line| shader.place(line)).collect();
        assert_eq!(
            places,
            [None, Some(("B.wgsl", 1)), Some(("A.wgsl", 1)), Some(("B.wgsl", 4)), Some(("A.wgsl", 3)), None]
        );
    }
}
