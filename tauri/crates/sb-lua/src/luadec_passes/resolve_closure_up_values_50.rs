use crate::luadec_core::ir::{ExpressionKind, FunctionRef, InstructionKind, Ir};
use crate::luadec_core::{Exception, FunctionContext, Result};

/// In Lua 5.0 the instructions after a closure say which registers and up-values its own up-values are. This gives them
/// to the closure's function.
pub fn run(ir: &mut Ir, _: &mut FunctionContext, function: FunctionRef) -> Result<bool> {
    let mut changed = false;
    for b in 0..ir[function].block_list().len() {
        let block = ir[function].block_at(b)?;
        let instructions = std::mem::take(&mut ir[block].instructions);
        let mut kept = Vec::with_capacity(instructions.len());
        let mut instructions = instructions.into_iter();
        while let Some(instruction) = instructions.next() {
            kept.push(instruction);
            let right = ir[instruction].as_assignment().and_then(|assignment| assignment.right);
            let Some(&ExpressionKind::Closure(closure)) = right.map(|right| &ir[right].kind) else { continue };
            for _ in 0..ir[closure].up_value_count {
                let binding = instructions.next().ok_or_else(Exception::list_index)?;
                let InstructionKind::ClosureBinding(identifier) = ir[binding].kind else {
                    return Err(Exception::new("Unrecognized up-value binding pattern following closure"));
                };
                ir[closure].up_value_bindings.push(identifier);
                instruction.absorb(ir, binding);
                changed = true;
            }
        }
        ir[block].instructions = kept;
    }
    Ok(changed)
}
