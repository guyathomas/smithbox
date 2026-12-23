use crate::luadec_core::analyzers::{IdentifierDefinitionUseAnalyzer, LocalVariablesAnalyzer};
use crate::luadec_core::ir::{
    BlockRef, ExpressionKind, ExpressionRef, FunctionRef, Identifier, IdentifierSet, InstructionRef, Ir,
};
use crate::luadec_core::{FunctionContext, Result};

/// Moves the values of temporary registers to where they are used, which turns the instructions back into expressions.
pub fn run(ir: &mut Ir, context: &mut FunctionContext, function: FunctionRef) -> Result<bool> {
    let locals = context.local_variables(ir)?;
    let definition_use = context.definition_use(ir)?;
    let mut propagation = Propagation {
        ir,
        function,
        locals: &locals,
        definition_use: &definition_use,
        uses_set: IdentifierSet::with_capacity(10),
        call_uses_set: IdentifierSet::with_capacity(10),
    };
    let mut ir_changed = false;
    loop {
        let mut changed = false;
        for b in 0..propagation.ir[function].block_list().len() {
            let block = propagation.ir[function].block_at(b)?;
            changed |= propagation.propagate_in_block(block)?;
        }
        for b in 0..propagation.ir[function].block_list().len() {
            let block = propagation.ir[function].block_at(b)?;
            changed |= propagation.merge_self_arguments(block)?;
        }
        if !changed {
            break;
        }
        ir_changed = true;
    }
    if ir_changed {
        context.invalidate_definition_use();
        context.invalidate_local_variables();
    }
    Ok(ir_changed)
}

struct Propagation<'i, 'a> {
    ir: &'i mut Ir<'a>,
    function: FunctionRef,
    locals: &'i LocalVariablesAnalyzer,
    definition_use: &'i IdentifierDefinitionUseAnalyzer,
    uses_set: IdentifierSet,
    call_uses_set: IdentifierSet,
}

impl Propagation<'_, '_> {
    fn propagate_in_block(&mut self, block: BlockRef) -> Result<bool> {
        let mut changed = false;
        let mut i = 0;
        while let Some(&instruction) = self.ir[block].instructions.get(i) {
            // The C# starts again at the first instruction after each replacement, and even before the other uses of
            // this one, so nothing is before it for those
            let mut previous = i.checked_sub(1).and_then(|i| self.ir[block].instructions.get(i)).copied();
            let mut next = i + 1;
            let mut uses_set = std::mem::take(&mut self.uses_set);
            uses_set.clear();
            instruction.get_used_registers(self.ir, &mut uses_set);
            for used in uses_set.iter() {
                let Some((definition, value)) = self.find_value(instruction, previous, used)? else { continue };
                if !instruction.replace_uses(self.ir, used, value)? {
                    continue;
                }
                if self.ir[self.function].has_shared_expressions {
                    value.check_tree(self.ir)?;
                }
                let position = self.definition_use.defining_position(used)?;
                let defining_block = self.ir[self.function].block_at(position.map_or(usize::MAX, |(b, _)| b))?;
                changed = true;
                instruction.absorb(self.ir, definition);
                let instructions = &mut self.ir[defining_block].instructions;
                let position = match previous {
                    Some(previous) if defining_block == block && previous == definition => Some(i - 1),
                    _ => instructions.iter().position(|&instruction| instruction == definition),
                };
                if let Some(position) = position {
                    instructions.remove(position);
                }
                self.ir[self.function].ssa_variables.remove(used);
                if block == defining_block {
                    // Nothing has changed for the instructions before the removed one, so they don't have to be looked
                    // at again, unless they share expressions with this one
                    let restart = if self.ir[self.function].has_shared_expressions { 0 } else { position.unwrap_or(i) };
                    next = next.min(restart).min(i);
                    previous = None;
                }
            }
            self.uses_set = uses_set;
            i = next;
        }
        Ok(changed)
    }

