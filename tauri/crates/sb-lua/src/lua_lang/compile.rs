//! `LuaCompile`: a script's text as Lua 5.0 bytecode, the form the games ship their scripts in.

use super::decompile::{is_incomplete, to_text};
use super::lexer::{tokenize, LuaTokenKind};
use super::parser::parse;
use super::shift_jis::{encode, find_unencodable, LuaUnencodable};
use super::source::LuaSource;
use crate::lua50_compiler;
use sb_io::encoding::encode_shift_jis;

/// Why a script can't be compiled.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LuaCompileError {
    #[error(transparent)]
    Unencodable(#[from] LuaUnencodable),
    /// Lua's own message, which starts with the entry's name and the line
    #[error("{0}")]
    Lua(String),
}

/// The bytes to give the compiler for a script's text.
pub fn compiler_source(text: &str) -> Result<Vec<u8>, LuaUnencodable> {
    match find_unencodable(text) {
        Some(bad) => Err(bad),
        None => encode(&escape_trail_bytes(text)),
    }
}

/// The text compiled, with its line numbers and local names. `entry_name` is the script's name in its binder.
pub fn to_bytecode(text: &str, entry_name: &str) -> Result<Vec<u8>, LuaCompileError> {
    let chunk_name = encode(&format!("@{entry_name}"))?;
    lua50_compiler::compile(&compiler_source(text)?, &chunk_name).map_err(|e| LuaCompileError::Lua(e.to_string()))
}

/// Some Shift-JIS characters (表, ソ, 能, ...) end with the byte of a backslash, which Lua reads as the start of an escape:
/// it would drop the byte, or run past the end of the string. In quoted strings that byte is doubled, so the compiled string
/// holds the character as written.
///
/// The C# throws at a character Shift-JIS doesn't have; it is left alone here.
pub fn escape_trail_bytes(text: &str) -> String {
    if text.is_ascii() {
        return text.to_owned();
    }
    let source = LuaSource::new(text);
    let mut escaped = String::with_capacity(text.len() + 16);
    let mut copied = 0;

    for token in tokenize(&source, None, false) {
        let quoted = source.text(&token);
        // [[long strings]] have no escapes
        if token.kind != LuaTokenKind::String || quoted.starts_with('[') {
            continue;
        }
        escaped.push_str(source.slice(copied, token.start - copied));
        for c in quoted.chars() {
            escaped.push(c);
            if ends_with_backslash(c) {
                escaped.push('\\');
            }
        }
        copied = token.end();
    }
    escaped.push_str(source.slice(copied, usize::MAX));
    escaped
}

fn ends_with_backslash(c: char) -> bool {
    let mut buffer = [0; 4];
    let c = &*c.encode_utf8(&mut buffer);
    !c.is_ascii() && matches!(encode_shift_jis(c)[..], [_, b'\\']) && find_unencodable(c).is_none()
}

/// Whether bytecode can be opened again as complete text. The decompiler can't place some code (see `is_incomplete`); a
/// script saved in that form could no longer be edited.
pub fn can_reopen(bytecode: &[u8]) -> bool {
    to_text(bytecode, false).is_ok_and(|text| !is_incomplete(&text) && parse(&text).is_valid())
}
