//! Regular expressions as .NET has them, for what users type and what the C# program stores. Options go in front of the pattern, as in
//! `(?im)`.
//!
//! A pattern is checked and rewritten here, because `fancy-regex` reads some of it in another way: `[a-z-[aeiou]]`, a `[`
//! inside of `[ ]`, `\<`, `a{,3}`, `\012`, numbers of named groups, and a `$` in front of a line break at the end of the
//! text. What .NET refuses is refused here too (`a**`, `a++`, `\q`, `(?P<n>)`).
//!
//! What stays different:
//! - `\w` also has the characters U+200C and U+200D and spacing marks, `.` matches a character beyond U+FFFF as one instead
//!   of two, and ignoring case takes `ſ` for an `s`.
//! - Not supported, with a message: groups that balance (`(?<a-b>..)`), two groups with one name, blocks (`\p{IsGreek}`),
//!   halves of a character (`\uD83D` alone).
//! - A group in a loop has what it matched last. In .NET that can be nothing, when the loop ends with an empty pass: `(a*)*`.
//! - Most patterns take time in proportion to the text, so `(a+)+$` has an answer where .NET gives up after 250 ms. Those with
//!   back references or lookarounds can still take forever: they end after [`STEPS`] steps for one text, and a search ends
//!   with an error once its patterns have used [`LIMIT`].

use std::ops::Range;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use fancy_regex::{Captures, Regex, RegexBuilder};

/// For one text. A step takes about 20 to 100 ns, so this is less than the 250 ms of the C#.
const STEPS: usize = 1_000_000;
/// For all texts of one search.
pub const LIMIT: Duration = Duration::from_secs(5);
const PROGRAM_SIZE: usize = 100_000;

/// Why a pattern can't be used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PatternError {
    TrailingBackslash,
    /// More `(` than `)`, or the other way round.
    Parentheses,
    /// A `[` without its `]`.
    Class,
    /// `*`, `+`, `?` or `{2}` with nothing in front, or behind another one.
    Quantifier,
    /// `z-a`, `{3,2}`, `\d-z`
    Range,
    Escape(String),
    Group(String),
    Unsupported(String),
    TooSlow,
    Other(String),
}

impl PatternError {
    /// The localization key, and what goes into its text.
    pub fn text(&self) -> (&'static str, &str) {
        match self {
            Self::TrailingBackslash => ("PARAM_SE_Pattern_Trailing_Backslash", ""),
            Self::Parentheses => ("PARAM_SE_Pattern_Parentheses", ""),
            Self::Class => ("PARAM_SE_Pattern_Class", ""),
            Self::Quantifier => ("PARAM_SE_Pattern_Quantifier", ""),
            Self::Range => ("PARAM_SE_Pattern_Range", ""),
            Self::Escape(text) => ("PARAM_SE_Pattern_Escape", text),
            Self::Group(text) => ("PARAM_SE_Pattern_Group", text),
            Self::Unsupported(text) => ("PARAM_SE_Pattern_Unsupported", text),
            Self::TooSlow => ("PARAM_SE_Pattern_Too_Slow", ""),
            Self::Other(text) => ("PARAM_SE_Pattern_Other", text),
        }
    }
}

type Result<T> = std::result::Result<T, PatternError>;

#[derive(Debug)]
pub struct Pattern {
    regex: Regex,
    /// For a text that ends with a line break: then `$` also matches in front of it. Made when there is such a text.
    before_line_break: OnceLock<Result<Regex>>,
    source: String,
    ignore_case: bool,
    /// Whether every group can be asked for, also when the pattern itself refers to none.
    captures: bool,
}

impl Pattern {
    /// Lenient: ignoring case, anywhere in the text. Otherwise in C#'s words `^{text}$`, so `a|b` is `^a` or `b$`.
    pub fn new(text: &str, lenient: bool) -> Result<Self> {
        Self::with(if lenient { text.to_owned() } else { format!("^{text}$") }, lenient)
    }

    pub fn with(source: String, ignore_case: bool) -> Result<Self> {
        Self::compiled(source, ignore_case, false)
    }

    fn compiled(source: String, ignore_case: bool, captures: bool) -> Result<Self> {
        let regex = compile(&source, ignore_case, captures, false)?;
        Ok(Self { regex, before_line_break: OnceLock::new(), source, ignore_case, captures })
    }

    fn regex_for(&self, text: &str) -> Result<&Regex> {
        if !text.ends_with('\n') {
            return Ok(&self.regex);
        }
        let compile = || compile(&self.source, self.ignore_case, self.captures, true);
        self.before_line_break.get_or_init(compile).as_ref().map_err(Clone::clone)
    }

    pub fn is_match(&self, text: &str, clock: &Clock) -> Result<bool> {
        let regex = self.regex_for(text)?;
        clock.run(|| regex.is_match(text).map_err(|_| PatternError::TooSlow))
    }

