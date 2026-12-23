use crate::luadec_core::ir::{
    BinOp, BinOpType, BlockRef, ExpressionKind, ExpressionRef, FunctionRef, InstructionKind, InstructionRef, Ir,
    UnaryOp, UnaryOpType,
};
use crate::luadec_core::{Exception, FunctionContext, Result};
use std::collections::HashSet;

/// Merges blocks that only have a condition into the condition before them, which gives "and" and "or".
pub fn run(ir: &mut Ir, context: &mut FunctionContext, function: FunctionRef) -> Result<bool> {
    let mut ir_changed = false;
    loop {
        let mut merged = HashSet::new();
        function.number_reverse_postorder(ir, true)?;
        for node in function.postorder_traversal(ir, false, true)?.into_iter().flatten() {
            if let Some(block) = merge_node(ir, node)? {
                merged.insert(block);
            }
        }
        if merged.is_empty() {
            break;
        }
        function.remove_all_blocks(ir, |block| merged.contains(&block));
        ir_changed = true;
    }
    context.invalidate_dominance();
    Ok(ir_changed)
}

/// The condition of a block that is nothing but a conditional jump, and is only reached from one other block
fn as_lone_condition(ir: &Ir, block: BlockRef) -> Result<Option<(InstructionRef, ExpressionRef)>> {
    if !block.is_conditional_jump(ir)? {
        return Ok(None);
    }
    let first = ir[block].first()?;
    let condition = ir[first].as_conditional_jump().filter(|_| ir[block].predecessors().len() == 1);
    Ok(condition.map(|condition| (first, condition)))
}

/// Returns the block that was merged into this one.
fn merge_node(ir: &mut Ir, node: BlockRef) -> Result<Option<BlockRef>> {
    if !ir[node].has_instructions() {
        return Ok(None);
    }
    let jump = ir[node].last()?;
    let Some(condition) = ir[jump].as_conditional_jump() else { return Ok(None) };
    if condition.as_bin_op(ir).is_some_and(|op| op.operation == BinOpType::LoopCompare)
        || !node.is_conditional_jump(ir)?
    {
        return Ok(None);
    }

    let true_block = ir[node].edge_true()?;
    let mut false_block = ir[node].edge_false()?;
    if let Some((true_jump, true_condition)) = as_lone_condition(ir, true_block)? {
        let (true_true, true_false) = (ir[true_block].edge_true()?, ir[true_block].edge_false()?);
        let peephole_successor = true_true.peephole_successor(ir)?;
        if (true_true == false_block || peephole_successor == false_block) && true_false != false_block {
            // The compiler may have shortened a jump to a jump. Take that back so that the blocks can be merged.
            if peephole_successor != true_true {
                node.change_successor(ir, 1, true_true)?;
                false_block = true_true;
            }
            let left = negate(ir, condition)?;
            merge_condition(ir, jump, left, true_condition, BinOpType::Or)?;
            jump.absorb(ir, true_jump);
            merge_follow(ir, node, true_block)?;
            node.change_successor(ir, 1, true_false)?;
            set_destination(ir, jump, true_false);
            node.change_successor(ir, 0, false_block)?;
        } else if true_false == false_block {
            merge_condition(ir, jump, condition, true_condition, BinOpType::And)?;
            jump.absorb(ir, true_jump);
            merge_follow(ir, node, true_block)?;
            node.change_successor(ir, 0, true_true)?;
        } else {
            return Ok(None);
        }
        true_block.clear_successors(ir);
        return Ok(Some(true_block));
    }

    if let Some((false_jump, false_condition)) = as_lone_condition(ir, false_block)? {
        let false_false = ir[false_block].edge_false()?;
        if ir[false_block].edge_true()? == true_block {
            let left = negate(ir, condition)?;
            merge_condition(ir, jump, left, false_condition, BinOpType::Or)?;
            jump.absorb(ir, false_jump);
            merge_follow(ir, node, false_block)?;
            node.change_successor(ir, 1, false_false)?;
            set_destination(ir, jump, false_false);
            false_block.clear_successors(ir);
            return Ok(Some(false_block));
        } else if false_false == true_block {
            return Err(Exception::new("Unused compound CFG pattern"));
        }
    }
    Ok(None)
}

fn negate(ir: &mut Ir, condition: ExpressionRef) -> Result<ExpressionRef> {
    match ir[condition].kind {
        ExpressionKind::UnaryOp(UnaryOp { operation: UnaryOpType::Not, expression, .. }) => Ok(expression),
        ExpressionKind::BinOp(ref mut op) => {
            op.negate_conditional_expression()?;
            Ok(condition)
        }
        _ => {
            let not = UnaryOp { is_implicit: true, ..UnaryOp::new(condition, UnaryOpType::Not) };
            ir.add_expression(ExpressionKind::UnaryOp(not))
        }
    }
}

fn merge_condition(
    ir: &mut Ir,
    jump: InstructionRef,
    left: ExpressionRef,
    right: ExpressionRef,
    operation: BinOpType,
) -> Result<()> {
    let merged = BinOp { is_merged_compound_conditional: true, ..BinOp::new(left, right, operation) };
    let merged = ir.add_expression(ExpressionKind::BinOp(merged))?;
    if let InstructionKind::ConditionalJump { condition, .. } = &mut ir[jump].kind {
        *condition = merged;
    }
    Ok(())
}

fn set_destination(ir: &mut Ir, jump: InstructionRef, block: BlockRef) {
    if let InstructionKind::ConditionalJump { destination, .. } = &mut ir[jump].kind {
        *destination = block;
    }
}

/// Keeps the later one of the blocks where the two conditions end.
fn merge_follow(ir: &mut Ir, node: BlockRef, merged: BlockRef) -> Result<()> {
    if let Some(follow) = ir[merged].follow {
        let own = ir[node].follow.ok_or_else(Exception::null_reference)?;
        let is_own_later = ir[own].reverse_postorder_number > ir[follow].reverse_postorder_number;
        ir[node].follow = Some(if is_own_later { own } else { follow });
    }
    Ok(())
}
