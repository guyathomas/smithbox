//! `LuaCompile`, but for the calls into the compiler: a script's text as Lua 5.0 bytecode, the form the games ship their
//! scripts in.

use super::decompile::is_incomplete;
use super::lexer::{tokenize, LuaTokenKind};
use super::parser::parse;
use super::shift_jis::{encode, find_unencodable, LuaUnencodable};
use super::source::LuaSource;
use sb_io::encoding::encode_shift_jis;

/// The bytes to give the compiler for a script's text (`LuaCompile.ToBytecode` before it calls it).
pub fn compiler_source(text: &str) -> Result<Vec<u8>, LuaUnencodable> {
    match find_unencodable(text) {
        Some(bad) => Err(bad),
        None => encode(&escape_trail_bytes(text)),
    }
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
        let quoted = source.slice(token.start, token.length);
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

/// Whether what the decompiler makes of compiled text can stand in for it (`LuaCompile.CanReopen` after it called the
/// decompiler). The decompiler can't place some code (see `is_incomplete`); a script saved in that form could no longer be
/// edited.
pub fn is_complete(decompiled: &str) -> bool {
    !is_incomplete(decompiled) && parse(decompiled).is_valid()
}
