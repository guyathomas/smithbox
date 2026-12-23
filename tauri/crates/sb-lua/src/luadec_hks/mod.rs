//! The decompiler for Havok Script, the variant of Lua 5.1 that the character action scripts (`action/script/*.hks`) are
//! compiled to (`LanguageDecompilers/HksDecompiler.cs` and the two passes that only it uses). The rest is in
//! `luadec_core` and `luadec_passes`.

mod cleanup_havok_instructions;
mod hks_decompiler;
mod merge_multiple_bool_assignment;

use crate::luadec_core::{decompile_lua_function, decompile_single_function, DecompilationOptions, LuaFile};
pub use crate::luadec_passes::is_incomplete;
pub use hks_decompiler::HksDecompiler;

/// The source of a script, with the decompiler's own names for local variables unless the file has debug information.
/// Lines end with `\n`. As `HavokScript.Load` of the application does it, this doesn't ask for the file's version: there
/// is nothing useful in Lua 5.0 bytecode for this decompiler, and it mostly fails.
pub fn decompile(file: &LuaFile) -> sb_io::Result<String> {
    to_text(decompile_lua_function(DecompilationOptions::default(), &HksDecompiler, file)?.source)
}

/// The source of one function with those within it, by its index in [`LuaFile::functions`]. It has no name on its own, and
/// up-values are `UPVAL0` and so on. The main function (0) gives the same as [`decompile`].
pub fn decompile_function(file: &LuaFile, function_id: usize) -> sb_io::Result<String> {
    let options = DecompilationOptions::default();
    to_text(decompile_single_function(options, &HksDecompiler, file, function_id)?.source)
}

fn to_text(source: Result<String, String>) -> sb_io::Result<String> {
    Ok(source.map_err(sb_io::Error::invalid_operation)?.replace("\r\n", "\n"))
}
