use crate::luadec_core::ir::{BlockRef, FunctionRef, Identifier, IdentifierSet, InstructionKind, Ir, PhiFunction};
use crate::luadec_core::{Exception, FunctionContext, Result};
use std::collections::VecDeque;

/// Gives each definition of a register its own name (static single assignment form). Where definitions meet, phi
/// functions choose between them.
pub fn run(ir: &mut Ir, context: &mut FunctionContext, function: FunctionRef) -> Result<bool> {
    let register_count = ir[function].register_count;
    let register_count = u32::try_from(register_count).map_err(|_| {
        Exception::new(format!(
            "capacity ('{register_count}') must be a non-negative value. (Parameter 'capacity')\nActual value was {register_count}."
        ))
    })?;
    // Havok Script files have 32 bits for the count of parameters. Too many fail below.
    let mut all_registers = IdentifierSet::with_capacity(register_count.min(256) as usize);
    for register in 0..register_count {
        all_registers.insert(Identifier::register(register)?);
    }
    let liveness = function.compute_global_liveness(ir, &all_registers)?;
    ir[function].ssa_variables = IdentifierSet::new();
    let dominance = context.dominance(ir)?;

    // Insert the phi functions
    let end_block = ir[function].end_block;
    for &global in &liveness.global_identifiers {
        let mut work: VecDeque<BlockRef> = VecDeque::new();
        for (&block, killed) in ir[function].block_list().iter().zip(&liveness.killed_identifiers) {
            if block != end_block && killed.contains(global) {
                work.push_back(block);
            }
        }
        while let Some(block) = work.pop_front() {
            for &d in dominance.dominance_frontier(ir[block].block_index)? {
                let block = ir[function].block_at(d as usize)?;
                if block == end_block || ir[block].phi_functions.contains_key(global.reg_num()) {
                    continue;
                }
                // If the block only returns, it doesn't need phi functions
                let first = ir[block].first()?;
                if ir[first].as_return().is_some_and(|ret| ret.return_expressions.is_empty()) {
                    continue;
                }
                let phi = PhiFunction { left: global, right: vec![global; ir[block].predecessors().len()] };
                let phi = ir.add_instruction(InstructionKind::PhiFunction(phi));
                ir.check_size()?;
                ir[block].phi_functions.try_add(global.reg_num(), phi);
                work.push_back(block);
            }
        }
    }

    let mut renamer = Renamer {
        ir,
        function,
        counters: vec![0; register_count as usize],
        stacks: vec![Vec::new(); register_count as usize],
        uses_set: IdentifierSet::with_capacity(10),
        defines_set: IdentifierSet::with_capacity(2),
    };
    for i in 0..renamer.ir[function].parameter_count {
        renamer.new_name(Identifier::register(i as u32)?)?;
    }

    // Rename everything along the dominator tree. The stack has the blocks being visited, with the next successor.
    let begin_block = renamer.ir[function].begin_block;
    renamer.rename_block(begin_block)?;
    let mut stack = vec![(begin_block, 0)];
    while let Some((block, next)) = stack.last_mut() {
        let block = *block;
        let successors = dominance.dominance_tree_successors(renamer.ir[block].block_index)?;
        if let Some(&successor) = successors.get(*next) {
            *next += 1;
            let successor = renamer.ir[function].block_at(successor as usize)?;
            if successor != end_block {
                renamer.rename_block(successor)?;
                stack.push((successor, 0));
            }
        } else {
            renamer.leave_block(block)?;
            stack.pop();
        }
    }

    let counters = renamer.counters;
    ir[function].renamed_register_counts = Some(counters);
    Ok(true)
}

struct Renamer<'i, 'a> {
    ir: &'i mut Ir<'a>,
    function: FunctionRef,
    /// The number of names of each register so far
    counters: Vec<u32>,
    /// The names of each register that are valid in the current block, the last one on top
    stacks: Vec<Vec<Identifier>>,
    uses_set: IdentifierSet,
    defines_set: IdentifierSet,
}

impl Renamer<'_, '_> {
    fn stack(&mut self, identifier: Identifier) -> Result<&mut Vec<Identifier>> {
        self.stacks.get_mut(identifier.reg_num() as usize).ok_or_else(Exception::array_index)
    }

    fn new_name(&mut self, original: Identifier) -> Result<Identifier> {
        let register = original.reg_num();
        let counter = self.counters.get_mut(register as usize).ok_or_else(Exception::array_index)?;
        let new_name = Identifier::renamed_register(register, *counter)?;
        *counter += 1;
        self.stack(original)?.push(new_name);
        self.ir[self.function].ssa_variables.insert(new_name);
        Ok(new_name)
    }

    fn rename_block(&mut self, block: BlockRef) -> Result<()> {
        let phis: Vec<_> = self.ir[block].phi_functions.iter().map(|(register, &phi)| (register, phi)).collect();
        for (register, phi) in phis {
            let identifier = Identifier::register(register)?;
            let new_name = self.new_name(identifier)?;
            phi.rename_defines(self.ir, identifier, new_name);
        }

        for i in 0..self.ir[block].instructions.len() {
            let instruction = self.ir[block].instruction_at(i)?;
            let mut uses_set = std::mem::take(&mut self.uses_set);
            uses_set.clear();
            instruction.get_used_registers(self.ir, &mut uses_set);
            for used in uses_set.iter() {
                if let Some(&name) = self.stack(used)?.last() {
                    instruction.rename_uses(self.ir, used, name);
                }
            }
            self.uses_set = uses_set;

            let mut defines_set = std::mem::take(&mut self.defines_set);
            defines_set.clear();
            instruction.get_defined_registers(self.ir, &mut defines_set);
            for def in defines_set.iter() {
                let new_name = self.new_name(def)?;
                instruction.rename_defines(self.ir, def, new_name);
            }
            self.defines_set = defines_set;
        }

        for i in 0..self.ir[block].successors().len() {
            let successor = self.ir[block].successor_at(i)?;
            if successor == self.ir[self.function].end_block {
                continue;
            }
            // If both edges go to the same block, only the first one is found
            let index = self.ir[successor].predecessors().iter().position(|&predecessor| predecessor == block);
            let index = index.ok_or_else(Exception::list_index)?;
            let phis: Vec<_> = self.ir[successor].phi_functions.values().copied().collect();
            for phi in phis {
                let Some(phi) = self.ir[phi].as_phi_function_mut() else { continue };
                let right = phi.right.get_mut(index).ok_or_else(Exception::list_index)?;
                // Not every way here has to define the register. Such phi functions are mostly not needed and removed
                // later.
                let stack = self.stacks.get(right.reg_num() as usize).ok_or_else(Exception::array_index)?;
                *right = stack.last().copied().unwrap_or(Identifier::NULL);
            }
        }
        Ok(())
    }

    /// Takes back the names that the block defined.
    fn leave_block(&mut self, block: BlockRef) -> Result<()> {
        let mut defines_set = std::mem::take(&mut self.defines_set);
        let phis: Vec<_> = self.ir[block].phi_functions.values().copied().collect();
        for phi in phis {
            defines_set.clear();
            phi.get_defined_registers(self.ir, &mut defines_set);
            for def in defines_set.iter() {
                self.stack(def)?.pop();
            }
        }
        for i in 0..self.ir[block].instructions.len() {
            let instruction = self.ir[block].instruction_at(i)?;
            defines_set.clear();
            instruction.get_defined_registers(self.ir, &mut defines_set);
            for def in defines_set.iter() {
                self.stack(def)?.pop();
            }
        }
        self.defines_set = defines_set;
        Ok(())
    }
}
