//! Splits an ASCII FBX file into names, values and braces.

use sb_io::{Error, Result};
use std::borrow::Cow;
use std::fmt;

#[derive(Debug, PartialEq)]
pub enum Token<'a> {
    /// The end of the file.
    End,
    /// A word before a colon.
    Name(&'a str),
    /// What stands between quotes.
    Text(Cow<'a, str>),
    /// Something that starts like a number.
    Number(&'a str),
    Word(&'a str),
    Comma,
    Open,
    Close,
    /// The digits after a `*`.
    Count(&'a str),
}

impl fmt::Display for Token<'_> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::End => write!(f, "the end of the file"),
            Self::Name(text) => write!(f, "'{text}:'"),
            Self::Text(_) => write!(f, "a text in quotes"),
            Self::Number(text) | Self::Word(text) => write!(f, "'{text}'"),
            Self::Comma => write!(f, "','"),
            Self::Open => write!(f, "'{{'"),
            Self::Close => write!(f, "'}}'"),
            Self::Count(digits) => write!(f, "'*{digits}'"),
        }
    }
}

pub struct Lexer<'a> {
    /// What hasn't been read yet.
    rest: &'a str,
    line: usize,
    /// The version in the first comment that has one, such as `; FBX 7.4.0 project file`.
    pub comment_version: Option<i32>,
}

impl<'a> Lexer<'a> {
    pub fn new(text: &'a str) -> Self {
        Self { rest: text.strip_prefix('\u{FEFF}').unwrap_or(text), line: 1, comment_version: None }
    }

    pub fn error(&self, message: impl fmt::Display) -> Error {
        Error::invalid_data(format!("ASCII FBX, line {}: {message}", self.line))
    }

    pub fn next(&mut self) -> Result<Token<'a>> {
        self.skip_space_and_comments()?;
        let Some(first) = self.rest.chars().next() else {
            return Ok(Token::End);
        };
        match first {
            '{' => Ok(self.symbol(Token::Open)),
            '}' => Ok(self.symbol(Token::Close)),
            ',' => Ok(self.symbol(Token::Comma)),
            '"' => self.text(),
            '*' => self.count(),
            'a'..='z' | 'A'..='Z' | '_' => Ok(self.word()),
            '0'..='9' | '-' | '+' | '.' => {
                let is_part = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.' | b'#');
                Ok(Token::Number(self.take_while(is_part)))
            }
            other => Err(self.error(format!("unexpected character '{other}'"))),
        }
    }

    fn symbol(&mut self, token: Token<'a>) -> Token<'a> {
        self.rest = &self.rest[1..];
        token
    }

    /// The bytes of ASCII at the start that `is_part` accepts.
    fn take_while(&mut self, is_part: impl Fn(u8) -> bool) -> &'a str {
        let length = self.rest.bytes().position(|b| !is_part(b)).unwrap_or(self.rest.len());
        let (taken, rest) = self.rest.split_at(length);
        self.rest = rest;
        taken
    }

    fn text(&mut self) -> Result<Token<'a>> {
        let Some((text, rest)) = self.rest[1..].split_once('"') else {
            return Err(self.error("a string has no closing quote"));
        };
        self.rest = rest;
        self.line += text.matches('\n').count();
        Ok(Token::Text(if text.contains('&') { text.replace("&quot;", "\"").into() } else { text.into() }))
    }

    fn count(&mut self) -> Result<Token<'a>> {
        self.rest = &self.rest[1..];
        match self.take_while(|b| b.is_ascii_digit()) {
            "" => Err(self.error("'*' without an array count")),
            digits => Ok(Token::Count(digits)),
        }
    }

    fn word(&mut self) -> Token<'a> {
        let word = self.take_while(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'|' | b'-' | b'.'));
        match self.rest.trim_start_matches([' ', '\t']).strip_prefix(':') {
            Some(rest) => {
                self.rest = rest;
                Token::Name(word)
            }
            None => Token::Word(word),
        }
    }

    fn skip_space_and_comments(&mut self) -> Result<()> {
        loop {
            let space = self.take_while(|b| matches!(b, b' ' | b'\t' | b'\r' | b'\n'));
            self.line += space.bytes().filter(|&b| b == b'\n').count();
            if !self.rest.starts_with(';') {
                return Ok(());
            }
            let comment = self.take_while(|b| b != b'\n');
            if self.comment_version.is_none() {
                self.comment_version = self.version_in(comment)?;
            }
        }
    }

    /// The version after the first `FBX` that has one: 7.4.0 is 7400.
    fn version_in(&self, comment: &str) -> Result<Option<i32>> {
        let version = comment.match_indices("FBX").find_map(|(at, name)| version_numbers(&comment[at + name.len()..]));
        let Some(numbers) = version else {
            return Ok(None);
        };
        let mut version = 0i32;
        for (digits, factor) in numbers.into_iter().zip([1000, 100, 10]) {
            let number: i32 = digits.parse().map_err(|_| self.error(format!("bad version number {digits}")))?;
            version = version.wrapping_add(number.wrapping_mul(factor));
        }
        Ok(Some(version))
    }
}

/// The three numbers of ` 7.4.0 ...`.
fn version_numbers(text: &str) -> Option<[&str; 3]> {
    let number = |text: &'_ str| text.bytes().take_while(u8::is_ascii_digit).count();
    let start = text.trim_start();
    if start.len() == text.len() {
        return None;
    }
    let (major, rest) = start.split_at(number(start));
    let rest = rest.strip_prefix('.')?;
    let (minor, rest) = rest.split_at(number(rest));
    let rest = rest.strip_prefix('.')?;
    let patch = &rest[..number(rest)];
    let numbers = [major, minor, patch];
    numbers.iter().all(|n| !n.is_empty()).then_some(numbers)
}