    /// Every place that matches, as `Regex.Matches`. An empty match is one too.
    pub fn find_all(&self, text: &str, clock: &Clock) -> Result<Vec<Range<usize>>> {
        let regex = self.regex_for(text)?;
        clock.run(|| {
            let places = regex.find_iter(text).map(|found| Ok(found.map_err(|_| PatternError::TooSlow)?.range()));
            places.collect()
        })
    }
}

/// A pattern and what goes in place of its matches (`Regex.Replace`).
#[derive(Debug)]
pub struct Replacer {
    pattern: Pattern,
    parts: Vec<Part>,
}

#[derive(Debug, PartialEq)]
enum Part {
    Text(String),
    /// By its number in .NET; 0 is the whole match.
    Group(u32),
    BeforeMatch,
    AfterMatch,
    WholeText,
}

impl Replacer {
    /// In `with`, `$1` and `${name}` stand for groups, `$&` for the match, `` $` `` and `$'` for the text before and after it,
    /// `$+` for the last group, `$_` for the whole text and `$$` for a `$`. Any other `$` is just one.
    pub fn new(pattern: &str, with: &str) -> Result<Self> {
        let captures = with.contains('$');
        let groups = match captures {
            true => Groups::find(&pattern.chars().collect::<Vec<_>>(), true)?,
            false => None,
        };
        Ok(Self {
            pattern: Pattern::compiled(pattern.to_owned(), false, captures)?,
            parts: parts(with, groups.as_ref()),
        })
    }

    pub fn replace(&self, text: &str, clock: &Clock) -> Result<String> {
        let regex = self.pattern.regex_for(text)?;
        clock.run(|| {
            let mut out = String::with_capacity(text.len());
            let (mut from, mut copied) = (0, 0);
            while from <= text.len() {
                let found = regex.captures_from_pos(text, from).map_err(|_| PatternError::TooSlow)?;
                let Some(found) = found else { break };
                let range = found.get(0).map_or(from..from, |all| all.range());
                out.push_str(&text[copied..range.start]);
                self.push(&mut out, text, &found, &range);
                copied = range.end;
                from = range.end;
                if range.is_empty() {
                    // The next one starts a character further
                    from += text[from..].chars().next().map_or(1, char::len_utf8);
                }
            }
            out.push_str(&text[copied..]);
            Ok(out)
        })
    }

    fn push(&self, out: &mut String, text: &str, found: &Captures<'_, str>, range: &Range<usize>) {
        for part in &self.parts {
            out.push_str(match part {
                Part::Text(text) => text,
                Part::Group(0) => &text[range.clone()],
                Part::Group(number) => found.name(&format!("g{number}")).map_or("", |group| group.as_str()),
                Part::BeforeMatch => &text[..range.start],
                Part::AfterMatch => &text[range.end..],
                Part::WholeText => text,
            });
        }
    }
}

/// `RegexParser.ScanReplacement`
fn parts(with: &str, groups: Option<&Groups>) -> Vec<Part> {
    let mut parts = Vec::new();
    let mut rest = with;
    while let Some(at) = rest.find('$') {
        let (before, behind) = (&rest[..at], &rest[at + 1..]);
        let (part, length) = substitution(behind, groups).unwrap_or((Part::Text("$".to_owned()), 0));
        parts.push(Part::Text(before.to_owned()));
        parts.push(part);
        rest = &behind[length..];
    }
    parts.push(Part::Text(rest.to_owned()));
    parts.retain(|part| *part != Part::Text(String::new()));
    parts
}

/// What a `$` stands for, by what is behind it, and how much of that belongs to it.
fn substitution(behind: &str, groups: Option<&Groups>) -> Option<(Part, usize)> {
    let is_known = |number: &u32| *number == 0 || groups.is_some_and(|groups| groups.has(*number));
    Some(match behind.chars().next()? {
        '$' => (Part::Text("$".to_owned()), 1),
        '&' => (Part::Group(0), 1),
        '`' => (Part::BeforeMatch, 1),
        '\'' => (Part::AfterMatch, 1),
        '+' => (Part::Group(groups.map_or(0, |groups| groups.numbers.len() as u32)), 1),
        '_' => (Part::WholeText, 1),
        '{' => {
            let name = &behind[1..behind.find('}')?];
            let number = match name.bytes().all(|digit| digit.is_ascii_digit()) {
                true => name.parse().ok().filter(is_known)?,
                false => *groups?.names.get(name)?,
            };
            (Part::Group(number), name.len() + 2)
        }
        _ => {
            let length = behind.bytes().take_while(u8::is_ascii_digit).count();
            (Part::Group(behind[..length].parse().ok().filter(is_known)?), length)
        }
    })
}

/// The time that the patterns of a search have used.
#[derive(Debug, Default)]
pub struct Clock(AtomicU64);

