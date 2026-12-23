//! `LuaDecompile`: a binder's Lua entry as text. Bytecode is decompiled and given readable local names; source text is read
//! as Shift-JIS.

use super::{names, shift_jis};
use crate::luadec_core::{lua_file, LuaFile, LuaVersion};
use crate::luadec_passes;
use std::collections::HashSet;

pub use crate::luadec_passes::is_incomplete;

/// Why bytecode can't be shown as text.
#[derive(Debug, thiserror::Error)]
pub enum LuaDecompileError {
    /// Bytecode of another version of Lua (localization key `LUA_Data_Not_Lua50`, with the version)
    #[error("Not Lua 5.0 bytecode ({0:?}).")]
    NotLua50(LuaVersion),
    /// The file is damaged, or the decompiler failed: what it says, with the pass and the function
    #[error(transparent)]
    Failed(#[from] sb_io::Error),
}

/// Whether the entry is compiled Lua (starts with ESC 'Lua'), not source text, which `shift_jis::decode` reads
pub fn is_bytecode(data: &[u8]) -> bool {
    data.starts_with(b"\x1bLua")
}

/// The entry's source; an error if it is bytecode that can't be decompiled
pub fn to_text(data: &[u8], readable_names: bool) -> Result<String, LuaDecompileError> {
    if !is_bytecode(data) {
        return Ok(shift_jis::decode(data));
    }
    let file = LuaFile::read(data)?;
    if file.version() != LuaVersion::Lua50 {
        return Err(LuaDecompileError::NotLua50(file.version()));
    }
    let text = luadec_passes::decompile(&file)?;
    Ok(if readable_names { names::apply(&text) } else { text })
}

/// The globals compiled Lua 5.0 assigns, in the order its .luagnl lists them: SETGLOBAL names, the main function first,
/// then nested functions depth-first, each name once.
pub fn bytecode_globals(data: &[u8]) -> Result<Vec<String>, LuaDecompileError> {
    let file = LuaFile::read(data)?;
    let mut seen = HashSet::new();
    // The file has its functions in this order
    let names = file.functions().iter().flat_map(set_globals).filter(|&name| seen.insert(name));
    Ok(names.map(str::to_owned).collect())
}

/// The globals one function assigns, in order, with repeats. Lua 5.0: opcode = low 6 bits, Bx = bits 6..23; SETGLOBAL = 7,
/// Bx = the name's constant index.
fn set_globals(function: &lua_file::Function) -> impl Iterator<Item = &str> {
    let (instructions, _) = function.bytecode.as_chunks::<4>();
    instructions.iter().map(|&bytes| u32::from_le_bytes(bytes)).filter(|ins| ins & 0x3F == 7).filter_map(|ins| {
        match function.constants.get((ins >> 6 & 0x3FFFF) as usize) {
            Some(lua_file::Constant::String(name)) => name.as_deref(),
            _ => None,
        }
    })
}
