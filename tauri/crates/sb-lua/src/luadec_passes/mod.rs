//! The passes that turn the bytecode's instructions into source (`LuaDecompilerCore/Passes`), and Lua 5.0
//! ([`Lua50Decompiler`]).

pub(crate) mod apply_labels;
pub(crate) mod ast_transform;
pub(crate) mod build_control_flow_graph;
pub(crate) mod detect_list_initializers;
pub(crate) mod detect_local_variables;
pub(crate) mod detect_loops;
pub(crate) mod detect_two_way_conditionals;
pub(crate) mod drop_ssa_subscripts;
pub(crate) mod eliminate_dead_assignments;
pub(crate) mod eliminate_unused_phi_functions;
pub(crate) mod expression_propagation;
mod lua50_decompiler;
pub(crate) mod merge_compound_conditionals;
pub(crate) mod merge_conditional_assignments;
pub(crate) mod merge_conditional_jumps;
pub(crate) mod multi_assignment_propagation;
pub(crate) mod parenthesize;
pub(crate) mod remove_fallthrough_jumps;
pub(crate) mod rename_variables;
pub(crate) mod resolve_ambiguous_call_arguments;
pub(crate) mod resolve_closure_up_values_50;
pub(crate) mod rewrite_vararg_list_assignment;
pub(crate) mod simplify_if_else_follow_chain;
pub(crate) mod solve_expressions;
pub(crate) mod ssa_transform;
pub(crate) mod structure_loop_breaks;
pub(crate) mod validate_jump_destination_labels;
pub(crate) mod validate_liveness_no_interference;

use crate::luadec_core::{decompile_lua_function, DecompilationOptions, LuaFile, LuaVersion};
pub use lua50_decompiler::Lua50Decompiler;

/// The source of Lua 5.0 bytecode, with the decompiler's own names for local variables (`LuaDecompile.ToText` without
/// readable names). Lines end with `\n`.
pub fn decompile(file: &LuaFile) -> sb_io::Result<String> {
    if file.version() != LuaVersion::Lua50 {
        return Err(sb_io::Error::unsupported(format!("Not Lua 5.0 bytecode ({:?}).", file.version())));
    }
    let result = decompile_lua_function(DecompilationOptions::default(), &Lua50Decompiler, file)?;
    Ok(result.source.map_err(sb_io::Error::invalid_operation)?.replace("\r\n", "\n"))
}

/// Whether decompiled text is missing code. The decompiler marks bytecode that it couldn't place with a "-- Warning:"
/// comment. The text can still be parsed, so only the warning tells.
pub fn is_incomplete(text: &str) -> bool {
    text.contains("was not used in code generation") || text.contains("using already code-generated block")
}
