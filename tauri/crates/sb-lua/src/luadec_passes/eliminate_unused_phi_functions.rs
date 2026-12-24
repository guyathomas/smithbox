use crate::luadec_core::ir::{FunctionRef, IdentifierSet, Ir};
use crate::luadec_core::{FunctionContext, Result};
use std::collections::{HashMap, HashSet};

/// Removes the phi functions whose result isn't used by an instruction, directly or through other phi functions.
pub fn run(ir: &mut Ir, _: &mut FunctionContext, function: FunctionRef) -> Result<bool> {
    let mut definitions = HashMap::new();
    let mut used_identifiers = IdentifierSet::new();
    for &block in ir[function].block_list() {
        for &phi in ir[block].phi_functions.values() {
            if let Some(function) = ir[phi].as_phi_function() {
                definitions.insert(function.left, phi);
            }
        }
        for instruction in &ir[block].instructions {
            instruction.get_used_registers(ir, &mut used_identifiers);
        }
    }

    let mut phis_to_keep = HashSet::new();
    let mut work: Vec<_> = used_identifiers.iter().collect();
    while let Some(identifier) = work.pop() {
        let Some(&phi) = definitions.get(&identifier) else { continue };
        if phis_to_keep.insert(phi) {
            if let Some(function) = ir[phi].as_phi_function() {
                work.extend(function.right.iter().copied().filter(|id| !id.is_null()));
            }
        }
    }

    let mut changed = false;
    for b in 0..ir[function].block_list().len() {
        let block = ir[function].block_at(b)?;
        let phis = ir[block].phi_functions.iter();
        let to_remove: Vec<_> =
            phis.filter(|(_, phi)| !phis_to_keep.contains(phi)).map(|(register, _)| register).collect();
        for register in to_remove {
            ir[block].phi_functions.remove(register);
            changed = true;
        }
    }
    Ok(changed)
}
