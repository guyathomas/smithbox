use crate::luadec_core::ir::{BlockRef, FunctionRef, Ir};
use crate::luadec_core::{Exception, FunctionContext, Result};
use std::collections::{HashSet, VecDeque};

/// Gives all conditions of an if-else chain the follow of the last one.
pub fn run(ir: &mut Ir, context: &mut FunctionContext, function: FunctionRef) -> Result<bool> {
    let dominance = context.dominance(ir)?;
    function.number_reverse_postorder(ir, true)?;
    let mut processed = HashSet::new();
    for b in function.postorder_traversal(ir, false, true)? {
        let b = b.ok_or_else(Exception::null_reference)?;
        let Some(follow) = ir[b].follow else {
            processed.insert(b);
            continue;
        };
        let mut chain = vec![b];
        let mut last = b;
        while let &[true_block, false_block] = ir[last].successors() {
            let goes_on = !processed.contains(&last)
                && ir[last].follow == Some(false_block)
                && ir[false_block].instructions.len() == 1
                && ir[false_block].predecessors().len() == 1
                && ir[b].edge_false()? != last
                && is_isolated(ir, true_block, follow);
            if !goes_on {
                break;
            }
            processed.insert(last);
            last = false_block;
            chain.push(last);
        }
        if ir[last].successors().len() == 2 {
            for c in chain {
                let old_follow = ir[c].follow;
                let new_follow = ir[last].follow;
                if old_follow == new_follow {
                    continue;
                }
                // The blocks in the true branch with the same follow have to change as well
                let mut to_visit = vec![ir[c].edge_true()?];
                while let Some(block) = to_visit.pop() {
                    if ir[block].follow == old_follow {
                        ir[block].follow = new_follow;
                    }
                    to_visit.extend(dominance.successor_blocks(ir, function, block)?);
                }
                ir[c].follow = new_follow;
            }
        }
        processed.insert(b);
    }
    Ok(false)
}

/// Whether there is no way from a block to the target.
fn is_isolated(ir: &Ir, block: BlockRef, target: BlockRef) -> bool {
    let mut visited = HashSet::from([block]);
    let mut queue = VecDeque::from([block]);
    while let Some(block) = queue.pop_front() {
        if block == target {
            return false;
        }
        queue.extend(ir[block].successors().iter().filter(|&&successor| visited.insert(successor)));
    }
    true
}
