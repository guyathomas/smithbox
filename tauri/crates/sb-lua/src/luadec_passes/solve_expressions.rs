use crate::luadec_core::ir::{FunctionRef, Ir};
use crate::luadec_core::{FunctionContext, Result};

/// Applies the "nots" of conditions to their operators where that gives the same bytecode.
pub fn run(ir: &mut Ir, _: &mut FunctionContext, function: FunctionRef) -> Result<bool> {
    for b in 0..ir[function].block_list().len() {
        let block = ir[function].block_at(b)?;
        for i in 0..ir[block].instructions.len() {
            let instruction = ir[block].instruction_at(i)?;
            if let Some(condition) = ir[instruction].as_conditional_jump() {
                condition.solve_conditional_expression(ir, false)?;
            }
        }
    }
    Ok(false)
}
