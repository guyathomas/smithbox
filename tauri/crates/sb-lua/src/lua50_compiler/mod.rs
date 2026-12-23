//! Compiles Lua 5.0 source to the bytecode the games' scripts ship in, byte for byte as the `lua502.dll` the C#
//! application calls (LuaCompiler), and with the same error messages.
//!
//! This is Lua 5.0.2's own compiler in Rust: llex.c (`lex`), lparser.c (`parser`), lcode.c (`code`), lopcodes.h
//! (`opcodes`), ldump.c (`dump`) and what they need of lobject.c (`object`), as built for Windows x64. Functions keep
//! Lua's names without the prefixes, and stand in the same order.
//!
//! Lua is Copyright (C) 1994-2004 Tecgraf, PUC-Rio, under the MIT license: see `src/Smithbox.Data/Licenses/Lua`.

mod code;
mod dump;
mod lex;
mod object;
mod opcodes;
mod parser;

use sb_io::encoding::{decode_shift_jis, encode_shift_jis};
use std::fmt;
use std::rc::Rc;

/// The C# reads this much of a message at most.
const MAX_MESSAGE: usize = 1000;

/// What binary chunks start with.
const LUA_SIGNATURE: &[u8] = b"\x1bLua";

/// The highest a counter goes, `MAX_INT` in llimits.h.
const MAX_INT: i32 = i32::MAX - 2;

/// Names and strings: any bytes, zeros included.
type TString = Rc<[u8]>;

/// Boxed, so that the parser's nested calls need little stack.
type Result<T> = std::result::Result<T, Box<CompileError>>;

/// Why a script couldn't be compiled, in Lua's words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompileError {
    /// The message in the encoding of the source. Its first 1000 bytes, which can end in half a character.
    pub message: Vec<u8>,
}

impl CompileError {
    fn new(message: impl Into<Vec<u8>>) -> Box<Self> {
        Box::new(Self { message: message.into() })
    }
}

impl fmt::Display for CompileError {
    /// Read as the application reads scripts: what isn't a character in Shift JIS, such as half a one, or is written
    /// with another code, becomes a question mark.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut rest = self.message.as_slice();
        while let Some(first) = rest.first() {
            let length = if matches!(first, 0x81..=0x9F | 0xE0..=0xFC) { 2 } else { 1 };
            let (character, after) = rest.split_at(length.min(rest.len()));
            let text = decode_shift_jis(character);
            f.write_str(if encode_shift_jis(&text) == character { &text } else { "?" })?;
            rest = after;
        }
        Ok(())
    }
}

impl std::error::Error for CompileError {}

/// The source as bytecode, with its line numbers and local names. `chunk_name` is what messages and the bytecode call
/// the script; after an '@' it is a file name, as in "@100000_battle.lua".
///
/// Strings aren't touched: a Shift JIS character that ends in the byte of a backslash has to be escaped before.
pub fn compile(source: &[u8], chunk_name: &[u8]) -> std::result::Result<Vec<u8>, CompileError> {
    // A C string to Lua
    let name = c_string(chunk_name);
    let compiled = if source.first() == LUA_SIGNATURE.first() {
        Err(refuse_precompiled(source, name))
    } else {
        parser::parser(source, name).map(|main| dump::dump(&main, name))
    };
    compiled.map_err(|mut e| {
        e.message.truncate(MAX_MESSAGE);
        *e
    })
}

/// The bytes before the first zero.
fn c_string(bytes: &[u8]) -> &[u8] {
    bytes.split(|&b| b == 0).next().unwrap_or_default()
}

/// Lua loads what starts with an escape character as bytecode. The application only compiles text it could parse, and
/// that never starts with one, so there is no reading bytecode here (lundump.c): only its first check, for the message.
fn refuse_precompiled(source: &[u8], name: &[u8]) -> Box<CompileError> {
    let name = match name {
        [b'@' | b'=', name @ ..] => name,
        [first, ..] if Some(first) == LUA_SIGNATURE.first() => b"binary string",
        _ => name,
    };
    let what: &[u8] = if source.starts_with(LUA_SIGNATURE) {
        b"already compiled: "
    } else if LUA_SIGNATURE.starts_with(source) {
        b"unexpected end of file in "
    } else {
        b"bad signature in "
    };
    CompileError::new([what, name].concat())
}
