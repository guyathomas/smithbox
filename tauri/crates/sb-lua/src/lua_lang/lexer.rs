use super::chars::{class, CharClass};
use super::problem::{LuaMessage, LuaProblem};
use super::source::LuaSource;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LuaTokenKind {
    Name,
    Keyword,
    Number,
    String,
    Comment,
    Symbol,
    EndOfFile,
    Error,
}

/// One token of Lua 5.0 source: its kind and place. `LuaSource::slice` has its text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LuaToken {
    pub kind: LuaTokenKind,
    /// Which keyword or symbol it is; empty for the other kinds
    pub word: &'static str,
    /// In UTF-16 units, as every position
    pub start: usize,
    pub length: usize,
    /// 1-based
    pub line: usize,
    /// 1-based
    pub column: usize,
}

impl LuaToken {
    pub fn is(&self, symbol_or_keyword: &str) -> bool {
        !self.word.is_empty() && self.word == symbol_or_keyword
    }

    pub fn end(&self) -> usize {
        self.start + self.length
    }
}

pub const KEYWORDS: [&str; 21] = [
    "and", "break", "do", "else", "elseif", "end", "false", "for", "function", "if", "in", "local", "nil", "not", "or",
    "repeat", "return", "then", "true", "until", "while",
];

// Longest first
const SYMBOLS: [&str; 24] = [
    "...", "..", "==", "~=", "<=", ">=", "+", "-", "*", "/", "^", "=", "<", ">", "(", ")", "{", "}", "[", "]", ";",
    ":", ",", ".",
];

pub(super) fn is_keyword(name: &str) -> bool {
    KEYWORDS.contains(&name)
}

const NEWLINE: u16 = b'\n' as u16;

struct Lexer<'a> {
    source: &'a LuaSource,
    src: Vec<u16>,
    i: usize,
    line: usize,
    line_start: usize,
    tokens: Vec<LuaToken>,
    problems: Option<&'a mut Vec<LuaProblem>>,
}

/// Splits Lua 5.0 source into tokens: the language FromSoftware's AI scripts are written in (and the game's loader parses
/// when a binder holds text). Lua 5.0 has no '#', '%' or '::'/goto, and no '\z', hex or long-bracket levels ('[==['):
/// those are reported, so a newer-Lua habit fails here instead of in the game.
///
/// The tokens don't include comments unless asked for (the parser reads none), and end with an `EndOfFile` token.
/// Problems are added to the list.
pub fn tokenize(source: &LuaSource, problems: Option<&mut Vec<LuaProblem>>, keep_comments: bool) -> Vec<LuaToken> {
    let src = source.as_str().encode_utf16().collect();
    let mut lexer = Lexer { source, src, i: 0, line: 1, line_start: 0, tokens: Vec::new(), problems };
    lexer.run(keep_comments);
    lexer.tokens
}

