use crate::luadec_core::ir::{BlockRef, FunctionRef, Ir};
use crate::luadec_core::{Exception, Result};

/// How large all dominance frontiers may be together. The C# has no limit, but its bit sets need a gigabyte of memory
/// for a function with 100,000 blocks.
const MAX_FRONTIER: usize = 10_000_000;

/// This many steps through the dominators take about a second.
const MAX_STEPS: u64 = 500_000_000;

/// Dominance, dominance tree and dominance frontier. Everything is by block index.
#[derive(Debug)]
pub struct DominanceAnalyzer {
    tree_successors: Vec<Vec<u32>>,
    frontier: Vec<Vec<u32>>,
    /// When a walk through the tree enters and leaves each block, which tells who dominates whom
    tree_intervals: Vec<(u32, u32)>,
}

impl DominanceAnalyzer {
    pub fn run(ir: &mut Ir, function: FunctionRef) -> Result<Self> {
        let reverse_postorder = function.number_reverse_postorder(ir, false)?;
        let ir = &*ir;
        let blocks = ir[function].block_list();
        let begin = ir[function].begin_block;
        let numbers: Vec<_> = blocks.iter().map(|&block| ir[block].reverse_postorder_number).collect();
        let mut dominators: Vec<u32> = (0..blocks.len() as u32).collect();

        // The Cooper-Harvey-Kennedy algorithm: http://www.hipersoft.rice.edu/grads/publications/dom14.pdf
        let mut steps = 0_u64;
        let mut intersect = |dominators: &[u32], mut finger1: u32, mut finger2: u32| {
            while finger1 != finger2 {
                while numbers[finger1 as usize] > numbers[finger2 as usize] {
                    finger1 = dominators[finger1 as usize];
                    steps += 1;
                }
                while numbers[finger2 as usize] > numbers[finger1 as usize] {
                    finger2 = dominators[finger2 as usize];
                    steps += 1;
                }
            }
            if steps > MAX_STEPS {
                return Err(Exception::stopped("The control flow of the function is too complex."));
            }
            Ok(finger1)
        };
        let mut changed = true;
        while changed {
            changed = false;
            for &block in &reverse_postorder {
                if block == begin {
                    continue;
                }
                let number = ir[block].reverse_postorder_number;
                let predecessors = ir[block].predecessors();
                let first_processed = predecessors
                    .iter()
                    .copied()
                    .find(|&predecessor| number > ir[predecessor].reverse_postorder_number)
                    .ok_or_else(Exception::no_matching_element)?;
                let mut new_dominator = ir[first_processed].block_index as u32;
                for &predecessor in predecessors {
                    let index = ir[predecessor].block_index as u32;
                    if predecessor != first_processed && (dominators[index as usize] != index || predecessor == begin) {
                        new_dominator = intersect(&dominators, index, new_dominator)?;
                    }
                }
                let dominator = &mut dominators[ir[block].block_index];
                if *dominator != new_dominator {
                    *dominator = new_dominator;
                    changed = true;
                }
            }
        }

        let mut tree_successors = vec![Vec::new(); blocks.len()];
        for (block, &dominator) in dominators.iter().enumerate() {
            if dominator as usize != block {
                tree_successors[dominator as usize].push(block as u32);
            }
        }

        // The C# loses blocks of some frontiers in functions with 97 blocks or more, and reads memory that other files
        // left behind instead (BitSetArray.CopySetIndicesToSpan). These are the right ones.
        let mut frontier = vec![Vec::new(); blocks.len()];
        let mut frontier_size = 0;
        for (i, &block) in blocks.iter().enumerate() {
            let predecessors = ir[block].predecessors();
            if predecessors.len() <= 1 {
                continue;
            }
            for &predecessor in predecessors {
                let mut runner = ir[predecessor].block_index;
                // Where another predecessor has been, the rest of the way is done as well
                while runner as u32 != dominators[i] && frontier[runner].last() != Some(&(i as u32)) {
                    frontier[runner].push(i as u32);
                    frontier_size += 1;
                    runner = dominators[runner] as usize;
                }
            }
            if frontier_size > MAX_FRONTIER {
                return Err(Exception::stopped("The control flow of the function is too complex."));
            }
        }

        let mut tree_intervals = vec![(0, 0); blocks.len()];
        let mut time = 0;
        let mut stack = vec![(ir[begin].block_index, 0)];
        while let Some((block, next)) = stack.last_mut() {
            if *next == 0 {
                tree_intervals[*block].0 = time;
                time += 1;
            }
            match tree_successors[*block].get(*next) {
                Some(&successor) => {
                    *next += 1;
                    stack.push((successor as usize, 0));
                }
                None => {
                    tree_intervals[*block].1 = time;
                    stack.pop();
                }
            }
        }

        Ok(Self { tree_successors, frontier, tree_intervals })
    }

    /// Whether the first block is on every way to the second one (`Dominance(block).Contains(dominator)`).
    pub fn is_dominated_by(&self, block: usize, dominator: usize) -> Result<bool> {
        let (&(enter, _), &(dominator_enter, dominator_leave)) = self
            .tree_intervals
            .get(block)
            .zip(self.tree_intervals.get(dominator))
            .ok_or_else(Exception::array_index)?;
        Ok(dominator_enter <= enter && enter < dominator_leave)
    }

    pub fn dominance_frontier(&self, block: usize) -> Result<&[u32]> {
        self.frontier.get(block).map(Vec::as_slice).ok_or_else(Exception::array_index)
    }

    pub fn dominance_tree_successors(&self, block: usize) -> Result<&[u32]> {
        self.tree_successors.get(block).map(Vec::as_slice).ok_or_else(Exception::array_index)
    }

    /// The tree successors as blocks
    pub fn successor_blocks(&self, ir: &Ir, function: FunctionRef, block: BlockRef) -> Result<Vec<BlockRef>> {
        let successors = self.dominance_tree_successors(ir[block].block_index)?;
        successors.iter().map(|&successor| ir[function].block_at(successor as usize)).collect()
    }
}
