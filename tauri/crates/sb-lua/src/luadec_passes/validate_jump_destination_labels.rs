use crate::luadec_core::ir::{FunctionRef, InstructionKind, InstructionRef, Ir};
use crate::luadec_core::{Exception, FunctionContext, Result};
use std::collections::HashSet;

/// Checks that the labels that jumps go to exist. (Conditional jumps are meant to be checked too in the C#, but it looks
/// for the jump itself instead of its label. Building the graph fails for them later.)
pub fn run(ir: &mut Ir, _: &mut FunctionContext, function: FunctionRef) -> Result<bool> {
    for &block in ir[function].block_list() {
        let instructions = &ir[block].instructions;
        let is_label = |instruction: &&InstructionRef| matches!(ir[**instruction].kind, InstructionKind::Label(_));
        let labels: HashSet<_> = instructions.iter().filter(is_label).collect();
        for &instruction in instructions {
            if matches!(&ir[instruction].kind, InstructionKind::JumpLabel(label) if !labels.contains(label)) {
                return Err(Exception::new("Control flow is corrupted"));
            }
        }
    }
    Ok(false)
}
