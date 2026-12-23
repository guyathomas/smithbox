//! The core of the Lua decompiler (`src/DSLuaDecompiler/LuaDecompilerCore`): reading bytecode files, the intermediate
//! representation (IR), the analyses, the pass manager and the printer. What belongs to one Lua version is behind
//! [`LanguageDecompiler`]; the passes are in `luadec_passes`.

pub mod analyzers;
pub mod cfg;
mod collections;
mod exception;
mod function_printer;
mod interval;
pub mod ir;
mod language_decompiler;
mod lua_decompiler;
pub mod lua_file;
mod pass_manager;

pub use collections::{NetDictionary, NetHashSet, NetKey};
pub use exception::{Exception, Result};
pub use function_printer::FunctionPrinter;
pub use interval::Interval;
pub use language_decompiler::LanguageDecompiler;
pub use lua_decompiler::{
    decompile_lua_function, decompile_single_function, DecompilationOptions, DecompilationResult,
};
pub use lua_file::{LuaFile, LuaVersion};
pub use pass_manager::{FunctionContext, Pass, PassIrResult, PassManager};

/// How deep the recursive parts may go (nested expressions, blocks and functions, dominator trees). C# has no limit and
/// ends the process when its stack is full, which with the 1 MB of a Windows thread is long before this.
pub(crate) const MAX_DEPTH: u32 = 10_000;
