use crate::luadec_core::analyzers::DominanceAnalyzer;
use crate::luadec_core::cfg::LoopType;
use crate::luadec_core::ir::{
    BinOpType, BlockRef, ConstantType, ExpressionKind, ExpressionRef, FunctionRef, GenericFor, Identifier, IfStatement,
    InstructionKind, InstructionRef, Ir, NumericFor, While,
};
use crate::luadec_core::{Exception, FunctionContext, Result};
use std::cell::Cell;
use std::collections::HashSet;

/// Turns the control flow graph into a syntax tree of ifs and loops.
pub fn run(ir: &mut Ir, context: &mut FunctionContext, function: FunctionRef) -> Result<bool> {
    if ir[function].is_ast {
        return Ok(false);
    }
    let dominance = context.dominance(ir)?;
    let mut transform = AstTransform { ir, function, used_follows: HashSet::new() };

    // Step 1: build the ifs and loops based on the follows
    for node in function.postorder_traversal(transform.ir, true, true)? {
        transform.transform(node.ok_or_else(Exception::null_reference)?)?;
    }

    // Step 2: what needs all of them
    transform.insert_empty_elses(&dominance)?;

    // Step 3: remove the jumps at the end of follows
    let AstTransform { ir, used_follows, .. } = transform;
    for follow in used_follows {
        if ir[follow].instructions.last().is_some_and(|&last| ir[last].is_jump()) {
            ir[follow].instructions.pop();
        }
    }

    // Step 4: warn about blocks that are missing
    let begin_block = ir[function].begin_block;
    for block in function.postorder_traversal(ir, true, true)? {
        let block = block.ok_or_else(Exception::null_reference)?;
        if block != begin_block && !ir[block].is_code_generated() {
            let (block_id, function_id) = (ir[block].block_id, ir[function].function_id);
            ir[function].warnings.push(format!(
                "-- Warning: block_{block_id} in function {function_id} was not used in code generation. THIS IS LIKELY A \
                 DECOMPILER BUG!"
            ));
        }
    }
    ir[function].is_ast = true;
    Ok(true)
}

/// The block that is executed last in a block with everything below it
fn last_block_in_scope(ir: &Ir, mut block: BlockRef) -> Result<BlockRef> {
    let mut steps = 0;
    while let Some(&last) = ir[block].instructions.last() {
        let next = match &ir[last].kind {
            InstructionKind::IfStatement(i) => i.follow.or(i.false_block).or(i.true_block),
            InstructionKind::While(w) => w.follow,
            InstructionKind::GenericFor(g) => g.follow,
            InstructionKind::NumericFor(n) => n.follow,
            _ => None,
        };
        let Some(next) = next else { break };
        block = next;
        steps += 1;
        if steps > ir.block_count() {
            return Err(Exception::stopped("The blocks of the syntax tree go in a circle."));
        }
    }
    Ok(block)
}

/// Whether this is one branch of a condition whose follow is another block (`IsConditionalBranch`)
fn is_conditional_branch(ir: &Ir, block: BlockRef) -> Result<bool> {
    let &[predecessor] = ir[block].predecessors() else { return Ok(false) };
    let Some(follow) = ir[predecessor].follow.filter(|_| ir[predecessor].has_instructions()) else { return Ok(false) };
    Ok(predecessor.is_conditional_jump(ir)? && follow != block)
}

struct AstTransform<'i, 'a> {
    ir: &'i mut Ir<'a>,
    function: FunctionRef,
    /// The blocks that are in the tree as what comes after an if or loop
    used_follows: HashSet<BlockRef>,
}

impl AstTransform<'_, '_> {
    fn mark_code_generated(&mut self, block: BlockRef) {
        let function_id = self.ir[self.function].function_id;
        if let Some(warning) = self.ir[block].mark_code_generated(function_id) {
            self.ir[self.function].warnings.push(warning);
        }
    }

    /// The follow for a new statement, if none has it yet
    fn use_follow(&mut self, follow: Option<BlockRef>) -> Option<BlockRef> {
        let follow = follow.filter(|&follow| self.used_follows.insert(follow))?;
        self.mark_code_generated(follow);
        Some(follow)
    }

    fn is_jump(&self, instruction: InstructionRef) -> bool {
        self.ir[instruction].is_jump()
    }

