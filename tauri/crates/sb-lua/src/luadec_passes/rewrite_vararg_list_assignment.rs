use crate::luadec_core::ir::{ConstantType, ExpressionKind, ExpressionRef, FunctionRef, InstructionRef, Ir};
use crate::luadec_core::{FunctionContext, Result};

/// Recognizes the instructions of `x = {...}` and puts them together.
pub fn run(ir: &mut Ir, _: &mut FunctionContext, function: FunctionRef) -> Result<bool> {
    let mut changed = false;
    for b in 0..ir[function].block_list().len() {
        let block = ir[function].block_at(b)?;
        let instructions = std::mem::take(&mut ir[block].instructions);
        let mut kept = Vec::with_capacity(instructions.len());
        let mut rest = &instructions[..];
        while let [first, after @ ..] = rest {
            kept.push(*first);
            rest = after;
            let [second, third, after @ ..] = after else { continue };
            let Some(list) = as_vararg_list(ir, *first, *second, *third) else { continue };
            let key = ir.constant(ConstantType::Varargs, -1);
            let value = ir.constant(ConstantType::Varargs, -1);
            ir.add_table_element(list, key, value)?;
            let locals = ir[*third].as_assignment().and_then(|assignment| assignment.local_assignments.clone());
            if let Some(assignment) = ir[*first].as_assignment_mut() {
                assignment.local_assignments = locals;
            }
            first.absorb(ir, *second);
            first.absorb(ir, *third);
            rest = after;
            changed = true;
        }
        ir[block].instructions = kept;
    }
    Ok(changed)
}

/// The empty list of the first instruction, if the next two fill it with the varargs
fn as_vararg_list(
    ir: &Ir,
    first: InstructionRef,
    second: InstructionRef,
    third: InstructionRef,
) -> Option<ExpressionRef> {
    let assignment = ir[first].as_assignment()?;
    let list = assignment.right?;
    let vararg_register = |instruction: InstructionRef| {
        ir[instruction].as_assignment().filter(|a| a.is_ambiguous_vararg).map(|a| a.vararg_assignment_reg)
    };
    let is_list = matches!(&ir[list].kind, ExpressionKind::InitializerList(list) if list.expressions.is_empty())
        && assignment.vararg_assignment_reg == vararg_register(second)?.wrapping_sub(1)
        && assignment.vararg_assignment_reg == vararg_register(third)?;
    is_list.then_some(list)
}
