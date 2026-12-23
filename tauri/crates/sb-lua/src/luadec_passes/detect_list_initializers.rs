use crate::luadec_core::ir::{
    ExpressionKind, ExpressionRef, FunctionRef, Identifier, InstructionKind, InstructionRef, Ir,
};
use crate::luadec_core::{Exception, FunctionContext, Interval, Result};

/// What an instruction after a table constructor adds to the table
enum Elements {
    Element { key: ExpressionRef, value: ExpressionRef },
    Range { indices: Interval, values: Vec<ExpressionRef> },
}

/// Moves the assignments to elements that follow a table constructor into it.
pub fn run(ir: &mut Ir, _: &mut FunctionContext, function: FunctionRef) -> Result<bool> {
    let mut changed = false;
    for b in 0..ir[function].block_list().len() {
        let block = ir[function].block_at(b)?;
        let instructions = std::mem::take(&mut ir[block].instructions);
        let mut kept = Vec::with_capacity(instructions.len());
        let mut instructions = instructions.into_iter().peekable();
        while let Some(instruction) = instructions.next() {
            kept.push(instruction);
            let Some((table, list)) = as_table_constructor(ir, instruction) else { continue };
            while let Some(&next) = instructions.peek() {
                match as_elements(ir, next, table)? {
                    Some(Elements::Element { key, value }) => {
                        ir.add_table_element(list, key, value)?;
                        let locals = ir[next].as_assignment().and_then(|a| a.local_assignments.clone());
                        if let (Some(locals), Some(assignment)) = (locals, ir[instruction].as_assignment_mut()) {
                            assignment.local_assignments = Some(locals);
                        }
                    }
                    Some(Elements::Range { indices, values }) => ir.add_list_range(list, indices, &values)?,
                    None => break,
                }
                instruction.absorb(ir, next);
                instructions.next();
                changed = true;
            }
        }
        ir[block].instructions = kept;
    }
    Ok(changed)
}

fn as_table_constructor(ir: &Ir, instruction: InstructionRef) -> Option<(Identifier, ExpressionRef)> {
    let (assignment, left) = ir[instruction].as_single_assignment()?;
    let right = assignment.right?;
    matches!(ir[right].kind, ExpressionKind::InitializerList(_)).then_some((left.as_identifier(ir)?, right))
}

fn as_elements(ir: &Ir, instruction: InstructionRef, list: Identifier) -> Result<Option<Elements>> {
    if let InstructionKind::ListRangeAssignment(range) = &ir[instruction].kind {
        let is_same = range.table.as_identifier(ir) == Some(list);
        return Ok(is_same.then(|| Elements::Range { indices: range.indices, values: range.values.clone() }));
    }
    let Some((assignment, left)) = ir[instruction].as_single_assignment() else { return Ok(None) };
    let ExpressionKind::TableAccess { table, table_index, .. } = ir[left].kind else { return Ok(None) };
    if table.as_identifier(ir) != Some(list) {
        return Ok(None);
    }
    let value = assignment.right.ok_or_else(|| Exception::new("Expected assignment"))?;
    Ok(Some(Elements::Element { key: table_index, value }))
}