impl Lexer<'_> {
    fn run(&mut self, keep_comments: bool) {
        while let Some(&c) = self.src.get(self.i) {
            if c == NEWLINE {
                self.new_line();
                continue;
            }

            if class(c) == CharClass::Space {
                self.i += 1;
                continue;
            }

            let (start, start_line, start_col) = (self.i, self.line, self.i - self.line_start + 1);
            let add = |lexer: &mut Self, kind, word| {
                // The C# throws if a string's last character is a backslash, which skips past the end
                lexer.i = lexer.i.min(lexer.src.len());
                let length = lexer.i - start;
                lexer.tokens.push(LuaToken { kind, word, start, length, line: start_line, column: start_col });
            };

            // Comments: -- to the end of the line, or --[[ ... ]]
            if c == u16::from(b'-') && self.peek(1) == '-' {
                self.i += 2;
                if self.peek(0) == '[' && self.peek(1) == '[' {
                    if !self.skip_long_bracket() {
                        self.problem(start, LuaMessage::UnfinishedLongComment);
                    }
                } else {
                    self.skip_while(|unit| unit != NEWLINE);
                }

                if keep_comments {
                    add(self, LuaTokenKind::Comment, "");
                }
                continue;
            }

            if class(c).is_letter() || c == u16::from(b'_') {
                self.skip_while(|unit| class(unit).is_letter_or_digit() || unit == u16::from(b'_'));
                let text = self.source.slice(start, self.i - start);
                match KEYWORDS.iter().find(|&&keyword| keyword == text) {
                    Some(keyword) => add(self, LuaTokenKind::Keyword, keyword),
                    None => add(self, LuaTokenKind::Name, ""),
                }
                continue;
            }

            let is_digit = |i: usize| self.src.get(i).is_some_and(|&unit| class(unit) == CharClass::Digit);
            if is_digit(self.i) || c == u16::from(b'.') && is_digit(self.i + 1) {
                // Lua 5.0 numbers: digits, '.', exponent (no hex)
                let mut previous = '\0';
                while self.i < self.src.len() {
                    let d = self.peek(0);
                    if !(class(self.src[self.i]).is_letter_or_digit()
                        || d == '.'
                        || matches!(d, '+' | '-') && matches!(previous, 'e' | 'E'))
                    {
                        break;
                    }
                    previous = d;
                    self.i += 1;
                }
                let text = self.source.slice(start, self.i - start);
                if parse_number(text).is_none() {
                    self.problem(start, LuaMessage::BadNumber(text.to_owned()));
                }
                add(self, LuaTokenKind::Number, "");
                continue;
            }

            if c == u16::from(b'"') || c == u16::from(b'\'') {
                self.i += 1;
                if !self.skip_string(c) {
                    self.problem(start, LuaMessage::UnfinishedString);
                }
                add(self, LuaTokenKind::String, "");
                continue;
            }

            if c == u16::from(b'[') && self.peek(1) == '[' {
                if !self.skip_long_bracket() {
                    self.problem(start, LuaMessage::UnfinishedLongString);
                }
                add(self, LuaTokenKind::String, "");
                continue;
            }

            let rest = &self.src[self.i..];
            let symbol =
                SYMBOLS.iter().find(|s| s.len() <= rest.len() && s.bytes().zip(rest).all(|(a, &b)| u16::from(a) == b));
            if let Some(symbol) = symbol {
                self.i += symbol.len();
                add(self, LuaTokenKind::Symbol, symbol);
                continue;
            }

            // Not Lua 5.0. A character of two units gives two tokens with a problem each, as in the C#, but both name
            // the whole character rather than half of it
            self.i += 1;
            let message = match self.source.slice(start, 1).chars().next().unwrap_or_default() {
                '#' => LuaMessage::NoLengthOperator,
                '%' => LuaMessage::NoModuloOperator,
                character => LuaMessage::UnexpectedCharacter(character),
            };
            self.problem(start, message);
            add(self, LuaTokenKind::Error, "");
        }

        self.tokens.push(LuaToken {
            kind: LuaTokenKind::EndOfFile,
            word: "",
            start: self.src.len(),
            length: 0,
            line: self.line,
            column: self.i - self.line_start + 1,
        });
    }

    fn problem(&mut self, at: usize, message: LuaMessage) {
        let column = at as isize - self.line_start as isize + 1;
        if let Some(problems) = &mut self.problems {
            problems.push(LuaProblem { line: self.line, column, message });
        }
    }

    /// The unit so far ahead, if it is ASCII; else '\0', as at the end
    fn peek(&self, ahead: usize) -> char {
        self.src
            .get(self.i + ahead)
            .and_then(|&unit| u8::try_from(unit).ok())
            .filter(u8::is_ascii)
            .map_or('\0', char::from)
    }

    fn new_line(&mut self) {
        self.i += 1;
        self.line += 1;
        self.line_start = self.i;
    }

    fn skip_while(&mut self, matches: impl Fn(u16) -> bool) {
        while self.src.get(self.i).copied().is_some_and(&matches) {
            self.i += 1;
        }
    }

    /// Skips the rest of a quoted string; false if it doesn't close
    fn skip_string(&mut self, quote: u16) -> bool {
        while let Some(&d) = self.src.get(self.i) {
            if d == u16::from(b'\\') {
                // An escaped newline continues the string
                if self.peek(1) == '\n' {
                    self.i += 1;
                    self.new_line();
                } else {
                    self.i += 2;
                }
                continue;
            }
            if d == NEWLINE {
                break;
            }
            self.i += 1;
            if d == quote {
                return true;
            }
        }
        false
    }

    /// Skips [[ ... ]] (Lua 5.0 nests them); false if it doesn't close
    fn skip_long_bracket(&mut self) -> bool {
        self.i += 2;
        let mut depth = 1;
        while self.i < self.src.len() {
            match (self.peek(0), self.peek(1)) {
                ('\n', _) => self.new_line(),
                ('[', '[') => {
                    depth += 1;
                    self.i += 2;
                }
                (']', ']') => {
                    self.i += 2;
                    depth -= 1;
                    if depth == 0 {
                        return true;
                    }
                }
                _ => self.i += 1,
            }
        }
        false
    }
}

/// `double.TryParse` of a number token. It has no spaces or sign, and .NET, unlike this lexer, only knows ASCII digits.
pub(super) fn parse_number(text: &str) -> Option<f64> {
    text.parse().ok().filter(|_| text.starts_with(|c: char| c.is_ascii_digit() || c == '.'))
}
