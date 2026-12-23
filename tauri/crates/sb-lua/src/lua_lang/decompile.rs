//! `LuaDecompile`, but for the calls into the decompiler: a binder's Lua entry as text.

use super::names;

/// Whether decompiled text is missing code: the decompiler marks bytecode it couldn't place in the text with a
/// "-- Warning:" comment ("block_N … was not used in code generation", "Function N using already code-generated block"), and
/// every function so marked recompiles without that code. The text still parses, so only the warning tells.
pub fn is_incomplete(text: &str) -> bool {
    text.contains("was not used in code generation") || text.contains("using already code-generated block")
}

/// Whether the entry is compiled Lua (starts with ESC 'Lua'), not source text, which `shift_jis::decode` reads
pub fn is_bytecode(data: &[u8]) -> bool {
    data.starts_with(b"\x1bLua")
}

/// The text to show for a decompiled script (`LuaDecompile.ToText` after it called the decompiler)
pub fn decompiled_text(decompiled: &str, readable_names: bool) -> String {
    let text = decompiled.replace("\r\n", "\n");
    if readable_names {
        names::apply(&text)
    } else {
        text
    }
}

/// The globals one function of compiled Lua 5.0 assigns, in order: the names of its SETGLOBAL instructions, looked up by
/// their place among the function's constants. `LuaDecompile.BytecodeGlobals` is these of the main function first, then of
/// nested functions depth-first, each name once.
pub fn set_globals<'a>(
    bytecode: &'a [u8],
    string_constant: impl Fn(usize) -> Option<&'a str> + 'a,
) -> impl Iterator<Item = &'a str> + 'a {
    // Lua 5.0: opcode = low 6 bits, Bx = bits 6..23; SETGLOBAL = 7, Bx = the name's constant index
    let (instructions, _) = bytecode.as_chunks::<4>();
    instructions.iter().map(|&bytes| u32::from_le_bytes(bytes)).filter_map(move |ins| {
        let bx = (ins >> 6) & 0x3FFFF;
        if ins & 0x3F == 7 {
            string_constant(bx as usize)
        } else {
            None
        }
    })
}