    fn transform(&mut self, node: BlockRef) -> Result<()> {
        // A for loop is a pretested loop whose follow isn't its head
        let block = &self.ir[node];
        if block.loop_follow.is_some_and(|follow| follow != node)
            && block.predecessors().len() >= 2
            && block.loop_type == LoopType::Pretested
        {
            self.transform_pretested(node)?;
        }
        match self.ir[node].loop_type {
            LoopType::Posttested => self.transform_repeat_until(node)?,
            LoopType::Endless => self.transform_infinite_while(node)?,
            _ => {}
        }
        if let (Some(&last), Some(follow)) = (self.ir[node].instructions.last(), self.ir[node].follow) {
            if let Some(condition) = self.ir[last].as_conditional_jump() {
                self.transform_if_statement(node, condition, follow)?;
            }
        }
        Ok(())
    }

    /// The block from which a loop is entered: the first predecessor of its head that isn't a latch
    fn loop_initializer(&self, node: BlockRef) -> Result<BlockRef> {
        let block = &self.ir[node];
        let initializer = block.predecessors().iter().copied().find(|block_| !block.loop_latches.contains(block_));
        initializer.ok_or_else(Exception::no_matching_element)
    }

    fn transform_pretested(&mut self, node: BlockRef) -> Result<()> {
        let initializer = self.loop_initializer(node)?;
        let ir = &*self.ir;
        let last = *ir[node].instructions.last().ok_or_else(Exception::no_elements)?;
        let last_condition = ir[last].as_conditional_jump();
        let operation = last_condition.and_then(|condition| condition.as_bin_op(ir)).map(|op| op.operation);
        if operation == Some(BinOpType::LoopCompare) {
            return self.transform_numeric_for(node, initializer);
        }

        let first = ir[node].first()?;
        if operation.is_some() {
            if let Some(iterator) = self.called_iterator(first) {
                if let [.., second_last, _] = ir[initializer].instructions[..] {
                    if let Some(assignment) = ir[second_last].as_assignment() {
                        let &left = assignment.left_list.first().ok_or_else(Exception::list_index)?;
                        if left.as_identifier(ir) == Some(iterator) {
                            return self.transform_generic_for(node, initializer);
                        }
                    }
                }
            }
        }
        if let Some(condition) = ir[first].as_conditional_jump() {
            let body = ir[node].edge_true()?;
            return self.transform_while(node, initializer, condition, body, false);
        }
        if let Some(condition) = last_condition.filter(|_| ir[node].loop_latches == [node]) {
            let body = ir[node].edge_false()?;
            return self.transform_while(node, initializer, condition, body, true);
        }
        Ok(())
    }

    /// The register of the iterator function, if the first instruction of a loop assigns what it returns
    fn called_iterator(&self, first: InstructionRef) -> Option<Identifier> {
        match &self.ir[self.ir[first].as_assignment()?.right?].kind {
            ExpressionKind::FunctionCall(call) => call.function.as_identifier(self.ir),
            _ => None,
        }
    }

    /// Takes the last instruction of a block, if it is an assignment. Returns its value as well.
    fn pop_assignment(&mut self, block: BlockRef) -> Option<(InstructionRef, Option<ExpressionRef>)> {
        let &last = self.ir[block].instructions.last()?;
        let right = self.ir[last].as_assignment()?.right;
        self.ir[block].instructions.pop();
        Some((last, right))
    }

    /// Whether this is `a = a - c`, where a and c are the registers of the variable and the step of a loop
    fn is_loop_preparation(&self, instruction: InstructionRef) -> bool {
        let ir = &*self.ir;
        let register = |expression: ExpressionRef| Some(expression.as_register(ir)?.reg_num());
        let registers = || {
            let (assignment, left) = ir[instruction].as_single_assignment()?;
            let op = assignment.right?.as_bin_op(ir).filter(|op| op.operation == BinOpType::Sub)?;
            Some((register(left)?, register(op.left)?, register(op.right)?))
        };
        registers().is_some_and(|(variable, left, step)| variable == left && variable + 2 == step)
    }

