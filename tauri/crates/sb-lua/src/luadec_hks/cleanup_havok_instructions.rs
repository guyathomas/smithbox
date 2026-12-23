use crate::luadec_core::ir::{FunctionRef, InstructionKind, InstructionRef, Ir};
use crate::luadec_core::{Exception, FunctionContext, Result};

/// Removes the DATA instructions, which Havok's compiler puts after others to make them faster and which do nothing on
/// their own. If there is debug information, a local variable starts after the last of them.
pub fn run(ir: &mut Ir, _: &mut FunctionContext, function: FunctionRef) -> Result<bool> {
    let mut changed = false;
    for b in 0..ir[function].block_list().len() {
        let block = ir[function].block_at(b)?;
        let mut instructions = std::mem::take(&mut ir[block].instructions);
        let is_data = |ir: &Ir, instruction: InstructionRef| matches!(ir[instruction].kind, InstructionKind::Data(_));
        // The C# goes on with the instruction after the one it removed, and fails if there is none
        if instructions.len() > 1 && instructions.last().is_some_and(|&last| is_data(ir, last)) {
            return Err(Exception::list_index());
        }

        for i in (1..instructions.len()).rev() {
            let (instruction, previous) = (instructions[i], instructions[i - 1]);
            let InstructionKind::Data(locals) = &mut ir[instruction].kind else { continue };
            let locals = locals.take();
            match &mut ir[previous].kind {
                InstructionKind::Data(own) => *own = locals,
                InstructionKind::Assignment(assignment) => {
                    assignment.local_assignments = locals;
                    previous.absorb(ir, instruction);
                }
                _ => {}
            }
            changed = true;
        }
        // Only one at the start of the function stays
        let mut is_first = true;
        instructions.retain(|&instruction| std::mem::take(&mut is_first) || !is_data(ir, instruction));
        ir[block].instructions = instructions;
    }
    Ok(changed)
}
