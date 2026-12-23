use crate::luadec_core::analyzers::DominanceAnalyzer;
use crate::luadec_core::ir::{BlockRef, FunctionRef, Identifier, IdentifierSet, InstructionRef, Ir};
use crate::luadec_core::{Exception, FunctionContext, NetDictionary, Result, MAX_DEPTH};
use std::collections::HashSet;

/// Marks the first assignment of each local variable as its declaration. If several branches declare the same variable,
/// a declaration without a value is added before them.
pub fn run(ir: &mut Ir, context: &mut FunctionContext, function: FunctionRef) -> Result<bool> {
    let dominance = context.dominance(ir)?;
    if ir[function].parameter_count < 0 {
        return Err(Exception::capacity());
    }
    let parameters = (0..ir[function].parameter_count).map(|i| Identifier::register(i as u32));
    let declared = parameters.collect::<Result<_>>()?;
    let begin_block = ir[function].begin_block;
    let mut detection = Detection {
        ir,
        function,
        dominance: &dominance,
        declared,
        defines_set: IdentifierSet::with_capacity(2),
        changed: false,
    };
    detection.visit(begin_block, 0)?;
    Ok(detection.changed)
}

/// The declarations of each variable
type Declarations = NetDictionary<Identifier, Vec<InstructionRef>>;

struct Detection<'i, 'a> {
    ir: &'i mut Ir<'a>,
    function: FunctionRef,
    dominance: &'i DominanceAnalyzer,
    /// The variables declared in this block or those above it. (The C# copies this set for each block.)
    declared: HashSet<Identifier>,
    defines_set: IdentifierSet,
    changed: bool,
}

impl Detection<'_, '_> {
    /// Returns the declarations in a block and below it.
    fn visit(&mut self, b: BlockRef, depth: u32) -> Result<Declarations> {
        if depth > MAX_DEPTH {
            return Err(Exception::too_deep());
        }
        let mut declarations = Declarations::new();
        let mut new_declared = Vec::new();
        for &instruction in &self.ir[b].instructions {
            let Some(assignment) = self.ir[instruction].as_assignment() else { continue };
            self.defines_set.clear();
            instruction.get_defined_registers(self.ir, &mut self.defines_set);
            for def in self.defines_set.iter() {
                if self.declared.insert(def) {
                    new_declared.push(def);
                    assignment.is_local_declaration.set(true);
                    declarations.add(def, vec![instruction])?;
                }
            }
        }

        // Visit the blocks below in the dominator tree and collect their declarations
        let mut inherited = Declarations::new();
        let mut phi_induced = HashSet::new();
        for successor in self.dominance.successor_blocks(self.ir, self.function, b)? {
            // The variables of a loop are declared before the loop itself. They are out of scope after it.
            let block = &self.ir[b];
            let killed_locals = block.killed_locals;
            let kills_locals = block.is_loop_head && block.loop_follow == Some(successor) && killed_locals.count() > 0;
            let mut killed = Vec::new();
            if kills_locals {
                for register in killed_locals.begin()..killed_locals.end() {
                    let register = Identifier::register(register as u32)?;
                    if self.declared.remove(&register) {
                        killed.push(register);
                    }
                }
            }
            let child = self.visit(successor, depth + 1)?;
            self.declared.extend(killed);

            for (identifier, mut assignments) in child.into_entries() {
                if kills_locals && killed_locals.contains(identifier.reg_num() as i32) {
                    continue;
                }
                match inherited.get_mut(identifier) {
                    // The order doesn't matter, so append the shorter list
                    Some(own) => {
                        if own.len() < assignments.len() {
                            std::mem::swap(own, &mut assignments);
                        }
                        own.append(&mut assignments);
                    }
                    None => inherited.set(identifier, assignments),
                }
            }
            phi_induced.extend(self.ir[successor].phi_merged.iter());
        }

        for (identifier, assignments) in inherited.into_entries() {
            if assignments.len() > 1 && phi_induced.contains(&identifier) {
                let left = self.ir.identifier_reference(identifier);
                let assignment = self.ir.assignment(vec![left], None);
                let assignment = self.ir.add_instruction(assignment);
                for (declaration, is_declaration) in
                    assignments.into_iter().map(|declaration| (declaration, false)).chain([(assignment, true)])
                {
                    if let Some(assignment) = self.ir[declaration].as_assignment() {
                        assignment.is_local_declaration.set(is_declaration);
                    }
                }
                let index = self.ir[b].instructions.len().checked_sub(1).ok_or_else(Exception::list_insert)?;
                self.ir[b].instructions.insert(index, assignment);
                declarations.add(identifier, vec![assignment])?;
                self.changed = true;
            } else {
                declarations.add(identifier, assignments)?;
            }
        }
        for def in new_declared {
            self.declared.remove(&def);
        }
        Ok(declarations)
    }
}