impl Clock {
    fn run<T>(&self, work: impl FnOnce() -> Result<T>) -> Result<T> {
        let start = Instant::now();
        let result = work();
        let spent = start.elapsed().as_nanos() as u64;
        if self.0.fetch_add(spent, Relaxed) + spent > LIMIT.as_nanos() as u64 {
            return Err(PatternError::TooSlow);
        }
        result
    }
}

fn compile(source: &str, ignore_case: bool, captures: bool, before_line_break: bool) -> Result<Regex> {
    let text = translate(source, captures, before_line_break)?;
    let mut builder = RegexBuilder::new(&text);
    builder.case_insensitive(ignore_case).backtrack_limit(STEPS).max_prog_size(PROGRAM_SIZE);
    builder.build().map_err(|error| PatternError::Other(error.to_string()))
}

#[derive(Clone, Copy, Default)]
struct Options {
    /// Only named groups capture: `n`
    explicit: bool,
    ignore_space: bool,
    multi_line: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Before {
    Nothing,
    Atom,
    Quantifier,
}

/// A parenthesis that isn't closed yet.
struct Open {
    /// The options to go back to behind it.
    options: Options,
    close: &'static str,
    start: usize,
    is_lookaround: bool,
    /// Of a condition, how many alternatives it can still have.
    alternatives: Option<u8>,
}

struct Translator<'a> {
    text: &'a [char],
    at: usize,
    out: String,
    options: Options,
    open: Vec<Open>,
    /// Where something starts that has no width and was the last thing written.
    empty_at: Option<usize>,
    before: Before,
    before_line_break: bool,
    /// `None` when nothing refers to a group. Then none has to capture, which is much faster.
    groups: Option<Groups>,
}

fn translate(source: &str, captures: bool, before_line_break: bool) -> Result<String> {
    let text: Vec<char> = source.chars().collect();
    let mut translator = Translator {
        text: &text,
        at: 0,
        out: String::with_capacity(source.len() + 16),
        options: Options::default(),
        open: Vec::new(),
        empty_at: None,
        before: Before::Nothing,
        before_line_break,
        groups: Groups::find(&text, captures)?,
    };
    translator.run()?;
    Ok(translator.out)
}

/// The groups of a pattern, which .NET numbers in another way: first those without a name, then those with one.
struct Groups {
    /// By the place of their parenthesis.
    numbers: std::collections::HashMap<usize, u32>,
    names: std::collections::HashMap<String, u32>,
}

