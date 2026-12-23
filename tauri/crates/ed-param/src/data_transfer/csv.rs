//! The text format: records, one in each line, of fields with a delimiter between them.
//!
//! A field that holds the delimiter, a quote or a line break, or begins or ends with a space, is in quotes, with the
//! quotes in it doubled. Other fields are read without the spaces and tabs around them, unless one of these is the
//! delimiter.

use std::borrow::Cow;

use sb_contract::{AppError, Result};
use sb_settings::Localization;

/// The delimiter as the setting has it: its first character. The text `\t` is a tab, as many people write it.
pub(super) fn delimiter(setting: &str, words: &Localization) -> Result<char> {
    let delimiter = match setting {
        "\\t" => '\t',
        setting => setting.chars().next().unwrap_or(','),
    };
    match matches!(delimiter, '"' | '\n' | '\r') {
        true => Err(AppError::invalid(words.get("PARAM_DataTransfer_Invalid_Delimiter"))),
        false => Ok(delimiter),
    }
}

/// Adds a field, in quotes if it needs them.
pub(super) fn push_field(out: &mut String, text: &str, delimiter: char) {
    let needs_quotes = text.contains([delimiter, '"', '\n', '\r'])
        || text.starts_with(char::is_whitespace)
        || text.ends_with(char::is_whitespace);
    match needs_quotes {
        true => push_quoted(out, text),
        false => out.push_str(text),
    }
}

/// Old files have the word `null` for a row without a name, so one that is called that is in quotes.
pub(super) fn push_name(out: &mut String, name: &str, delimiter: char) {
    match name {
        "null" => push_quoted(out, name),
        name => push_field(out, name, delimiter),
    }
}

fn push_quoted(out: &mut String, text: &str) {
    out.push('"');
    for (index, part) in text.split('"').enumerate() {
        out.push_str(if index > 0 { "\"\"" } else { "" });
        out.push_str(part);
    }
    out.push('"');
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Field<'a> {
    pub text: Cow<'a, str>,
    pub is_quoted: bool,
}

impl Field<'_> {
    /// As the name of a row.
    pub fn name(&self) -> &str {
        if !self.is_quoted && self.text == "null" {
            return "";
        }
        &self.text
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Record<'a> {
    /// The line it begins in, from 1.
    pub line: usize,
    pub fields: Vec<Field<'a>>,
}

impl Record<'_> {
    pub fn text(&self, index: usize) -> &str {
        self.fields.get(index).map_or("", |field| &field.text)
    }

    /// Of a header: which columns have a name.
    pub fn named(&self) -> Vec<bool> {
        self.fields.iter().map(|field| !field.text.is_empty()).collect()
    }

    /// The first value that isn't in a column with a name. Empty ones don't count: spreadsheets add delimiters.
    pub fn stray(&self, named: &[bool]) -> Option<usize> {
        self.fields.iter().enumerate().position(|(at, field)| !field.text.is_empty() && named.get(at) != Some(&true))
    }
}

/// The records of a text, without its empty lines.
pub(super) fn read<'a>(text: &'a str, delimiter: char, words: &Localization) -> Result<Vec<Record<'a>>> {
    let mut reader = Reader { rest: text.strip_prefix('\u{feff}').unwrap_or(text), delimiter, line: 1 };
    let unclosed = |line| AppError::invalid(words.format("PARAM_DataTransfer_Open_Quote", &[&line]));
    let mut records = Vec::new();
    while !reader.rest.is_empty() {
        let line = reader.line;
        let mut fields = Vec::new();
        while reader.field(&mut fields).map_err(unclosed)? {}
        let is_empty = matches!(&fields[..], [field] if field.text.is_empty() && !field.is_quoted);
        if !is_empty {
            records.push(Record { line, fields });
        }
    }
    Ok(records)
}

struct Reader<'a> {
    rest: &'a str,
    delimiter: char,
    line: usize,
}

impl<'a> Reader<'a> {
    /// Reads a field and what ends it. Whether another one follows in the record; fails with the line of a quote that
    /// is never closed.
    fn field(&mut self, fields: &mut Vec<Field<'a>>) -> Result<bool, usize> {
        let ends = |c: char| c == self.delimiter || c == '\n';
        let begin = self.rest.find(|c: char| ends(c) || !c.is_whitespace()).unwrap_or(self.rest.len());
        let field = match self.rest[begin..].strip_prefix('"') {
            Some(rest) => {
                self.rest = rest;
                Field { text: self.quoted()?, is_quoted: true }
            }
            None => {
                let text = self.rest_of_field();
                Field { text: self.trimmed(text), is_quoted: false }
            }
        };
        fields.push(field);
        let mut rest = self.rest.chars();
        let end = rest.next();
        self.rest = rest.as_str();
        self.line += usize::from(end == Some('\n'));
        Ok(end == Some(self.delimiter))
    }

    /// From behind the opening quote. What stands behind the closing one belongs to the field too.
    fn quoted(&mut self) -> Result<Cow<'a, str>, usize> {
        let line = self.line;
        let mut text = Cow::Borrowed("");
        loop {
            let (part, rest) = self.rest.split_once('"').ok_or(line)?;
            self.line += part.matches('\n').count();
            push(&mut text, part);
            match rest.strip_prefix('"') {
                Some(rest) => {
                    push(&mut text, "\"");
                    self.rest = rest;
                }
                None => {
                    self.rest = rest;
                    break;
                }
            }
        }
        let rest = self.rest_of_field();
        if !rest.trim().is_empty() {
            text.to_mut().push_str(&rest);
        }
        Ok(text)
    }

    /// Up to the end of the field. The line break can have two characters.
    fn rest_of_field(&mut self) -> Cow<'a, str> {
        let end = self.rest.find([self.delimiter, '\n']).unwrap_or(self.rest.len());
        let (text, rest) = self.rest.split_at(end);
        self.rest = rest;
        match text.strip_suffix('\r').unwrap_or(text) {
            text if text.contains('\r') => Cow::Owned(text.replace('\r', "")),
            text => Cow::Borrowed(text),
        }
    }

    fn trimmed(&self, text: Cow<'a, str>) -> Cow<'a, str> {
        let is_blank = |c| matches!(c, ' ' | '\t');
        match text {
            text if is_blank(self.delimiter) => text,
            Cow::Borrowed(text) => Cow::Borrowed(text.trim_matches(is_blank)),
            Cow::Owned(text) => Cow::Owned(text.trim_matches(is_blank).to_owned()),
        }
    }
}

fn push<'a>(text: &mut Cow<'a, str>, part: &'a str) {
    if text.is_empty() {
        *text = Cow::Borrowed(part);
    } else if !part.is_empty() {
        text.to_mut().push_str(part);
    }
}
