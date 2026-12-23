use crate::luadec_core::ir::{ExpressionKind, FunctionRef, InstructionKind, Ir, UnaryOp, UnaryOpType};
use crate::luadec_core::{Exception, FunctionContext, Result};

/// Lua's conditional jumps mostly skip an unconditional one:
/// ```text
/// if REGA == b then goto Label_1
/// goto Label_2
/// Label_1:
/// ```
/// This makes a single jump of it, `if REGA ~= b then goto Label_2`, which gives a much simpler control flow graph.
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
            let [second, label, after @ ..] = after else { continue };
            let InstructionKind::ConditionalJumpLabel(jump) = ir[*first].kind else { continue };
            let InstructionKind::JumpLabel(destination) = ir[*second].kind else { continue };
            if jump.destination != *label {
                continue;
            }

            match ir[jump.condition].kind {
                ExpressionKind::BinOp(ref mut op) => op.negate_condition()?,
                ExpressionKind::UnaryOp(UnaryOp { operation: UnaryOpType::Not, .. })
                | ExpressionKind::IdentifierReference { .. } => {}
                _ => return Err(Exception::new("Recognized jump pattern does not use a binary op conditional")),
            }
            first.absorb(ir, *second);
            if let InstructionKind::ConditionalJumpLabel(jump) = &mut ir[*first].kind {
                jump.destination = destination;
            }
            let Some(old_label) = ir[*label].as_label_mut() else { continue };
            old_label.usage_count -= 1;
            // The jump is gone, and the label as well if nothing else jumps there
            rest = if old_label.usage_count <= 0 { after } else { &rest[1..] };
            changed = true;
        }
        ir[block].instructions = kept;
    }
    Ok(changed)
}
