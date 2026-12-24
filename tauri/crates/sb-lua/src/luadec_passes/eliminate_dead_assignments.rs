use crate::luadec_core::ir::{FunctionRef, Identifier, IdentifierSet, InstructionRef, Ir};
use crate::luadec_core::{Exception, FunctionContext, Result};
use std::collections::{HashMap, HashSet};

/// The uses of an identifier, where all uses in one instruction or phi function count as one
#[derive(Default)]
struct Uses {
    count: usize,
    is_used_by_instruction: bool,
    phis: Vec<InstructionRef>,
}

/// Removes phi functions whose result isn't used, or only by each other. (The C# can remove other assignments as well,
/// but isn't asked to anywhere. It goes through the whole function again for each phi function that leaves another one
/// unused. This only looks at the ones that a removed phi function used.)
pub fn run(ir: &mut Ir, _: &mut FunctionContext, function: FunctionRef) -> Result<bool> {
    // Only the count of parameters in a damaged Havok Script file can be negative
    if i64::from(ir[function].parameter_count) + (ir[function].ssa_variables.len() as i64) < 0 {
        return Err(Exception::capacity());
    }
    // The C# traverses the graph here, and fails if there are blocks that can't be reached
    let blocks = function.postorder_traversal(ir, true, true)?;
    let blocks: Vec<_> = blocks.into_iter().collect::<Option<_>>().ok_or_else(Exception::null_reference)?;

    let mut uses: HashMap<Identifier, Uses> = HashMap::new();
    let mut definitions = HashMap::new();
    let mut work = Vec::new();
    let mut uses_set = IdentifierSet::with_capacity(10);
    for &block in &blocks {
        for &phi in ir[block].phi_functions.values() {
            uses_set.clear();
            phi.get_used_registers(ir, &mut uses_set);
            for used in uses_set.iter() {
                let uses = uses.entry(used).or_default();
                uses.count += 1;
                uses.phis.push(phi);
            }
            if let Some(function) = ir[phi].as_phi_function() {
                definitions.insert(function.left, phi);
                work.push(phi);
            }
        }
        for &instruction in &ir[block].instructions {
            uses_set.clear();
            instruction.get_used_registers(ir, &mut uses_set);
            for used in uses_set.iter() {
                let uses = uses.entry(used).or_default();
                uses.count += 1;
                uses.is_used_by_instruction = true;
            }
        }
    }

    let mut removed = HashSet::new();
    let result = |ir: &Ir, phi: InstructionRef| ir[phi].as_phi_function().map_or(Identifier::NULL, |phi| phi.left);
    while let Some(phi) = work.pop() {
        if removed.contains(&phi) {
            continue;
        }
        // The phi function that uses the result of this one, if nothing else does
        let single_use = |uses: &HashMap<_, Uses>, phi| {
            let uses = uses.get(&result(ir, phi)).filter(|uses| uses.count == 1 && !uses.is_used_by_instruction)?;
            uses.phis.iter().copied().find(|user| !removed.contains(user))
        };
        let mut to_remove = Vec::new();
        if uses.get(&result(ir, phi)).is_none_or(|uses| uses.count == 0) {
            to_remove.push(phi);
        } else if let Some(user) = single_use(&uses, phi).filter(|&user| single_use(&uses, user) == Some(phi)) {
            // The two only use each other
            to_remove.extend([phi, user]);
        }
        for phi in to_remove {
            if !removed.insert(phi) {
                continue;
            }
            uses_set.clear();
            phi.get_used_registers(ir, &mut uses_set);
            for used in uses_set.iter() {
                if let Some(uses) = uses.get_mut(&used) {
                    uses.count -= 1;
                }
                work.extend(definitions.get(&used));
            }
        }
    }

    for &block in &blocks {
        let registers: Vec<_> = ir[block]
            .phi_functions
            .values()
            .filter(|phi| removed.contains(phi))
            .map(|&phi| result(ir, phi).reg_num())
            .collect();
        for register in registers {
            ir[block].phi_functions.remove(register);
        }
    }
    Ok(!removed.is_empty())
}
