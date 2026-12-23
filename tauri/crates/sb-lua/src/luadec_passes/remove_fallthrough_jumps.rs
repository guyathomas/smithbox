use crate::luadec_core::ir::{BlockRef, FunctionRef, InstructionKind, Ir};
use crate::luadec_core::{FunctionContext, Result};
use std::collections::HashSet;

/// Removes the jumps at the end of a branch to where it goes on anyway, which would be printed as gotos.
pub fn run(ir: &mut Ir, _: &mut FunctionContext, function: FunctionRef) -> Result<bool> {
    let mut visited = HashSet::new();
    // The blocks still to visit, the next one on top, with the block that control reaches when their scope ends. That
    // is unknown for the body of a loop or function.
    let mut stack: Vec<(BlockRef, Option<BlockRef>)> = vec![(ir[function].begin_block, None)];
    while let Some((block, follow)) = stack.pop() {
        if !visited.insert(block) {
            continue;
        }
        if let (Some(follow), Some(&last)) = (follow, ir[block].instructions.last()) {
            if ir[last].as_jump() == Some(follow) {
                ir[block].instructions.pop();
                continue;
            }
        }
        for &instruction in ir[block].instructions.iter().rev() {
            let (blocks, own_follow, block_follow) = match &ir[instruction].kind {
                InstructionKind::IfStatement(i) => ([i.true_block, i.false_block], i.follow, i.follow.or(follow)),
                InstructionKind::While(w) => ([Some(w.body), None], w.follow, None),
                InstructionKind::GenericFor(g) => ([Some(g.body), None], g.follow, None),
                InstructionKind::NumericFor(n) => ([Some(n.body), None], n.follow, None),
                _ => continue,
            };
            stack.extend(own_follow.map(|block| (block, follow)));
            stack.extend(blocks.into_iter().rev().flatten().map(|block| (block, block_follow)));
        }
    }
    Ok(false)
}
