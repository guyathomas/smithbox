//! A script's text, with positions counted as in the C# and in the page's editor: in UTF-16 units.

use super::lexer::LuaToken;

/// How many UTF-16 units apart the noted places in a text are.
const STEP: usize = 32;

/// A script's text. Every position and length in this module counts UTF-16 units, as .NET strings and the page's editor
/// do; this finds the text of a range of them without walking through all that is before it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LuaSource {
    text: String,
    /// For each multiple of `STEP`, the character that unit belongs to: its first unit, and where it is in the text in
    /// bytes. Empty if the text is ASCII, where both are the same.
    marks: Vec<(usize, usize)>,
    /// In UTF-16 units
    length: usize,
}

impl LuaSource {
    pub fn new(text: impl Into<String>) -> Self {
        let text = text.into();
        if text.is_ascii() {
            return Self { length: text.len(), text, marks: Vec::new() };
        }
        let mut marks = Vec::with_capacity(text.len() / STEP + 1);
        let mut length = 0;
        for (at, c) in text.char_indices() {
            if marks.len() * STEP < length + c.len_utf16() {
                marks.push((length, at));
            }
            length += c.len_utf16();
        }
        Self { text, marks, length }
    }

    pub fn as_str(&self) -> &str {
        &self.text
    }

    /// The length in UTF-16 units
    pub fn len(&self) -> usize {
        self.length
    }

    pub fn is_empty(&self) -> bool {
        self.length == 0
    }

    /// The text of a range of UTF-16 units, without what is past the end. A range that starts or ends in the middle of
    /// a character has all of it, since half of one isn't text.
    pub fn slice(&self, start: usize, length: usize) -> &str {
        if length == 0 {
            return "";
        }
        let from = self.byte_at(start, false);
        let to = self.byte_at(start.saturating_add(length), true);
        self.text.get(from..to).unwrap_or_default()
    }

    /// A token's text
    pub fn text(&self, token: &LuaToken) -> &str {
        self.slice(token.start, token.length)
    }

    /// Where a UTF-16 unit is in the text, in bytes; for one in the middle of a character, the character's start or end.
    fn byte_at(&self, unit: usize, round_up: bool) -> usize {
        if unit >= self.length {
            return self.text.len();
        }
        let Some(&(mut at, mut byte)) = self.marks.get(unit / STEP) else { return unit };
        for c in self.text.get(byte..).unwrap_or_default().chars() {
            let next = at + c.len_utf16();
            if next > unit {
                return if round_up && at < unit { byte + c.len_utf8() } else { byte };
            }
            at = next;
            byte += c.len_utf8();
        }
        byte
    }
}
