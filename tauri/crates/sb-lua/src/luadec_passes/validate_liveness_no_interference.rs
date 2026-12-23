use crate::luadec_core::ir::{FunctionRef, IdentifierSet, Ir};
use crate::luadec_core::{Exception, FunctionContext, Result};

/// Two names of a register that are in use at the same time give one warning each. There can't be this many in a
/// function that isn't damaged.
const MAX_WARNINGS: usize = 1_000_000;

/// Warns if two names of the same register are live at the same time, since dropping their subscripts would mix them up.
pub fn run(ir: &mut Ir, _: &mut FunctionContext, function: FunctionRef) -> Result<bool> {
    let ssa_variables = std::mem::take(&mut ir[function].ssa_variables);
    let liveness = function.compute_global_liveness(ir, &ssa_variables);
    let liveness = liveness?;

    // The C# joins the live ranges of the phi functions here. It doesn't use the result, but fails if a name is missing.
    for &block in ir[function].block_list() {
        for phi in ir[block].phi_functions.values().filter_map(|&phi| ir[phi].as_phi_function()) {
            for &right in phi.right.iter().filter(|right| !right.is_null()) {
                for identifier in [phi.left, right] {
                    if !ssa_variables.contains(identifier) {
                        return Err(Exception::key_not_found(identifier));
                    }
                }
            }
        }
    }
    ir[function].ssa_variables = ssa_variables;

    let mut warnings = Vec::new();
    let mut defines_set = IdentifierSet::with_capacity(2);
    let mut uses_set = IdentifierSet::with_capacity(10);
    let function_id = ir[function].function_id;
    for (&block, live_out) in ir[function].block_list().iter().zip(&liveness.live_out) {
        let mut live_now = live_out.clone();
        for &instruction in ir[block].instructions.iter().rev() {
            defines_set.clear();
            instruction.get_defined_registers(ir, &mut defines_set);
            for def in defines_set.iter() {
                for live in live_now.iter() {
                    if live != def && live.reg_num() == def.reg_num() {
                        warnings.push(format!(
                            "-- Warning: SSA live range interference detected in function {function_id} ({live} overlaps \
                             with {def}). Results are probably wrong."
                        ));
                    }
                }
                live_now.remove(def);
            }
            if warnings.len() > MAX_WARNINGS {
                return Err(Exception::stopped("There are too many warnings."));
            }
            uses_set.clear();
            instruction.get_used_registers(ir, &mut uses_set);
            live_now.union_with(uses_set.iter());
        }
    }
    ir[function].warnings.append(&mut warnings);
    Ok(false)
}
