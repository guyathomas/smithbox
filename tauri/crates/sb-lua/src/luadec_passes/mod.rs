//! The passes that turn the bytecode's instructions into source (`LuaDecompilerCore/Passes`), and Lua 5.0
//! ([`Lua50Decompiler`]).

mod apply_labels;
mod ast_transform;
mod build_control_flow_graph;
mod detect_list_initializers;
mod detect_local_variables;
mod detect_loops;
mod detect_two_way_conditionals;
mod drop_ssa_subscripts;
mod eliminate_dead_assignments;
mod eliminate_unused_phi_functions;
mod expression_propagation;
mod lua50_decompiler;
mod merge_compound_conditionals;
mod merge_conditional_assignments;
mod merge_conditional_jumps;
mod multi_assignment_propagation;
mod parenthesize;
mod remove_fallthrough_jumps;
mod rename_variables;
mod resolve_ambiguous_call_arguments;
mod resolve_closure_up_values_50;
mod rewrite_vararg_list_assignment;
mod simplify_if_else_follow_chain;
mod solve_expressions;
mod ssa_transform;
mod structure_loop_breaks;
mod validate_jump_destination_labels;
mod validate_liveness_no_interference;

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