    /// The instruction that defines a register and its value, if the value can be moved to a use of the register.
    fn find_value(
        &mut self,
        instruction: InstructionRef,
        previous: Option<InstructionRef>,
        used: Identifier,
    ) -> Result<Option<(InstructionRef, ExpressionRef)>> {
        let ir = &*self.ir;
        let Some(definition) = self.definition_use.defining_instruction(used)? else { return Ok(None) };
        let is_list_element = match definition.get_single_define(ir) {
            Some(def) => self.definition_use.is_list_initializer_element(def)?,
            None => false,
        };
        let Some((assignment, _)) = ir[definition].as_single_assignment() else { return Ok(None) };
        let Some(value) = assignment.right.filter(|_| assignment.local_assignments.is_none()) else { return Ok(None) };
        if assignment.propagate_always {
            return Ok(Some((definition, value)));
        }

        let is_temporary = || {
            Ok(self.definition_use.use_count(used)? == 1
                && (previous == Some(definition) || is_list_element)
                && ir[definition].original_block == ir[instruction].original_block
                && !self.locals.is_local(used))
        };
        let is_local_declaration = || {
            ir[instruction]
                .as_single_assignment()
                .filter(|(assignment, _)| assignment.is_local_declaration.get())
                .and_then(|(_, left)| left.as_register(ir))
                .is_some_and(|register| register.reg_num() == used.reg_num())
        };
        if !is_temporary()? && !is_local_declaration() {
            return Ok(None);
        }

        let last_index = ir[definition].instruction_indices.end().wrapping_sub(1);
        if let Some(call) = ir[instruction].as_assignment().and_then(|assignment| assignment.right) {
            // Don't substitute if the register was defined before the code of the function call even began. Function
            // chaining still has to work, though, where the function itself is the register.
            if let ExpressionKind::FunctionCall(function_call) = &ir[call].kind {
                if last_index < function_call.function_def_index {
                    self.call_uses_set.clear();
                    call.get_used_registers(ir, &mut self.call_uses_set);
                    let is_called = match ir[function_call.function].kind {
                        ExpressionKind::IdentifierReference { identifier, .. } => identifier == used,
                        ExpressionKind::TableAccess { table, table_index, .. } => {
                            function_call.is_this_call
                                && table.as_identifier(ir) == Some(used)
                                && matches!(ir[table_index].kind, ExpressionKind::Constant(_))
                        }
                        _ => false,
                    };
                    if self.call_uses_set.contains(used) && !is_called {
                        return Ok(None);
                    }
                }
            }
        }
        if let Some(ret) = ir[instruction].as_return() {
            if let [expression] = ret.return_expressions[..] {
                match &ir[expression].kind {
                    ExpressionKind::FunctionCall(call) if last_index < call.function_def_index => return Ok(None),
                    // The compiler would have generated a tail call if this weren't a local
                    ExpressionKind::IdentifierReference { .. } if value.is_function_call(ir) && !ret.is_tail_return => {
                        return Ok(None)
                    }
                    _ => {}
                }
            }
        }

        // The use has to be within the temporary registers of this instruction
        let is_in_range = instruction.get_temporary_register_range(ir).contains(used.reg_num() as i32);
        Ok(is_in_range.then_some((definition, value)))
    }

    /// For a method call on a global, the compiler loads the global to a register that is both the object and the first
    /// argument. This moves the global into the call.
    fn merge_self_arguments(&mut self, block: BlockRef) -> Result<bool> {
        let mut changed = false;
        let instructions = std::mem::take(&mut self.ir[block].instructions);
        let mut kept: Vec<InstructionRef> = Vec::with_capacity(instructions.len());
        for instruction in instructions {
            if let Some(&previous) = kept.last() {
                if let Some((identifier, value)) = self.find_self_argument(instruction, previous)? {
                    instruction.replace_uses(self.ir, identifier, value)?;
                    instruction.absorb(self.ir, previous);
                    kept.pop();
                    changed = true;
                }
            }
            kept.push(instruction);
        }
        self.ir[block].instructions = kept;
        Ok(changed)
    }

    fn find_self_argument(
        &self,
        instruction: InstructionRef,
        previous: InstructionRef,
    ) -> Result<Option<(Identifier, ExpressionRef)>> {
        let ir = &*self.ir;
        let (call, is_return) = match (ir[instruction].as_assignment(), ir[instruction].as_return()) {
            (Some(assignment), _) => (assignment.right, false),
            (_, Some(ret)) => match ret.return_expressions[..] {
                [expression] => (Some(expression), true),
                _ => (None, true),
            },
            _ => (None, false),
        };
        let first_arg = call.and_then(|call| match &ir[call].kind {
            ExpressionKind::FunctionCall(call) if call.is_this_call || is_return => {
                call.args.first()?.as_identifier(ir)
            }
            _ => None,
        });
        let Some(identifier) = first_arg else { return Ok(None) };
        if self.definition_use.use_count(identifier)? != 2 {
            return Ok(None);
        }
        let Some((assignment, left)) = ir[previous].as_single_assignment() else { return Ok(None) };
        let is_value = |value: &ExpressionRef| {
            matches!(ir[*value].kind, ExpressionKind::IdentifierReference { .. } | ExpressionKind::Constant(_))
        };
        let value = assignment.right.filter(is_value).filter(|_| left.as_identifier(ir) == Some(identifier));
        Ok(value.map(|value| (identifier, value)))
    }
}
