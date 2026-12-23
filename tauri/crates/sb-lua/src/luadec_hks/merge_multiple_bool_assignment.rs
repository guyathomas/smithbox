use crate::luadec_core::ir::{ConstantType, ExpressionKind, ExpressionRef, FunctionRef, InstructionRef, Ir};
use crate::luadec_core::{Exception, FunctionContext, Result};

/// `local a, b, c = false` is compiled to a LOADBOOL and a LOADNIL, as if a LOADNIL after a LOADBOOL set its registers to
/// the same boolean. This makes one assignment of them.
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
            // The C# doesn't look at the last two instructions
            let [second, after @ ..] = after else { continue };
            if after.is_empty()
                || !is_assignment_of(ir, *first, ConstantType::Bool(false))
                || !is_assignment_of(ir, *second, ConstantType::Nil)
            {
                continue;
            }
            let Some((left_list, locals)) =
                ir[*second].as_assignment().map(|a| (a.left_list.clone(), a.local_assignments.clone()))
            else {
                continue;
            };
            if let Some(assignment) = ir[*first].as_assignment_mut() {
                assignment.left_list.extend(left_list);
                match &mut assignment.local_assignments {
                    None => assignment.local_assignments = locals,
                    Some(own) => own.extend(
                        locals.ok_or_else(|| Exception::new("Value cannot be null. (Parameter 'collection')"))?,
                    ),
                }
            }
            first.absorb(ir, *second);
            rest = after;
            changed = true;
        }
        ir[block].instructions = kept;
    }
    Ok(changed)
}

fn is_assignment_of(ir: &Ir, instruction: InstructionRef, value: ConstantType) -> bool {
    let Some(assignment) = ir[instruction].as_assignment() else { return false };
    let is_identifier = assignment.left_list.first().is_some_and(|left| left.as_identifier(ir).is_some());
    let is_value =
        |right: ExpressionRef| matches!(&ir[right].kind, ExpressionKind::Constant(c) if c.const_type == value);
    is_identifier && assignment.right.is_some_and(is_value)
}
