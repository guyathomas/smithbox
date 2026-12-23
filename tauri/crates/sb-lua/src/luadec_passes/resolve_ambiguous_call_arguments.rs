use crate::luadec_core::ir::{ExpressionKind, FunctionRef, InstructionKind, Ir};
use crate::luadec_core::{Exception, FunctionContext, Result};

/// Fills in the arguments and return values that the bytecode doesn't count, because the last one is a call that may
/// return any number of values.
pub fn run(ir: &mut Ir, _: &mut FunctionContext, function: FunctionRef) -> Result<bool> {
    let mut changed = false;
    for b in 0..ir[function].block_list().len() {
        let block = ir[function].block_at(b)?;
        // The register with the values of the last call that returned an unknown number
        let mut last_ambiguous_return = None;
        for i in 0..ir[block].instructions.len() {
            let instruction = ir[block].instruction_at(i)?;
            let (expression, is_return) = match &ir[instruction].kind {
                InstructionKind::Assignment(assignment) => (assignment.right, false),
                InstructionKind::Return(ret) => match ret.return_expressions[..] {
                    [expression] => (Some(expression), true),
                    _ => (None, true),
                },
                _ => (None, false),
            };
            let call = expression.and_then(|expression| match &ir[expression].kind {
                ExpressionKind::FunctionCall(call) if call.has_ambiguous_argument_count => {
                    Some((expression, call.begin_arg))
                }
                _ => None,
            });
            if let Some((expression, begin_arg)) = call {
                let last: u32 = last_ambiguous_return.take().ok_or_else(|| {
                    Exception::new(if is_return {
                        "Error: Ambiguous argument function tail call without preceding ambiguous return function call"
                    } else {
                        "Error: Ambiguous argument function call without preceding ambiguous return function call"
                    })
                })?;
                for register in begin_arg..=last {
                    let register = ir[function].get_register(register)?;
                    let register = ir.identifier_reference(register);
                    if let ExpressionKind::FunctionCall(call) = &mut ir[expression].kind {
                        call.args.push(register);
                    }
                    changed = true;
                }
            } else if let Some(begin) =
                ir[instruction].as_return().filter(|ret| ret.is_ambiguous_return_count).map(|ret| ret.begin_ret)
            {
                let last = last_ambiguous_return.ok_or_else(|| {
                    Exception::new("Error: Ambiguous return without preceding ambiguous return function call")
                })?;
                for register in begin..=last {
                    let register = ir[function].get_register(register)?;
                    let register = ir.identifier_reference(register);
                    if let InstructionKind::Return(ret) = &mut ir[instruction].kind {
                        ret.return_expressions.push(register);
                    }
                    changed = true;
                }
            }

            if let Some((assignment, left)) = ir[instruction].as_single_assignment() {
                let returns_any = assignment.right.is_some_and(
                    |right| matches!(&ir[right].kind, ExpressionKind::FunctionCall(c) if c.has_ambiguous_return_count),
                );
                if let (true, Some(identifier)) = (returns_any, left.as_identifier(ir)) {
                    last_ambiguous_return = Some(identifier.reg_num());
                }
            }
        }
    }
    Ok(changed)
}