    fn transform_numeric_for(&mut self, node: BlockRef, initializer: BlockRef) -> Result<()> {
        if self.is_jump(self.ir[initializer].last()?) {
            self.ir[initializer].instructions.pop();
        }
        let increment_instruction = self.ir[node].instruction_from_end(2)?;
        let increment = self.ir[increment_instruction].as_assignment().ok_or_else(Exception::plain)?.right;
        let increment = increment.and_then(|increment| increment.as_bin_op(self.ir)).ok_or_else(Exception::plain)?;
        let mut increment = increment.right;

        // Lua 5.0 subtracts the step once before the loop
        if self.ir[initializer].instructions.last().is_some_and(|&last| self.is_loop_preparation(last)) {
            self.ir[initializer].instructions.pop();
        }

        // The step, limit and initial value are assigned before the loop
        let last = self.ir[initializer].instructions.last();
        let has_step = last.and_then(|&last| self.ir[last].as_assignment()).is_some_and(|last| last.right.is_some());
        if has_step {
            if let Some((_, Some(step))) = self.pop_assignment(initializer) {
                increment = step;
            }
        }
        let limit = self.pop_assignment(initializer).and_then(|(_, limit)| limit);
        let initial = self.pop_assignment(initializer).map(|(initial, _)| initial);

        let body = self.ir[node].edge_false()?;
        self.mark_code_generated(body);
        let follow = self.use_follow(self.ir[node].loop_follow);
        let numeric_for = NumericFor { initial, limit, increment, body, follow };
        self.add_statement(initializer, InstructionKind::NumericFor(numeric_for));
        self.mark_code_generated(node);
        // The head might be the follow of an if statement, which must not add it again
        self.used_follows.insert(node);

        for i in 0..self.ir[node].loop_latches.len() {
            let latch = self.ir[node].loop_latches[i];
            if !self.ir[latch].has_instructions() || is_conditional_branch(self.ir, latch)? {
                continue;
            }
            if self.ir[self.ir[latch].last()?].as_jump() == Some(node) {
                self.ir[latch].instructions.pop();
            }
        }
        Ok(())
    }

    /// Adds a statement to the end of a block, in place of a jump that is there.
    fn add_statement(&mut self, block: BlockRef, statement: InstructionKind<'static>) {
        let statement = self.ir.add_instruction(statement);
        if self.ir[block].instructions.last().is_some_and(|&last| self.is_jump(last)) {
            self.ir[block].instructions.pop();
        }
        self.ir[block].instructions.push(statement);
    }

    fn transform_generic_for(&mut self, node: BlockRef, initializer: BlockRef) -> Result<()> {
        // The block before the loop has the assignment of the iterator function, state and variable
        let mut right = None;
        for (i, &instruction) in self.ir[initializer].instructions.iter().enumerate().rev() {
            right = self.ir[instruction].as_assignment().and_then(|assignment| assignment.right);
            if right.is_some() {
                self.ir[initializer].instructions.remove(i);
                break;
            }
        }
        let right = match right {
            Some(right) => right,
            None => self.ir.add_expression(ExpressionKind::Empty)?,
        };

        // The loop head has the loop variables
        let first = self.ir[node].first()?;
        let Some(assignment) = self.ir[first].as_assignment() else {
            return Err(Exception::new("Unknown for pattern"));
        };
        let left_list = assignment.left_list.clone();
        let iterator = self.ir.assignment(left_list, Some(right));
        let iterator = self.ir.add_instruction(iterator);
        self.ir[node].instructions.remove(0);

        let (true_block, false_block) = (self.ir[node].edge_true()?, self.ir[node].edge_false()?);
        let is_true_first =
            self.ir[true_block].reverse_postorder_number < self.ir[false_block].reverse_postorder_number;
        let body = if is_true_first { true_block } else { false_block };
        self.mark_code_generated(body);
        let follow = self.use_follow(self.ir[node].loop_follow);
        self.ir[initializer].last()?;
        self.add_statement(initializer, InstructionKind::GenericFor(GenericFor { iterator, body, follow }));
        self.mark_code_generated(node);
        self.used_follows.insert(node);
        Ok(())
    }

    /// `while` or `repeat ... until` with a single block, where the head has the condition
    fn transform_while(
        &mut self,
        node: BlockRef,
        initializer: BlockRef,
        condition: ExpressionRef,
        body: BlockRef,
        is_post_tested: bool,
    ) -> Result<()> {
        self.ir[node].instructions.pop();
        self.mark_code_generated(body);
        let follow = self.use_follow(self.ir[node].loop_follow);
        let while_loop =
            InstructionKind::While(While { condition, body, follow, is_post_tested, is_block_inlined: false });
        if self.ir[initializer].successors().len() == 1 {
            if is_post_tested {
                self.ir[initializer].last()?;
            }
            self.add_statement(initializer, while_loop);
        } else {
            let while_loop = self.ir.add_instruction(while_loop);
            self.ir[node].instructions.push(while_loop);
        }
        self.remove_latch_jumps(node, false)?;
        self.mark_code_generated(node);
        self.used_follows.insert(node);
        Ok(())
    }

