use crate::luadec_core::ir::{BlockRef, ExpressionRef, FunctionRef, InstructionRef, Ir};
use crate::luadec_core::{FunctionContext, Result};
use std::collections::HashSet;

/// Makes `x = condition` of a condition whose branches only set the same register to true or false.
pub fn run(ir: &mut Ir, context: &mut FunctionContext, function: FunctionRef) -> Result<bool> {
    let mut removed = HashSet::new();
    let mut b = 0;
    while let Some(&block) = ir[function].block_list().get(b) {
        b += 1;
        if removed.contains(&block) {
            continue;
        }
        if let Some(assignment) = as_conditional_assignment(ir, block)? {
            if merge(ir, block, &assignment)? {
                removed.extend([assignment.true_block, assignment.false_block, assignment.follow]);
                // The C# starts again at the first block, but only what leads here can have changed. (The indices are
                // those before removing the blocks.)
                let predecessors = ir[block].predecessors().iter().map(|&predecessor| ir[predecessor].block_index);
                b = predecessors.fold(ir[block].block_index, usize::min);
            }
        }
    }
    function.remove_all_blocks(ir, |block| removed.contains(&block));
    context.invalidate_dominance();
    Ok(!removed.is_empty())
}

struct ConditionalAssignment {
    jump: InstructionRef,
    condition: ExpressionRef,
    true_block: BlockRef,
    false_block: BlockRef,
    /// The branch for true assigns false, since the jump has the condition for skipping the "true"
    false_assignment: InstructionRef,
    true_assignment: InstructionRef,
    follow: BlockRef,
}

fn as_conditional_assignment(ir: &Ir, block: BlockRef) -> Result<Option<ConditionalAssignment>> {
    let Some(&jump) = ir[block].instructions.last() else { return Ok(None) };
    let Some(condition) = ir[jump].as_conditional_jump() else { return Ok(None) };
    let true_block = ir[block].edge_true()?;
    let branch = &ir[true_block];
    let (&[_], &[follow], &[false_assignment, _]) =
        (branch.predecessors(), branch.successors(), &branch.instructions[..])
    else {
        return Ok(None);
    };
    if ir[follow].predecessors().len() != 2 || false_assignment.as_bool_assignment(ir, false).is_none() {
        return Ok(None);
    }
    let false_block = ir[block].edge_false()?;
    let branch = &ir[false_block];
    let (&[_], &[other_follow], &[true_assignment]) =
        (branch.predecessors(), branch.successors(), &branch.instructions[..])
    else {
        return Ok(None);
    };
    let is_assignment = follow == other_follow && true_assignment.as_bool_assignment(ir, true).is_some();
    Ok(is_assignment.then_some(ConditionalAssignment {
        jump,
        condition,
        true_block,
        false_block,
        false_assignment,
        true_assignment,
        follow,
    }))
}

fn merge(ir: &mut Ir, block: BlockRef, parts: &ConditionalAssignment) -> Result<bool> {
    let &ConditionalAssignment { jump, condition, false_assignment, true_assignment, follow, .. } = parts;
    let assignees = false_assignment.as_bool_assignment(ir, false).zip(true_assignment.as_bool_assignment(ir, true));
    let Some((false_assignee, true_assignee)) = assignees else { return Ok(false) };
    let registers = false_assignee.as_register(ir).zip(true_assignee.as_register(ir));
    let Some((false_register, true_register)) = registers else { return Ok(false) };
    if false_register.reg_num() != true_register.reg_num() {
        return Ok(false);
    }

    let mut register = false_register;
    if let Some(&phi) = ir[follow].phi_functions.get(register.reg_num()) {
        let Some(phi) = ir[phi].as_phi_function() else { return Ok(false) };
        if phi.right != [false_register, true_register] && phi.right != [true_register, false_register] {
            return Ok(false);
        }
        register = phi.left;
        ir[follow].phi_functions.remove(register.reg_num());
    }

    ir[block].set_last(false_assignment)?;
    ir[false_assignment].original_block = ir[block].block_id;
    false_assignee.set_identifier(ir, register);
    if let Some(assignment) = ir[false_assignment].as_assignment_mut() {
        assignment.right = Some(condition);
    }
    condition.negate_conditional_expression(ir)?;
    false_assignment.absorb(ir, jump);
    false_assignment.absorb(ir, true_assignment);
    block.clear_successors(ir);
    block.steal_successors(ir, follow)?;
    block.absorb_instructions(ir, follow, true);
    Ok(true)
}
