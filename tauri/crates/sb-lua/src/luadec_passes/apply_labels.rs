use crate::luadec_core::ir::{FunctionRef, InstructionKind, Ir};
use crate::luadec_core::{Exception, FunctionContext, Result};
use std::collections::HashMap;

/// Puts the labels that jumps refer to in front of the instructions they stand at.
pub fn run(ir: &mut Ir, _: &mut FunctionContext, function: FunctionRef) -> Result<bool> {
    let mut labels: HashMap<_, _> =
        ir[function].labels.iter().map(|(location, &label)| (i64::from(location), label)).collect();
    let mut changed = false;
    for b in 0..ir[function].block_list().len() {
        let block = ir[function].block_at(b)?;
        let mut instructions = Vec::with_capacity(ir[block].instructions.len() + labels.len());
        for &instruction in &ir[block].instructions {
            if let Some(label) = labels.remove(&i64::from(ir[instruction].op_location)) {
                instructions.push(label);
                changed = true;
            }
            instructions.push(instruction);
        }
        ir[block].instructions = instructions;
    }

    // Mark the implicit return that is at the end of every function
    let end_block = ir[function].end_block;
    let last = *ir[end_block].instructions.last().ok_or_else(Exception::no_elements)?;
    if let InstructionKind::Return(ret) = &mut ir[last].kind {
        if !ret.is_implicit && ret.return_expressions.is_empty() {
            changed = true;
            ret.is_implicit = true;
        }
    }
    Ok(changed)
}
