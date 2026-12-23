use crate::luadec_core::analyzers::LocalVariablesAnalyzer;
use crate::luadec_core::ir::{ExpressionRef, FunctionRef, InstructionRef, Ir};
use crate::luadec_core::{FunctionContext, Interval, Result};

/// `a, b = f()` first assigns to temporary registers, whose values are then assigned to the targets, the last one first.
/// This puts the targets into the first assignment.
pub fn run(ir: &mut Ir, context: &mut FunctionContext, function: FunctionRef) -> Result<bool> {
    let locals = context.local_variables(ir)?;
    let mut changed = false;
    for b in 0..ir[function].block_list().len() {
        let block = ir[function].block_at(b)?;
        let instructions = std::mem::take(&mut ir[block].instructions);
        let mut kept = Vec::with_capacity(instructions.len());
        let mut rest = &instructions[..];
        while let [instruction, after @ ..] = rest {
            kept.push(*instruction);
            rest = after;
            let Some(targets) = find_targets(ir, &locals, *instruction, after) else { continue };
            for (j, &(assignment, target)) in targets.iter().enumerate() {
                if let Some(multi_assignment) = ir[*instruction].as_assignment_mut() {
                    if let Some(left) = multi_assignment.left_list.iter_mut().nth_back(j) {
                        *left = target;
                    }
                }
                instruction.absorb(ir, assignment);
                changed = true;
            }
            rest = &rest[targets.len()..];
        }
        ir[block].instructions = kept;
    }
    if changed {
        context.invalidate_definition_use();
        context.invalidate_local_variables();
    }
    Ok(changed)
}

/// The assignments that follow a multiple assignment and move all its registers to somewhere else
fn find_targets(
    ir: &Ir,
    locals: &LocalVariablesAnalyzer,
    instruction: InstructionRef,
    after: &[InstructionRef],
) -> Option<Vec<(InstructionRef, ExpressionRef)>> {
    let left_list = &ir[instruction].as_assignment()?.left_list;
    if left_list.len() < 2 {
        return None;
    }

    // The registers have to be contiguous and no locals
    let mut registers = Interval::default();
    for left in left_list {
        let register = left.as_register(ir).filter(|&register| !locals.is_local(register))?.reg_num() as i32;
        if registers.count() != 0 && registers.end() != register {
            return None;
        }
        registers.add_to_range(register);
    }

    let mut targets = Vec::with_capacity(left_list.len());
    for j in 0..registers.count() {
        let assignment = *after.get(j as usize)?;
        let (single_assignment, left) = ir[assignment].as_single_assignment()?;
        let target = left.as_identifier(ir)?;
        if target.is_register() && target.reg_num() as i32 >= registers.end() {
            return None;
        }
        if single_assignment.right?.as_register(ir)?.reg_num() as i32 != registers.end() - j - 1 {
            return None;
        }
        targets.push((assignment, left));
    }
    Some(targets)
}
