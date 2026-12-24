use crate::luadec_core::ir::{FunctionRef, Identifier, Ir};
use crate::luadec_core::{FunctionContext, Result};
use std::collections::hash_map::Entry;

/// Names the parameters and local variables, by the debug information if there is any.
pub fn run(ir: &mut Ir, _: &mut FunctionContext, function: FunctionRef) -> Result<bool> {
    let mut names = std::mem::take(&mut ir[function].identifier_names);
    let f = &ir[function];
    let id = f.function_id;
    for i in 0..f.parameter_count {
        let local = f.argument_names.as_ref().and_then(|names| names.get(i as usize));
        let name = local.and_then(|local| local.name.clone());
        names.insert(Identifier::register(i as u32)?, name.unwrap_or_else(|| format!("f{id}_arg{i}")));
    }

    let mut local_counter = 0;
    for &block in f.block_list() {
        for assignment in ir[block].instructions.iter().filter_map(|&instruction| ir[instruction].as_assignment()) {
            for (i, left) in assignment.left_list.iter().enumerate() {
                let Some(register) = left.as_register(ir) else { continue };
                let Entry::Vacant(entry) = names.entry(register) else { continue };
                let local = assignment.local_assignments.as_ref().and_then(|locals| locals.get(i));
                entry.insert(local.and_then(|local| local.name.clone()).unwrap_or_else(|| {
                    local_counter += 1;
                    format!("f{id}_local{}", local_counter - 1)
                }));
            }
        }
    }
    ir[function].identifier_names = names;
    Ok(false)
}
