//! Reading and changing Lua source, as the Lua and Havok editors do: tokens, a syntax check with a tree, names for what the
//! decompiler can't name, and what the editors look for in a script. Ported from the C# files of the same names in
//! `src/Smithbox.Program/Editors/Lua Editor/Framework`.
//!
//! A script is a string here; its files are in Shift-JIS (`shift_jis`). Positions, lengths and columns count UTF-16 units,
//! as in the C# and in the page's editor, and `LuaSource` turns them into text.

pub mod chars;
pub mod compile;
pub mod decompile;
mod lexer;
pub mod names;
mod parser;
mod problem;
mod references;
pub mod shift_jis;
mod sort;
mod source;
pub mod structure;
mod syntax;

pub use lexer::{tokenize, LuaToken, LuaTokenKind, KEYWORDS};
pub use parser::{parse, LuaDefinition, LuaParseResult};
pub use problem::{LuaArgument, LuaMessage, LuaNear, LuaProblem};
pub use references::{LuaReference, LuaReferenceUse, LuaReferences, MIN_ANIMATION_ID};
pub use shift_jis::LuaUnencodable;
pub use source::LuaSource;
pub use syntax::{
    AllStatements, BlockId, Calls, ExprId, LuaBlock, LuaCall, LuaClause, LuaExpr, LuaExprKind, LuaFunction, LuaNode,
    LuaStat, LuaStatKind, LuaTableField, LuaTree, StatId,
};
