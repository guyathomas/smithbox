use crate::luadec_core::analyzers::DominanceAnalyzer;
use crate::luadec_core::cfg::LoopType;
use crate::luadec_core::ir::{BlockRef, FunctionRef, Ir};
use crate::luadec_core::{Exception, FunctionContext, NetHashSet, Result, MAX_DEPTH};
use std::collections::VecDeque;

/// Finds the follow of each condition: the block where its branches come together again.
pub fn run(ir: &mut Ir, context: &mut FunctionContext, function: FunctionRef) -> Result<bool> {
    let dominance = context.dominance(ir)?;
    let mut detection = Detection { ir, function, dominance: &dominance };
    // The idea is that a chain of ifs at the end that only returns is left over, so it ends at the end of the function
    let begin_block = detection.ir[function].begin_block;
    let unmatched = detection.visit(begin_block, 0)?;
    let end_block = ir[function].end_block;
    for block in unmatched.iter() {
        ir[block].follow = Some(end_block);
    }
    Ok(false)
}

struct Detection<'i, 'a> {
    ir: &'i mut Ir<'a>,
    function: FunctionRef,
    dominance: &'i DominanceAnalyzer,
}

impl Detection<'_, '_> {
    fn tree_successors(&self, block: BlockRef) -> Result<Vec<BlockRef>> {
        self.dominance.successor_blocks(self.ir, self.function, block)
    }

    /// Returns the conditional blocks below a block (or itself) that have no follow yet.
    fn visit(&mut self, b: BlockRef, depth: u32) -> Result<NetHashSet<BlockRef>> {
        if depth > MAX_DEPTH {
            return Err(Exception::too_deep());
        }
        let mut unresolved = NetHashSet::new();
        for successor in self.tree_successors(b)? {
            unresolved.union_with(self.visit(successor, depth + 1)?.iter());
        }

        if b.is_conditional_jump(self.ir)? && (!self.ir[b].is_loop_head || self.ir[b].loop_type != LoopType::Pretested)
        {
            match self.find_follow(b)? {
                Some(follow) => {
                    self.ir[b].follow = Some(follow);
                    for x in unresolved.clone().iter() {
                        if x != follow && self.is_follow_of(x, follow)? {
                            self.ir[x].follow = Some(follow);
                            unresolved.remove(x);
                        }
                    }
                }
                None => {
                    unresolved.insert(b);
                }
            }
        }

        // The head or latch of the loop is the implicit follow of any condition that is left
        if self.ir[b].is_loop_head {
            let mut outside = NetHashSet::new();
            for x in unresolved.iter() {
                // This block comes after the loop, so the head isn't its follow
                let loop_follow = self.ir[b].loop_follow;
                if loop_follow.is_some_and(|follow| self.ir[x].block_id >= self.ir[follow].block_id) {
                    outside.insert(x);
                    continue;
                }
                // A single latch that several blocks lead to is probably the follow. Otherwise the latch is probably
                // within an if statement, and the head is the follow.
                let follow = match self.ir[b].loop_latches[..] {
                    [latch] if self.ir[latch].predecessors().len() > 1 => latch,
                    _ => b,
                };
                self.ir[x].follow = Some(follow);
            }
            unresolved = outside;
        }
        Ok(unresolved)
    }

    fn find_follow(&mut self, b: BlockRef) -> Result<Option<BlockRef>> {
        let end_block = self.ir[self.function].end_block;
        let (true_block, false_block) = (self.ir[b].edge_true()?, self.ir[b].edge_false()?);

        // The first candidate is the block with the most incoming blocks that this one immediately dominates
        let mut follow = None;
        let mut max_predecessors = 1;
        let successors = self.tree_successors(b)?;
        for &successor in &successors {
            let predecessors = self.ir[successor].predecessors().len();
            if predecessors > max_predecessors && successor != end_block {
                max_predecessors = predecessors;
                follow = Some(successor);
            }
        }

        // If the true branch returns, or is followed by blocks that return, the false branch is the follow
        let returns = |ir: &Ir, block: BlockRef| Ok(block.is_return(ir)? || ir[block].if_orphaned);
        let mut is_disjoint = false;
        let mut steps = 0;
        let mut test_follow = self.ir[true_block].follow;
        while let Some(block) = test_follow {
            if returns(self.ir, block)? {
                is_disjoint = true;
                break;
            }
            test_follow = self.ir[block].follow;
            steps += 1;
            if steps > self.ir.block_count() {
                return Err(Exception::stopped("The ends of the conditions go in a circle."));
            }
        }
        if follow.is_none() && (returns(self.ir, true_block)? || is_disjoint) {
            // If the false branch returns as well, there is no follow. The next block that has one takes this one over.
            let is_lone_return = false_block.is_return(self.ir)? && self.ir[false_block].predecessors().len() == 1;
            if is_lone_return || self.ir[false_block].if_orphaned {
                self.ir[b].if_orphaned = true;
            } else {
                follow = Some(false_block);
            }
        }

        // A block that dominates the end probably has it as its follow
        if follow.is_none() && successors.contains(&end_block) {
            follow = Some(end_block);
        }

        // The follow of a latch that goes back to a loop head is that head
        if follow.is_none() && self.ir[b].is_loop_latch && self.ir[false_block].is_loop_head {
            follow = Some(false_block);
        }
        Ok(follow)
    }

    /// Whether an unresolved block leads to the follow of a block above it.
    fn is_follow_of(&self, x: BlockRef, follow: BlockRef) -> Result<bool> {
        let ir = &*self.ir;
        if self.dominance.is_dominated_by(ir[x].block_index, ir[follow].block_index)? {
            return Ok(false);
        }
        let mut queue: VecDeque<_> = self.tree_successors(x)?.into();
        if ir[x].if_orphaned || queue.is_empty() {
            return Ok(true);
        }
        while let Some(block) = queue.pop_front() {
            if ir[block].successors().contains(&follow) || ir[block].follow == Some(follow) {
                return Ok(true);
            }
            queue.extend(self.tree_successors(block)?);
        }
        Ok(false)
    }
}
