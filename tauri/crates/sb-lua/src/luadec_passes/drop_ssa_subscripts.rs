use crate::luadec_core::analyzers::DominanceAnalyzer;
use crate::luadec_core::ir::{BlockRef, FunctionRef, Identifier, IdentifierSet, InstructionRef, Ir};
use crate::luadec_core::{FunctionContext, Result};
use std::collections::HashMap;
use std::rc::Rc;

/// Gives all names of a register the same name again. If there is debug information, each local variable keeps its own.
pub fn run(ir: &mut Ir, context: &mut FunctionContext, function: FunctionRef) -> Result<bool> {
    let dominance = context.dominance(ir)?;
    let mut defines_set = IdentifierSet::with_capacity(2);
    let mut uses_set = IdentifierSet::with_capacity(10);
    for b in 0..ir[function].block_list().len() {
        let block = ir[function].block_at(b)?;
        let phis = ir[block].phi_functions.values().filter_map(|&phi| ir[phi].as_phi_function());
        let merged: Vec<_> = phis.map(|phi| phi.left.without_subscript()).collect();
        ir[block].phi_merged.union_with(merged);
        ir[block].phi_functions.clear();
        for i in 0..ir[block].instructions.len() {
            let instruction = ir[block].instruction_at(i)?;
            defines_set.clear();
            uses_set.clear();
            instruction.get_defined_registers(ir, &mut defines_set);
            instruction.get_used_registers(ir, &mut uses_set);
            for def in defines_set.iter().filter(|def| def.is_renamed_register()) {
                instruction.rename_defines(ir, def, def.without_subscript());
            }
            for used in uses_set.iter().filter(|used| used.is_renamed_register()) {
                instruction.rename_uses(ir, used, used.without_subscript());
            }
        }
    }

    // A definition where the debug information says that a local variable starts gets a new name, which is valid in all
    // blocks that this one dominates
    let begin_block = ir[function].begin_block;
    let mut renamer = Renamer { ir, function, dominance: &dominance, counter: 0, defines_set, uses_set };
    let mut stack = vec![(begin_block, Rc::new(HashMap::new()))];
    while let Some((block, mut replacements)) = stack.pop() {
        renamer.rename_block(block, &mut replacements)?;
        let successors = renamer.dominance.successor_blocks(renamer.ir, renamer.function, block)?;
        stack.extend(successors.into_iter().rev().map(|successor| (successor, replacements.clone())));
    }
    Ok(true)
}

/// The names of the registers in the current block
type Replacements = Rc<HashMap<Identifier, Identifier>>;

struct Renamer<'i, 'a> {
    ir: &'i mut Ir<'a>,
    function: FunctionRef,
    dominance: &'i DominanceAnalyzer,
    counter: u32,
    defines_set: IdentifierSet,
    uses_set: IdentifierSet,
}

impl Renamer<'_, '_> {
    fn rename_block(&mut self, block: BlockRef, replacements: &mut Replacements) -> Result<()> {
        if !replacements.is_empty() {
            let merged: Vec<_> = self.ir[block].phi_merged.iter().collect();
            for phi in merged {
                if let Some(&replacement) = replacements.get(&phi) {
                    self.ir[block].phi_merged.remove(phi);
                    self.ir[block].phi_merged.insert(replacement);
                }
            }
        }
        for i in 0..self.ir[block].instructions.len() {
            let instruction = self.ir[block].instruction_at(i)?;
            let assignment = self.ir[instruction].as_assignment();
            let declares_local = assignment.is_some_and(|assignment| assignment.local_assignments.is_some());
            if declares_local || !replacements.is_empty() {
                self.rename_instruction(instruction, declares_local, replacements)?;
            }
        }
        Ok(())
    }

    fn rename_instruction(
        &mut self,
        instruction: InstructionRef,
        declares_local: bool,
        replacements: &mut Replacements,
    ) -> Result<()> {
        let mut new_definition = None;
        let mut changed = true;
        while changed {
            changed = false;
            self.uses_set.clear();
            instruction.get_used_registers(self.ir, &mut self.uses_set);
            for used in self.uses_set.iter() {
                if let Some(&value) = replacements.get(&used).filter(|&&value| Some(value) != new_definition) {
                    instruction.rename_uses(self.ir, used, value);
                    changed = true;
                }
            }
            self.defines_set.clear();
            instruction.get_defined_registers(self.ir, &mut self.defines_set);
            for def in self.defines_set.iter() {
                if declares_local && new_definition.is_none() {
                    let new_name = Identifier::renamed_register(def.reg_num(), self.counter)?;
                    self.counter += 1;
                    instruction.rename_defines(self.ir, def, new_name);
                    Rc::make_mut(replacements).insert(def, new_name);
                    new_definition = Some(new_name);
                    changed = true;
                } else if let Some(&replacement) = replacements.get(&def) {
                    instruction.rename_defines(self.ir, def, replacement);
                    changed = true;
                }
            }
        }
        Ok(())
    }
}