    /// Removes the jumps back to the head of a loop.
    fn remove_latch_jumps(&mut self, node: BlockRef, conditional: bool) -> Result<()> {
        for i in 0..self.ir[node].predecessors().len() {
            let predecessor = self.ir[node].predecessor_at(i)?;
            if !self.ir[predecessor].is_loop_latch || is_conditional_branch(self.ir, predecessor)? {
                continue;
            }
            let last = &self.ir[self.ir[predecessor].last()?];
            if last.as_jump().is_some() || (conditional && last.is_jump()) {
                self.ir[predecessor].instructions.pop();
            }
        }
        Ok(())
    }

    fn transform_repeat_until(&mut self, node: BlockRef) -> Result<()> {
        let unrecognized = || Exception::new("Unrecognized post-tested loop");
        let &[latch] = &self.ir[node].loop_latches[..] else { return Err(unrecognized()) };
        let &last = self.ir[latch].instructions.last().ok_or_else(unrecognized)?;
        let condition = match self.ir[last].kind {
            InstructionKind::ConditionalJump { condition, .. } => condition,
            InstructionKind::Jump(_) => {
                return Err(Exception::new(
                    "Unable to cast object of type 'LuaDecompilerCore.IR.Jump' to type \
                     'LuaDecompilerCore.IR.ConditionalJump'.",
                ))
            }
            _ => return Err(unrecognized()),
        };
        self.add_loop_around(node, condition, true, |_, block| block != latch)?;
        self.remove_latch_jumps(node, true)?;
        self.mark_code_generated(node);
        self.used_follows.insert(node);
        Ok(())
    }

    fn transform_infinite_while(&mut self, node: BlockRef) -> Result<()> {
        let condition = self.ir.constant(ConstantType::Bool(true), -1);
        self.add_loop_around(node, condition, false, |ir, block| !ir[node].loop_latches.contains(&block))?;
        self.remove_latch_jumps(node, false)?;
        self.mark_code_generated(node);
        self.used_follows.insert(node);
        Ok(())
    }

    /// Adds a loop whose body starts with its head. If it can't be put in the block before it, it goes into the head
    /// itself.
    fn add_loop_around(
        &mut self,
        node: BlockRef,
        condition: ExpressionRef,
        is_post_tested: bool,
        is_initializer: impl Fn(&Ir, BlockRef) -> bool,
    ) -> Result<()> {
        let follow = self.use_follow(self.ir[node].loop_follow);
        let mut while_loop = While { condition, body: node, follow, is_post_tested, is_block_inlined: false };
        let predecessors = self.ir[node].predecessors();
        if predecessors.len() == 2 {
            let initializer = predecessors.iter().copied().find(|&block| is_initializer(self.ir, block));
            let initializer = initializer.ok_or_else(Exception::no_matching_element)?;
            if self.ir[initializer].successors().len() == 1 {
                self.add_statement(initializer, InstructionKind::While(while_loop));
                return Ok(());
            }
        }
        while_loop.is_block_inlined = true;
        let while_loop = self.ir.add_instruction(InstructionKind::While(while_loop));
        self.ir[node].is_infinite_loop = true;
        self.ir[node].instructions.insert(0, while_loop);
        Ok(())
    }

    fn transform_if_statement(&mut self, node: BlockRef, condition: ExpressionRef, follow: BlockRef) -> Result<()> {
        let (true_block, false_block) = (self.ir[node].edge_true()?, self.ir[node].edge_false()?);
        let mut if_statement =
            IfStatement { condition, true_block: None, false_block: None, follow: None, is_else_if: Cell::new(false) };
        // Whether the jump at the end of a branch goes to the block right after it
        let jumps_to_next =
            |ir: &Ir, block: BlockRef, destination: BlockRef| ir[block].block_index + 1 == ir[destination].block_index;
        if true_block != follow {
            if_statement.true_block = Some(true_block);
            self.mark_code_generated(true_block);
            if let Some(destination) = self.ir[self.ir[true_block].last()?].as_jump() {
                let leads_to_loop = |ir: &Ir| Ok(ir[ir[true_block].edge_true()?].is_loop_head);
                // A jump to the block right after this one is dealt with later
                if (self.ir[true_block].is_loop_latch || !leads_to_loop(self.ir)?)
                    && !jumps_to_next(self.ir, true_block, destination)
                {
                    self.ir[true_block].instructions.pop();
                }
            }
        }
        if false_block != follow {
            if_statement.false_block = Some(false_block);
            self.mark_code_generated(false_block);
            if let Some(destination) = self.ir[self.ir[false_block].last()?].as_jump() {
                if !jumps_to_next(self.ir, false_block, destination) {
                    self.ir[false_block].instructions.pop();
                }
            }
        }
        if_statement.follow = self.use_follow(Some(follow));
        let if_statement = self.ir.add_instruction(InstructionKind::IfStatement(if_statement));
        self.ir[node].set_last(if_statement)
    }

