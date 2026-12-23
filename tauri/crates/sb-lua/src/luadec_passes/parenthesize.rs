use crate::luadec_core::ir::{FunctionRef, Ir};
use crate::luadec_core::{FunctionContext, Result};

/// Adds the parentheses that the expressions need.
pub fn run(ir: &mut Ir, _: &mut FunctionContext, function: FunctionRef) -> Result<bool> {
    for b in 0..ir[function].block_list().len() {
        let block = ir[function].block_at(b)?;
        for i in 0..ir[block].instructions.len() {
            ir[block].instruction_at(i)?.parenthesize(ir);
        }
    }
    Ok(false)
}
