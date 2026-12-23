use crate::luadec_core::ir::{BlockRef, FunctionRef, InstructionKind, InstructionRef, Ir};
use crate::luadec_core::{Exception, FunctionContext, Result};
use std::collections::HashSet;

/// Turns jumps out of a loop into breaks.
pub fn run(ir: &mut Ir, context: &mut FunctionContext, function: FunctionRef) -> Result<bool> {
    let dominance = context.dominance(ir)?;
    let mut changed = false;
    let mut to_remove = HashSet::new();

    // Goes through the dominator tree, each block after the ones below it. The stack has the blocks being visited with
    // the head of the loop they are in, and the next successor.
    let begin_block = ir[function].begin_block;
    let mut stack: Vec<(BlockRef, Option<BlockRef>, usize)> = vec![(begin_block, None, 0)];
    while let Some(top) = stack.last_mut() {
        let (block, loop_head, next) = *top;
        top.2 += 1;
        if let Some(&successor) = dominance.dominance_tree_successors(ir[block].block_index)?.get(next) {
            let successor = ir[function].block_at(successor as usize)?;
            let is_in_loop = ir[block].is_loop_head && ir[block].loop_follow != Some(successor);
            stack.push((successor, if is_in_loop { Some(block) } else { loop_head }, 0));
            continue;
        }
        stack.pop();

        // Loop heads don't have breaks
        let Some(loop_head) = loop_head.filter(|_| !ir[block].is_loop_head) else { continue };
        let Some(loop_follow) = ir[loop_head].loop_follow else { continue };
        // The compiler shortens jumps to jumps, so breaks may go to where the block after the loop jumps to
        let follow_target = loop_follow.peephole_successor(ir)?;
        let leaves_loop = |successor: BlockRef| successor == loop_follow || successor == follow_target;

        // A jump out of the loop becomes a break, and the block goes on with the next one
        if ir[block].has_instructions() && block.is_unconditional_jump(ir)? && leaves_loop(ir[block].successor_at(0)?) {
            replace_by_break(ir, block)?;
            let next = function.next_block(ir, block).ok_or_else(|| Exception::new("Next is null?"))?;
            block.change_successor(ir, 0, next)?;
            changed = true;
        }

        // A block whose true edge can't be reached may be a break as well. The block after it becomes part of it.
        if ir[block].unreachable_successor
            && ir[ir[block].last()?].as_conditional_jump().is_some()
            && leaves_loop(ir[block].edge_false()?)
        {
            replace_by_break(ir, block)?;
            let to_merge = ir[block].edge_true()?;
            block.clear_successors(ir);
            block.steal_successors(ir, to_merge)?;
            block.absorb_instructions(ir, to_merge, true);
            to_remove.insert(to_merge);
            if ir[block].successors().contains(&loop_head) {
                ir[block].is_loop_latch = true;
                ir[loop_head].loop_latches.push(block);
            }
            changed = true;
        }
    }

    function.remove_all_blocks(ir, |block| to_remove.contains(&block));
    if changed {
        context.invalidate_dominance();
    }
    Ok(changed)
}

fn replace_by_break(ir: &mut Ir, block: BlockRef) -> Result<InstructionRef> {
    let jump = ir[block].last()?;
    let instruction = ir.add_instruction(InstructionKind::Break);
    ir[block].set_last(instruction)?;
    instruction.absorb(ir, jump);
    Ok(instruction)
}
