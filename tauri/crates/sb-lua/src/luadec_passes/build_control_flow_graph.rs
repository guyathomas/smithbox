use crate::luadec_core::ir::{BlockRef, ConstantType, FunctionRef, Instruction, InstructionKind, InstructionRef, Ir};
use crate::luadec_core::{Exception, FunctionContext, NetDictionary, Result};

/// Splits the single block of instructions with jumps to labels into a graph of blocks.
pub fn run(ir: &mut Ir, _: &mut FunctionContext, function: FunctionRef) -> Result<bool> {
    let first_block = ir[function].block_at(0)?;
    let instructions = std::mem::take(&mut ir[first_block].instructions);
    ir[function].clear_blocks();
    let begin_block = function.create_and_add_basic_block(ir);
    let end_block = function.create_basic_block(ir, true);
    ir[function].begin_block = begin_block;
    ir[function].end_block = end_block;

    let mut label_blocks = NetDictionary::new();
    let add_label = |ir: &Ir, label_blocks: &mut NetDictionary<_, _>, label: InstructionRef, block: BlockRef| {
        if label_blocks.try_add(label, block) {
            Ok(())
        } else {
            Err(Exception::duplicate_key(label_name(ir, label)))
        }
    };

    // First pass: build the blocks, with labels and jumps as their bounds
    let mut cull_next_return = false;
    let mut current = begin_block;
    let mut rest = &instructions[..];
    while let [instruction, after @ ..] = rest {
        rest = after;
        let next_label = after.first().copied().filter(|&next| matches!(ir[next].kind, InstructionKind::Label(_)));
        match ir[*instruction].kind {
            InstructionKind::JumpLabel(_) => {
                current.add_instruction(ir, *instruction);
                current = function.create_and_add_basic_block(ir);
                if let Some(label) = next_label {
                    add_label(ir, &mut label_blocks, label, current)?;
                    rest = &rest[1..];
                }
            }
            // A conditional jump has the following block as a successor
            InstructionKind::ConditionalJumpLabel(jump) => {
                current.add_instruction(ir, *instruction);
                ir[current].killed_locals = jump.killed_locals;
                let new_block = function.create_and_add_basic_block(ir);
                current.add_successor(ir, new_block);
                current = new_block;
                if let Some(label) = next_label {
                    if label == jump.destination {
                        // An empty if statement. A dummy block keeps the true and the else block apart.
                        let new_block = function.create_and_add_basic_block(ir);
                        let jump = ir.add_instruction(InstructionKind::JumpLabel(label));
                        current.add_instruction(ir, jump);
                        ir[current].is_empty_if = true;
                        current = new_block;
                    }
                    add_label(ir, &mut label_blocks, label, current)?;
                    rest = &rest[1..];
                }
            }
            InstructionKind::Return(ref ret) => {
                if std::mem::take(&mut cull_next_return) {
                    continue;
                }
                // The compiler always generates another return after a tail call
                cull_next_return = ret.is_tail_return;
                current.add_instruction(ir, *instruction);
            }
            // Other labels just start a new block
            InstructionKind::Label(_) => {
                let new_block = function.create_and_add_basic_block(ir);
                current.add_successor(ir, new_block);
                current = new_block;
                add_label(ir, &mut label_blocks, *instruction, current)?;
            }
            _ => current.add_instruction(ir, *instruction),
        }
    }

    // Second pass: connect the jumps to their blocks
    for b in 0..ir[function].block_list().len() {
        let block = ir[function].block_at(b)?;
        let Some(&last) = ir[block].instructions.last() else { continue };
        let (label, condition, post_taken_assignment) = match ir[last].kind {
            InstructionKind::JumpLabel(label) => (label, None, None),
            InstructionKind::ConditionalJumpLabel(jump) => {
                (jump.destination, Some(jump.condition), jump.post_taken_assignment)
            }
            _ => continue,
        };
        let destination = label_blocks.get(label).copied();
        let destination = destination.ok_or_else(|| Exception::key_not_found(label_name(ir, label)))?;
        block.add_successor(ir, destination);
        let jump = match condition {
            None => InstructionKind::Jump(destination),
            Some(condition) => InstructionKind::ConditionalJump { condition, destination },
        };
        let original_block = ir[block].block_id;
        replace_jump(ir, block, last, jump, original_block)?;

        // An assignment that runs after the jump was taken goes to the destination
        if let Some(assignment) = post_taken_assignment {
            destination.insert_instruction(ir, 0, assignment)?;
            if let Some(assignment) = ir[assignment].as_assignment_mut() {
                assignment.propagate_always = true;
            }
            ir[function].has_shared_expressions = true;
        }
    }

    // Third pass: try to make an "if false" of blocks that can't be reached
    for b in 1..ir[function].block_list().len() {
        let block = ir[function].block_at(b)?;
        let previous = ir[function].block_at(b - 1)?;
        if !ir[block].predecessors().is_empty() || ir[previous].successors().len() != 1 {
            continue;
        }
        let last = ir[previous].last()?;
        if let Some(destination) = ir[last].as_jump() {
            previous.insert_successor(ir, 0, block)?;
            let condition = ir.constant(ConstantType::Bool(false), -1);
            let original_block = ir[last].original_block;
            let jump = InstructionKind::ConditionalJump { condition, destination };
            replace_jump(ir, previous, last, jump, original_block)?;
            ir[previous].unreachable_successor = true;
        }
    }

    // Fourth pass: remove the others. That may leave blocks after them without predecessors.
    let mut unreachable = std::collections::HashSet::new();
    for b in 1..ir[function].block_list().len() {
        let block = ir[function].block_at(b)?;
        if ir[block].predecessors().is_empty() {
            block.clear_successors(ir);
            unreachable.insert(block);
        }
    }
    function.remove_all_blocks(ir, |block| unreachable.contains(&block));

    // Blocks without a successor return
    for b in 0..ir[function].block_list().len() {
        let block = ir[function].block_at(b)?;
        if ir[block].successors().is_empty() {
            block.add_successor(ir, end_block);
        }
    }
    function.add_basic_block(ir, end_block);
    Ok(true)
}

fn label_name(ir: &Ir, label: InstructionRef) -> String {
    match &ir[label].kind {
        InstructionKind::Label(label) => label.to_string(),
        _ => String::new(),
    }
}

/// Replaces the jump at the end of a block with another one that stands for the same bytecode.
fn replace_jump<'a>(
    ir: &mut Ir<'a>,
    block: BlockRef,
    old: InstructionRef,
    jump: InstructionKind<'a>,
    original_block: i32,
) -> Result<()> {
    let old = &ir[old];
    let jump = Instruction {
        defined_registers: old.defined_registers,
        inlined_registers: old.inlined_registers,
        instruction_indices: old.instruction_indices,
        original_block,
        ..jump.into()
    };
    let jump = ir.add_instruction(jump);
    ir[block].set_last(jump)
}
