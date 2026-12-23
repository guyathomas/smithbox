//! `LuaLexer.ShiftJis` and `FindUnencodable`: the encoding of the games' Lua files. Unlike the encoding other files are
//! read and written with (`sb_io::encoding`), it only knows what goes both ways: it refuses a character Shift-JIS doesn't
//! have, rather than writing a similar one, and reads bytes no character is written as as '?'. Those are damaged ones, but
//! also the second place some characters have in the code page (≒ is 81 E0, but also 87 90).

use sb_io::encoding::{decode_shift_jis, encode_shift_jis};

/// A character Shift-JIS can't store, and its place (line and column are 1-based).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("Line {line}, column {column}: '{character}' can't be stored in Shift-JIS, the encoding the game reads.")]
pub struct LuaUnencodable {
    pub line: usize,
    pub column: usize,
    pub character: char,
}

impl LuaUnencodable {
    /// The localization key of its text, which takes line, column and character.
    pub const KEY: &'static str = "LUA_Data_Unencodable";
}

/// The text of a source file. Never fails.
pub fn decode(data: &[u8]) -> String {
    let text = decode_shift_jis(data);
    if encode_shift_jis(&text) == data {
        return text;
    }

    let mut rest = data;
    text.chars()
        .map(|c| {
            // One of these starts a pair, whatever comes after it
            let is_pair = matches!(rest, [0x81..=0x9F | 0xE0..=0xFC, _, ..]);
            let (bytes, after) = rest.split_at(rest.len().min(1 + usize::from(is_pair)));
            rest = after;
            if encode_shift_jis(c.encode_utf8(&mut [0; 4])) == bytes {
                c
            } else {
                '?'
            }
        })
        .collect()
}

/// The text's bytes, or the first character that has none.
pub fn encode(text: &str) -> Result<Vec<u8>, LuaUnencodable> {
    let bytes = encode_shift_jis(text);
    match first_changed(text, &bytes) {
        Some(bad) => Err(bad),
        None => Ok(bytes),
    }
}

/// The first character Shift-JIS can't encode, and its place; `None` if all can be.
pub fn find_unencodable(text: &str) -> Option<LuaUnencodable> {
    if text.is_ascii() {
        return None;
    }
    first_changed(text, &encode_shift_jis(text))
}

/// The first character that doesn't come back from its bytes: it was written as a similar one, or as '?'.
fn first_changed(text: &str, bytes: &[u8]) -> Option<LuaUnencodable> {
    let decoded = decode_shift_jis(bytes);
    let mut decoded = decoded.chars();
    let (mut line, mut column) = (1, 1);
    for character in text.chars() {
        // A character outside the basic plane was written as two, but never reaches the second
        if decoded.next() != Some(character) {
            return Some(LuaUnencodable { line, column, character });
        }
        if character == '\n' {
            line += 1;
            column = 1;
        } else {
            column += 1;
        }
    }
    None
}