    /// An if statement may jump to its follow although that comes right after it. That means that there is an empty else
    /// in the source.
    fn insert_empty_elses(&mut self, dominance: &DominanceAnalyzer) -> Result<()> {
        // Goes through the dominator tree, each block after the ones below it. The stack has the blocks being visited
        // with the head of the loop they are in, and the next successor.
        let begin_block = self.ir[self.function].begin_block;
        let mut stack: Vec<(BlockRef, Option<BlockRef>, usize)> = vec![(begin_block, None, 0)];
        while let Some(top) = stack.last_mut() {
            let (node, loop_head, next) = *top;
            top.2 += 1;
            if let Some(&successor) = dominance.dominance_tree_successors(self.ir[node].block_index)?.get(next) {
                let successor = self.ir[self.function].block_at(successor as usize)?;
                let is_in_loop = self.ir[node].is_loop_head && self.ir[node].loop_follow != Some(successor);
                stack.push((successor, if is_in_loop { Some(node) } else { loop_head }, 0));
                continue;
            }
            stack.pop();
            self.insert_empty_else_if_needed(node, loop_head)?;
        }
        Ok(())
    }

    fn as_if_statement(&self, instruction: InstructionRef) -> Option<&IfStatement> {
        match &self.ir[instruction].kind {
            InstructionKind::IfStatement(if_statement) => Some(if_statement),
            _ => None,
        }
    }

    fn insert_empty_else_if_needed(&mut self, node: BlockRef, loop_head: Option<BlockRef>) -> Result<()> {
        let Some(&last) = self.ir[node].instructions.last() else { return Ok(()) };
        let Some(if_statement) = self.as_if_statement(last) else { return Ok(()) };
        let Some(follow) = self.ir[node].follow.or(loop_head) else { return Ok(()) };
        let (branch, mut found) = match (if_statement.true_block, if_statement.false_block) {
            (Some(true_block), None) => (true_block, Some(last)),
            (_, Some(false_block)) if self.ir[false_block].instructions.len() == 1 => (false_block, None),
            _ => return Ok(()),
        };

        // A jump to the follow at the end of the branch, although the follow is the next block
        let end_block = last_block_in_scope(self.ir, branch)?;
        let jumps_to_follow = self.ir[end_block].instructions.last().is_some_and(|&jump| {
            self.ir[jump].as_jump() == Some(follow) && self.ir[end_block].block_index + 1 == self.ir[follow].block_index
        });
        if !jumps_to_follow {
            return Ok(());
        }

        // In an if-else chain, the empty else belongs to the last statement
        let mut search_block = branch;
        let mut steps = 0;
        while found.is_none() {
            let [instruction] = self.ir[search_block].instructions[..] else { return Ok(()) };
            let Some(statement) = self.as_if_statement(instruction) else { return Ok(()) };
            match (statement.false_block, statement.follow) {
                (None, None) => found = Some(instruction),
                (Some(false_block), None) => search_block = false_block,
                _ => return Ok(()),
            }
            steps += 1;
            if steps > self.ir.block_count() {
                return Err(Exception::stopped("The blocks of the syntax tree go in a circle."));
            }
        }

        // The block may only have the jump because it was empty in the bytecode
        if !self.ir[end_block].is_empty_if {
            let empty_block = self.function.create_basic_block(self.ir, false);
            self.mark_code_generated(empty_block);
            if let Some(InstructionKind::IfStatement(statement)) = found.map(|found| &mut self.ir[found].kind) {
                statement.false_block = Some(empty_block);
            }
        }
        self.ir[end_block].instructions.pop();
        Ok(())
    }
}
