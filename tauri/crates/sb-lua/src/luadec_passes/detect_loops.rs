use crate::luadec_core::cfg::AbstractGraph;
use crate::luadec_core::ir::{FunctionRef, Ir};
use crate::luadec_core::{Exception, FunctionContext, Result};

/// Finds the loops and marks the blocks at their start and end.
pub fn run(ir: &mut Ir, _: &mut FunctionContext, function: FunctionRef) -> Result<bool> {
    let mut graph = AbstractGraph::new(ir, ir[function].block_list(), ir[function].begin_block)?;
    graph.detect_loops(ir)?;
    for (latch, heads) in graph.loop_latches.iter() {
        let latch = graph.original_block(latch);
        for &head in heads {
            let &(loop_type, follow) = graph.loops.get(head).ok_or_else(Exception::plain)?;
            let block = &mut ir[graph.original_block(head)];
            block.is_loop_head = true;
            block.loop_latches.push(latch);
            block.loop_type = loop_type;
            if let Some(follow) = follow {
                block.loop_follow = Some(graph.original_block(follow));
                ir[latch].is_loop_latch = true;
            }
        }
    }
    Ok(false)
}