impl Groups {
    fn find(text: &[char], mut is_used: bool) -> Result<Option<Self>> {
        let (mut unnamed, mut named) = (Vec::new(), Vec::new());
        let mut options = vec![Options::default()];
        let mut at = 0;
        while at < text.len() {
            let start = at;
            at += 1;
            let current = *options.last().unwrap_or(&Options::default());
            match text[start] {
                '\\' => {
                    is_used |= matches!(text.get(at), Some('k' | '1'..='9'));
                    at += 1;
                }
                '[' => at = skip_class(text, at),
                '#' if current.ignore_space => at = line_end(text, at),
                ')' if options.len() > 1 => drop(options.pop()),
                '(' if text.get(at) != Some(&'?') => {
                    if !current.explicit {
                        unnamed.push(start);
                    }
                    options.push(current);
                }
                '(' => {
                    at += 1;
                    match text.get(at) {
                        Some('#') => at = comment_end(text, at).unwrap_or(text.len()),
                        Some('(') => {
                            is_used = true;
                            options.push(current);
                            // The condition is a group of its own only when it is an expression
                            if let Some((_, end)) = name(text, at + 1, ')') {
                                at = end;
                            } else if text.get(at + 1) != Some(&'?') {
                                options.push(current);
                                at += 1;
                            }
                        }
                        Some(quote @ ('<' | '\'')) if !matches!(text.get(at + 1), Some('=' | '!')) => {
                            let close = if *quote == '<' { '>' } else { '\'' };
                            if let Some((name, end)) = name(text, at + 1, close) {
                                named.push((start, name));
                                at = end;
                            }
                            options.push(current);
                        }
                        _ => {
                            let (changed, end, has_colon) = read_options(text, at, current);
                            at = end;
                            match (has_colon, options.last_mut()) {
                                (false, Some(last)) => *last = changed,
                                _ => options.push(changed),
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        if !is_used {
            return Ok(None);
        }
        let mut numbers = std::collections::HashMap::new();
        let mut names = std::collections::HashMap::new();
        for (number, start) in (1..).zip(&unnamed) {
            numbers.insert(*start, number);
        }
        for (next, (start, name)) in (unnamed.len() as u32 + 1..).zip(named) {
            if name.starts_with(|first: char| first.is_ascii_digit()) || names.contains_key(&name) {
                return Err(PatternError::Unsupported(format!("(?<{name}>")));
            }
            numbers.insert(start, next);
            names.insert(name, next);
        }
        Ok(Some(Self { numbers, names }))
    }

    fn has(&self, number: u32) -> bool {
        number > 0 && number as usize <= self.numbers.len()
    }

    fn of(&self, name: &str) -> Option<u32> {
        match name.parse() {
            Ok(number) => Some(number).filter(|number| self.has(*number)),
            Err(_) => self.names.get(name).copied(),
        }
    }
}

/// The letters, digits and `_` up to `close`, and the place behind it.
fn name(text: &[char], start: usize, close: char) -> Option<(String, usize)> {
    let length = text.get(start..)?.iter().position(|c| !c.is_alphanumeric() && *c != '_')?;
    let end = start + length;
    (length > 0 && text[end] == close).then(|| (text[start..end].iter().collect(), end + 1))
}

/// Behind the `]` of a class whose `[` is in front of `at`. Only roughly right for a class that is wrong.
fn skip_class(text: &[char], mut at: usize) -> usize {
    if text.get(at) == Some(&'^') {
        at += 1;
    }
    let first = at;
    while let Some(c) = text.get(at) {
        at += 1;
        match c {
            '\\' => at += 1,
            ']' if at - 1 > first => return at,
            '-' if text.get(at) == Some(&'[') && at - 1 > first => at = skip_class(text, at + 1),
            _ => {}
        }
    }
    at
}

fn line_end(text: &[char], at: usize) -> usize {
    text[at..].iter().position(|c| *c == '\n').map_or(text.len(), |length| at + length)
}

fn comment_end(text: &[char], at: usize) -> Option<usize> {
    text[at..].iter().position(|c| *c == ')').map(|length| at + length + 1)
}

/// `im-s:` or `im-s)`: the options, the place behind, and whether it was a colon. Also stops at the first other letter.
fn read_options(text: &[char], mut at: usize, mut options: Options) -> (Options, usize, bool) {
    let mut on = true;
    while let Some(c) = text.get(at) {
        at += 1;
        match c {
            '-' => on = false,
            '+' => on = true,
            'n' | 'N' => options.explicit = on,
            'x' | 'X' => options.ignore_space = on,
            'm' | 'M' => options.multi_line = on,
            'i' | 's' | 'I' | 'S' => {}
            ')' => return (options, at, false),
            _ => return (options, at, true),
        }
    }
    (options, at, false)
}

/// As something that has no meaning of its own, in and outside of a class.
fn push_literal(out: &mut String, c: char) {
    if c.is_ascii() && !c.is_ascii_alphanumeric() {
        out.push_str(&format!("\\x{{{:X}}}", u32::from(c)));
    } else {
        out.push(c);
    }
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// What a `\` can stand for.
enum Escape {
    Char(char),
    /// A class such as `\d` or `\p{L}`, as it is written for `fancy-regex`.
    Class(String),
}

impl Translator<'_> {
    fn peek(&self) -> Option<char> {
        self.text.get(self.at).copied()
    }

    fn next(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.at += 1;
        Some(c)
    }

    fn take(&mut self, c: char) -> bool {
        let is_there = self.peek() == Some(c);
        self.at += usize::from(is_there);
        is_there
    }

    fn atom(&mut self, text: &str) {
        self.empty_at = None;
        self.out.push_str(text);
        self.before = Before::Atom;
    }

    fn literal(&mut self, c: char) {
        self.empty_at = None;
        push_literal(&mut self.out, c);
        self.before = Before::Atom;
    }

    fn skip_space(&mut self) {
        while self.options.ignore_space {
            match self.peek() {
                Some('#') => self.at = line_end(self.text, self.at),
                Some(' ' | '\t'..='\r') => self.at += 1,
                _ => break,
            }
        }
    }

    fn run(&mut self) -> Result<()> {
        loop {
            self.skip_space();
            let start = self.at;
            let Some(c) = self.next() else { break };
            match c {
                '\\' => self.escape()?,
                '[' => {
                    let class = self.class()?;
                    self.atom(&class);
                }
                '(' => self.group(start)?,
                ')' => {
                    let open = self.open.pop().ok_or(PatternError::Parentheses)?;
                    let is_empty = self.out.ends_with("(?:");
                    self.atom(open.close);
                    self.options = open.options;
                    self.empty_at = (open.is_lookaround || is_empty).then_some(open.start);
                }
                '|' => {
                    if let Some(Open { alternatives: Some(left), .. }) = self.open.last_mut() {
                        *left = left.checked_sub(1).ok_or_else(|| PatternError::Group("(?(".to_owned()))?;
                    }
                    self.out.push('|');
                    self.before = Before::Nothing;
                }
                '$' if self.options.multi_line => self.atom("$"),
                '$' if self.before_line_break => self.atom(r"(?=\n?\z)"),
                '$' => self.atom(r"\z"),
                '^' => self.atom("^"),
                '.' => self.atom("."),
                '*' | '+' | '?' => self.quantifier(&c.to_string())?,
                '{' => match self.count()? {
                    Some(count) => self.quantifier(&count)?,
                    None => self.literal('{'),
                },
                _ => self.literal(c),
            }
        }
        if self.open.is_empty() {
            Ok(())
        } else {
            Err(PatternError::Parentheses)
        }
    }

    fn quantifier(&mut self, text: &str) -> Result<()> {
        if self.before != Before::Atom {
            return Err(PatternError::Quantifier);
        }
        // Repeating what has no width changes nothing, and `fancy-regex` doesn't take it
        let empty_at = self.empty_at.take();
        match empty_at {
            Some(at) if text.starts_with(['*', '?']) || text.starts_with("{0,") => {
                self.out.truncate(at);
                self.out.push_str("(?:)");
            }
            Some(_) => {}
            None => self.out.push_str(text),
        }
        self.skip_space();
        if self.take('?') && empty_at.is_none() {
            self.out.push('?');
        }
        self.before = Before::Quantifier;
        Ok(())
    }

    fn number(&mut self) -> Option<u32> {
        let start = self.at;
        while self.peek().is_some_and(|c| c.is_ascii_digit()) {
            self.at += 1;
        }
        let digits: String = self.text[start..self.at].iter().collect();
        // One that is too large for .NET is far too large for a pattern as well
        (!digits.is_empty()).then(|| digits.parse().unwrap_or(u32::MAX))
    }

    /// `{2}`, `{2,}` or `{2,3}`, from behind the brace. Anything else is just a brace.
    fn count(&mut self) -> Result<Option<String>> {
        let start = self.at;
        let count = (|| {
            let least = self.number()?;
            let most = if self.take(',') { self.number() } else { Some(least) };
            self.take('}').then_some((least, most))
        })();
        let Some((least, most)) = count else {
            self.at = start;
            return Ok(None);
        };
        if most.is_some_and(|most| most < least) {
            return Err(PatternError::Range);
        }
        Ok(Some(format!("{{{least},{}}}", most.map_or(String::new(), |most| most.to_string()))))
    }

    fn enter(&mut self, text: &str) {
        self.enter_as(text, ")", None);
    }

    fn enter_as(&mut self, text: &str, close: &'static str, alternatives: Option<u8>) {
        let is_lookaround = close == ")" && ["(?=", "(?!", "(?<=", "(?<!"].contains(&text);
        self.open.push(Open { options: self.options, close, start: self.out.len(), is_lookaround, alternatives });
        self.out.push_str(text);
        self.before = Before::Nothing;
    }

    fn enter_group(&mut self, start: usize) {
        match self.groups.as_ref().and_then(|groups| groups.numbers.get(&start)) {
            Some(number) => self.enter(&format!("(?<g{number}>")),
            None => self.enter("(?:"),
        }
    }

    /// From behind the parenthesis, which is at `start`.
    fn group(&mut self, start: usize) -> Result<()> {
        if !self.take('?') {
            self.enter_group(start);
            return Ok(());
        }
        let wrong = |translator: &Self| {
            let end = (translator.at + 1).min(translator.text.len());
            PatternError::Group(translator.text[start..end].iter().collect())
        };
        match self.peek() {
            None => return Err(PatternError::Parentheses),
            Some(c @ (':' | '=' | '!' | '>')) => {
                self.at += 1;
                self.enter(&format!("(?{c}"));
            }
            Some('<') if matches!(self.text.get(self.at + 1), Some('=' | '!')) => {
                self.enter(if self.text[self.at + 1] == '=' { "(?<=" } else { "(?<!" });
                self.at += 2;
            }
            Some(quote @ ('<' | '\'')) => {
                let close = if quote == '<' { '>' } else { '\'' };
                // 0 is the whole match
                let named = name(self.text, self.at + 1, close);
                let Some((_, end)) = named.filter(|(name, _)| !name.trim_matches('0').is_empty()) else {
                    let rest = &self.text[self.at + 1..];
                    let inside = rest.iter().take_while(|c| **c != close);
                    let is_balancing = rest.contains(&close) && inside.clone().all(|c| is_word(*c) || *c == '-');
                    return Err(match is_balancing && inside.clone().any(|c| *c == '-') {
                        true => PatternError::Unsupported(format!("(?<{}>", inside.collect::<String>())),
                        false => wrong(self),
                    });
                };
                self.at = end;
                self.enter_group(start);
            }
            Some('#') => {
                // Leaves what is in front of it as it was
                self.at = comment_end(self.text, self.at).ok_or(PatternError::Parentheses)?;
            }
            Some('(') => {
                let known = name(self.text, self.at + 1, ')')
                    .and_then(|(name, end)| Some((self.groups.as_ref()?.of(&name)?, end)));
                if let Some((number, end)) = known {
                    self.at = end;
                    self.enter_as(&format!("(?(<g{number}>)"), ")", Some(1));
                } else {
                    if self.text.get(self.at + 1).is_some_and(char::is_ascii_digit) {
                        return Err(wrong(self));
                    }
                    // An expression, which counts as a lookahead when it isn't a lookaround already
                    self.at += 1;
                    self.enter_as("(?(", ")", Some(1));
                    let look = ["?=", "?!", "?<=", "?<!"]
                        .iter()
                        .find(|look| look.chars().eq(self.text[self.at..].iter().copied().take(look.len())));
                    self.at += look.map_or(0, |look| look.len());
                    self.enter_as(&format!("({}", look.unwrap_or(&"?=")), "))", None);
                }
            }
            Some(_) => {
                let from = self.at;
                let (options, end, has_colon) = read_options(self.text, from, self.options);
                let letters = &self.text[from..end.max(1) - 1];
                if !matches!(self.text.get(end - 1), Some(')' | ':')) {
                    return Err(wrong(self));
                }
                self.at = end;
                if letters.is_empty() && !has_colon {
                    return Err(wrong(self));
                }
                let flags = flags(letters);
                match (has_colon, flags.is_empty()) {
                    (true, _) => self.enter(&format!("(?{flags}:")),
                    (false, true) => {}
                    (false, false) => self.out.push_str(&format!("(?{flags})")),
                }
                if !has_colon {
                    self.before = Before::Nothing;
                }
                self.options = options;
            }
        }
        Ok(())
    }

    /// From behind the backslash, outside of a class.
    fn escape(&mut self) -> Result<()> {
        let start = self.at;
        match self.peek().ok_or(PatternError::TrailingBackslash)? {
            c @ ('b' | 'B' | 'A' | 'z') => {
                self.at += 1;
                // In parentheses because `\b{` has a meaning of its own
                self.atom(&format!(r"(?:\{c})"));
            }
            // Where the search starts: the start of the text, or behind the last match that was replaced
            'G' => {
                self.at += 1;
                self.atom(r"\G");
            }
            'Z' => {
                self.at += 1;
                self.atom(r"(?=\n?\z)");
            }
            'k' => {
                let close = match self.text.get(self.at + 1) {
                    Some('<') => '>',
                    Some('\'') => '\'',
                    _ => return Err(PatternError::Escape(r"\k".into())),
                };
                let name = name(self.text, self.at + 2, close);
                let (name, end) = name.ok_or_else(|| PatternError::Escape(r"\k".into()))?;
                let number = self.groups.as_ref().and_then(|groups| groups.of(&name));
                let number = number.ok_or_else(|| PatternError::Escape(format!(r"\k<{name}>")))?;
                self.at = end;
                self.atom(&format!(r"\k<g{number}>"));
            }
            '1'..='9' => {
                let number = self.number().unwrap_or(u32::MAX);
                if self.groups.as_ref().is_some_and(|groups| groups.has(number)) {
                    self.atom(&format!(r"\k<g{number}>"));
                    return Ok(());
                }
                // A single digit is always a group. More are the number of a character, if they can be
                if self.at - start == 1 || !self.text[start].is_digit(8) {
                    return Err(PatternError::Escape(format!(r"\{number}")));
                }
                self.at = start;
                let c = self.octal();
                self.literal(c);
            }
            _ => match self.escaped()? {
                Escape::Char(c) => self.literal(c),
                Escape::Class(class) => self.atom(&class),
            },
        }
        Ok(())
    }

    /// Up to three digits.
    fn octal(&mut self) -> char {
        let mut value = 0;
        for _ in 0..3 {
            let Some(digit) = self.peek().and_then(|c| c.to_digit(8)) else { break };
            value = value * 8 + digit;
            self.at += 1;
        }
        char::from(value as u8)
    }

    fn hex(&mut self, count: usize) -> Option<u32> {
        let digits: String = self.text.get(self.at..self.at + count)?.iter().collect();
        if !digits.chars().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        self.at += count;
        u32::from_str_radix(&digits, 16).ok()
    }

    /// What has the same meaning in and outside of a class, from behind the backslash.
    fn escaped(&mut self) -> Result<Escape> {
        let c = self.next().ok_or(PatternError::TrailingBackslash)?;
        let wrong = || PatternError::Escape(format!("\\{c}"));
        let c = match c {
            'd' | 'D' | 's' | 'S' | 'w' | 'W' => return Ok(Escape::Class(format!("\\{c}"))),
            'p' | 'P' => {
                let rest = self.text.get(self.at..).unwrap_or_default();
                let end = rest.iter().position(|c| *c == '}').filter(|_| rest[0] == '{').ok_or_else(wrong)?;
                let name: String = rest[1..end].iter().collect();
                self.at += end + 1;
                return match CATEGORIES.contains(&name.as_str()) {
                    true => Ok(Escape::Class(format!("\\{c}{{{name}}}"))),
                    false if name.starts_with("Is") || name == "Cs" => {
                        Err(PatternError::Unsupported(format!("\\{c}{{{name}}}")))
                    }
                    false => Err(PatternError::Escape(format!("\\{c}{{{name}}}"))),
                };
            }
            '0'..='7' => {
                self.at -= 1;
                self.octal()
            }
            'x' => self.hex(2).and_then(char::from_u32).ok_or_else(wrong)?,
            'u' => {
                let first = self.hex(4).ok_or_else(wrong)?;
                let halves = (0xD800..0xDC00).contains(&first)
                    && self.text.get(self.at..self.at + 2).is_some_and(|next| next == ['\\', 'u']);
                let code = if halves {
                    self.at += 2;
                    let second = self.hex(4).filter(|second| (0xDC00..0xE000).contains(second));
                    second.map(|second| 0x10000 + ((first - 0xD800) << 10) + (second - 0xDC00))
                } else {
                    Some(first)
                };
                let c = code.and_then(char::from_u32);
                c.ok_or_else(|| PatternError::Unsupported(format!("\\u{first:04X}")))?
            }
            'c' => {
                let letter = self.next().map(|c| c.to_ascii_uppercase());
                let letter = letter.filter(|c| ('@'..='_').contains(c)).ok_or_else(wrong)?;
                char::from(letter as u8 - b'@')
            }
            'a' => '\u{7}',
            'b' => '\u{8}',
            't' => '\t',
            'n' => '\n',
            'v' => '\u{B}',
            'f' => '\u{C}',
            'r' => '\r',
            'e' => '\u{1B}',
            c if is_word(c) => return Err(wrong()),
            c => c,
        };
        Ok(Escape::Char(c))
    }

    /// From behind the bracket (`RegexParser.ScanCharClass`).
    fn class(&mut self) -> Result<String> {
        let mut items = String::from(if self.take('^') { "[^" } else { "[" });
        let mut minus = None;
        let mut range: Option<char> = None;
        let mut is_first = true;
        loop {
            let c = self.next().ok_or(PatternError::Class)?;
            let is_start = std::mem::take(&mut is_first);
            let mut is_escaped = false;
            let c = match c {
                ']' if !is_start => break,
                '\\' => {
                    is_escaped = true;
                    match self.escaped()? {
                        Escape::Char(c) => c,
                        Escape::Class(_) if range.is_some() => return Err(PatternError::Range),
                        Escape::Class(class) => {
                            items.push_str(&class);
                            continue;
                        }
                    }
                }
                c => c,
            };
            if let Some(from) = range.take() {
                if c == '[' && !is_escaped {
                    push_literal(&mut items, from);
                    minus = Some(self.class()?);
                } else if from > c {
                    return Err(PatternError::Range);
                } else {
                    push_literal(&mut items, from);
                    items.push('-');
                    push_literal(&mut items, c);
                }
            } else if self.peek() == Some('-') && self.text.get(self.at + 1).is_some_and(|next| *next != ']') {
                self.at += 1;
                range = Some(c);
            } else if c == '-' && !is_escaped && !is_start && self.take('[') {
                minus = Some(self.class()?);
            } else {
                push_literal(&mut items, c);
            }
            if minus.is_some() {
                // Has to be the last thing in it
                if !self.take(']') {
                    return Err(PatternError::Class);
                }
                break;
            }
        }
        items.push(']');
        Ok(match minus {
            // A class of nothing else, `[-[a]]`, can't come up: the `-` would be the first character
            Some(minus) => format!("[{items}--{minus}]"),
            None => items,
        })
    }
}

/// Without those that are only for this module.
fn flags(letters: &[char]) -> String {
    let (mut on, mut off) = (String::new(), String::new());
    let mut is_on = true;
    for letter in letters {
        match letter.to_ascii_lowercase() {
            '-' => is_on = false,
            '+' => is_on = true,
            letter @ ('i' | 'm' | 's') => {
                on.retain(|other| other != letter);
                off.retain(|other| other != letter);
                if is_on { &mut on } else { &mut off }.push(letter);
            }
            _ => {}
        }
    }
    if off.is_empty() {
        on
    } else {
        format!("{on}-{off}")
    }
}

const CATEGORIES: [&str; 36] = [
    "L", "Lu", "Ll", "Lt", "Lm", "Lo", "M", "Mn", "Mc", "Me", "N", "Nd", "Nl", "No", "P", "Pc", "Pd", "Ps", "Pe", "Pi",
    "Pf", "Po", "S", "Sm", "Sc", "Sk", "So", "Z", "Zs", "Zl", "Zp", "C", "Cc", "Cf", "Cn", "Co",
];

#[cfg(test)]
mod tests {
    use super::*;

    fn matches(pattern: &str, text: &str) -> Result<bool> {
        Pattern::with(pattern.to_owned(), false)?.is_match(text, &Clock::default())
    }

    #[test]
    fn finds_every_place() {
        let find = |pattern: &str, text: &str| {
            Pattern::with(pattern.to_owned(), false).unwrap().find_all(text, &Clock::default()).unwrap()
        };
        assert_eq!(find("a+", "aa b ä aaa"), [0..2, 8..11]);
        assert_eq!(find("x*", "ab"), [0..0, 1..1, 2..2]);
        assert!(find("c", "ab").is_empty());
    }

    /// Of .NET, in `tests/fixtures/param_search_engine/patterns.json`.
    #[test]
    fn as_in_dotnet() {
        #[derive(serde::Deserialize)]
        #[serde(rename_all = "PascalCase")]
        struct Case {
            pattern: String,
            ignore_case: bool,
            /// A 1 for each text that matches. `None` when .NET refuses the pattern.
            matches: Option<String>,
        }
        #[derive(serde::Deserialize)]
        #[serde(rename_all = "PascalCase")]
        struct Cases {
            texts: Vec<String>,
            patterns: Vec<Case>,
        }
        let file = include_str!("../../ed-param/tests/fixtures/param_search_engine/patterns.json");
        let cases: Cases = serde_json::from_str(file).unwrap();
        let mut wrong = Vec::new();
        let mut unsupported = 0;
        for case in &cases.patterns {
            let ours = Pattern::with(case.pattern.clone(), case.ignore_case).and_then(|pattern| {
                let clock = Clock::default();
                let texts = cases.texts.iter();
                texts
                    .map(|text| Ok(if pattern.is_match(text, &clock)? { "1" } else { "0" }))
                    .collect::<Result<String>>()
            });
            match (&ours, &case.matches) {
                (Err(_), None) => {}
                (Err(PatternError::Unsupported(_)), _) => unsupported += 1,
                (Err(PatternError::Other(_) | PatternError::TooSlow), _) => {
                    wrong.push((&case.pattern, format!("{ours:?}")))
                }
                (Ok(ours), Some(theirs)) if ours == theirs => {}
                _ => wrong.push((&case.pattern, format!("{ours:?} instead of {:?}", case.matches))),
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
        assert_eq!(unsupported, 6);
    }

    /// Of .NET, in `tests/fixtures/mass_edit_engine/replace.json`.
    #[test]
    fn replaces_as_dotnet() {
        #[derive(serde::Deserialize)]
        #[serde(rename_all = "PascalCase")]
        struct Case {
            pattern: String,
            with: String,
            /// For each text. `None` when .NET refuses the pattern.
            results: Option<Vec<String>>,
        }
        #[derive(serde::Deserialize)]
        #[serde(rename_all = "PascalCase")]
        struct Cases {
            texts: Vec<String>,
            replacements: Vec<Case>,
        }
        let file = include_str!("../../ed-param/tests/fixtures/mass_edit_engine/replace.json");
        let cases: Cases = serde_json::from_str(file).unwrap();
        let mut wrong = Vec::new();
        let mut unsupported = 0;
        for Case { pattern, with, results } in &cases.replacements {
            let clock = Clock::default();
            let ours = Replacer::new(pattern, with).and_then(|replacer| {
                let texts = cases.texts.iter();
                texts.map(|text| replacer.replace(text, &clock)).collect::<Result<Vec<_>>>()
            });
            match (&ours, results) {
                (Err(PatternError::Unsupported(_)), _) => unsupported += 1,
                (Ok(ours), Some(theirs)) if ours == theirs => {}
                (Err(_), None) => {}
                // .NET takes a number that is too large for a mistake, and only that. Here it is no group, like $9
                (Ok(_), None) if with == "$99999999999" => {}
                // There the last pass of the loop matches nothing
                (Ok(ours), Some(_)) if pattern == "(a*)*" && ours[1] == "<a><>b<>c<>" => {}
                _ => wrong.push((pattern, with, ours, results)),
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
        assert_eq!(unsupported, 1);
    }

    #[test]
    fn ends() {
        // These take .NET forever as well, and its regexes end after 250 ms
        let text = "a".repeat(40) + "b";
        assert_eq!(matches("^(a+)+$", &text), Ok(false));
        let start = Instant::now();
        assert_eq!(matches(r"^(?=a)(a+)+\1$", &text), Err(PatternError::TooSlow));
        assert!(start.elapsed() < Duration::from_secs(3), "{:?}", start.elapsed());
    }

    #[test]
    fn refuses_what_is_too_large() {
        let start = Instant::now();
        let nested = "(".repeat(5000) + &")".repeat(5000);
        for pattern in [r"((\w{1000}){1000}){1000}", "a{0,99999999999}", &nested] {
            assert!(Pattern::with(pattern.to_owned(), true).is_err(), "{:.60}", pattern);
        }
        assert!(start.elapsed() < Duration::from_secs(5), "{:?}", start.elapsed());
    }
}
