use super::LoopType;
use crate::luadec_core::ir::{BlockRef, IdentifierSet, InstructionKind, InstructionRef, Ir};
use crate::luadec_core::{Exception, Interval, NetDictionary, Result};

/// A block of instructions in which control flow only enters at the beginning and leaves at the end.
#[derive(Debug)]
pub struct BasicBlock {
    pub block_id: i32,
    predecessors: Vec<BlockRef>,
    successors: Vec<BlockRef>,
    pub instructions: Vec<InstructionRef>,
    /// The phi functions by register number
    pub phi_functions: NetDictionary<u32, InstructionRef>,
    pub phi_merged: IdentifierSet,
    /// The registers of local variables that are free for temporaries again after this block
    pub killed_locals: Interval,
    /// The position in the function's block list
    pub block_index: usize,
    /// The true edge can't be reached and was only added when the graph was built.
    pub unreachable_successor: bool,
    pub reverse_postorder_number: i32,
    pub is_loop_head: bool,
    pub is_loop_latch: bool,
    pub loop_follow: Option<BlockRef>,
    pub loop_latches: Vec<BlockRef>,
    pub loop_type: LoopType,
    pub follow: Option<BlockRef>,
    pub is_infinite_loop: bool,
    /// The block was empty in the bytecode, and any jumps in it were made up by the decompiler.
    pub is_empty_if: bool,
    /// Both the true and the false branch lead to a return.
    pub if_orphaned: bool,
    is_code_generated: bool,
}

impl BasicBlock {
    pub(in crate::luadec_core) fn new(block_id: i32) -> Self {
        Self {
            block_id,
            predecessors: Vec::new(),
            successors: Vec::new(),
            instructions: Vec::new(),
            phi_functions: NetDictionary::new(),
            phi_merged: IdentifierSet::new(),
            killed_locals: Interval::default(),
            block_index: 0,
            unreachable_successor: false,
            reverse_postorder_number: 0,
            is_loop_head: false,
            is_loop_latch: false,
            loop_follow: None,
            loop_latches: Vec::new(),
            loop_type: LoopType::None,
            follow: None,
            is_infinite_loop: false,
            is_empty_if: false,
            if_orphaned: false,
            is_code_generated: false,
        }
    }

    pub fn predecessors(&self) -> &[BlockRef] {
        &self.predecessors
    }

    pub fn successors(&self) -> &[BlockRef] {
        &self.successors
    }

    pub fn name(&self) -> String {
        format!("basicblock_{}", self.block_id)
    }

    pub fn has_instructions(&self) -> bool {
        !self.instructions.is_empty()
    }

    /// The first instruction. The C# throws if there is none.
    pub fn first(&self) -> Result<InstructionRef> {
        self.instructions.first().copied().ok_or_else(Exception::no_elements)
    }

    /// The last instruction. The C# throws if there is none.
    pub fn last(&self) -> Result<InstructionRef> {
        self.instructions.last().copied().ok_or_else(Exception::list_index)
    }

    pub fn set_last(&mut self, instruction: InstructionRef) -> Result<()> {
        *self.instructions.last_mut().ok_or_else(Exception::list_index)? = instruction;
        Ok(())
    }

    pub fn instruction_at(&self, index: usize) -> Result<InstructionRef> {
        self.instructions.get(index).copied().ok_or_else(Exception::list_index)
    }

    /// The instruction `from_end` places before the end, 1 being the last (`Instructions[^n]`)
    pub fn instruction_from_end(&self, from_end: usize) -> Result<InstructionRef> {
        self.instruction_at(self.instructions.len().checked_sub(from_end).ok_or_else(Exception::list_index)?)
    }

    pub fn successor_at(&self, index: usize) -> Result<BlockRef> {
        self.successors.get(index).copied().ok_or_else(Exception::list_index)
    }

    pub fn predecessor_at(&self, index: usize) -> Result<BlockRef> {
        self.predecessors.get(index).copied().ok_or_else(Exception::list_index)
    }

    /// The successor when the condition is true
    pub fn edge_true(&self) -> Result<BlockRef> {
        self.successor_at(0)
    }

    /// The successor when the condition is false
    pub fn edge_false(&self) -> Result<BlockRef> {
        self.successor_at(1)
    }

    /// Marks that the block's instructions are in the syntax tree. Warns if they already were.
    pub fn mark_code_generated(&mut self, function_id: i32) -> Option<String> {
        let name = self.name();
        std::mem::replace(&mut self.is_code_generated, true)
            .then(|| format!("-- Warning: Function {function_id} using already code-generated block {name}"))
    }

    pub fn is_code_generated(&self) -> bool {
        self.is_code_generated
    }

    fn insert_predecessor(&mut self, index: usize, predecessor: BlockRef) {
        self.predecessors.insert(index, predecessor);
    }

    fn remove_predecessor(&mut self, predecessor: BlockRef) {
        if let Some(index) = self.predecessors.iter().position(|&block| block == predecessor) {
            self.predecessors.remove(index);
        }
    }
}

impl BlockRef {
    /// The block ends with a conditional jump to one of two successors.
    pub fn is_conditional_jump(self, ir: &Ir) -> Result<bool> {
        let block = &ir[self];
        Ok(block.successors.len() == 2 && ir[block.last()?].as_conditional_jump().is_some())
    }

    /// The block ends with an unconditional jump.
    pub fn is_unconditional_jump(self, ir: &Ir) -> Result<bool> {
        let block = &ir[self];
        Ok(block.successors.len() == 1 && ir[block.last()?].as_jump().is_some())
    }

    /// The block returns from the function.
    pub fn is_return(self, ir: &Ir) -> Result<bool> {
        let block = &ir[self];
        Ok(block.successors.len() == 1 && ir[block.last()?].as_return().is_some())
    }

    /// The block continues with its successor without saying so.
    pub fn is_fallthrough(self, ir: &Ir) -> Result<bool> {
        Ok(ir[self].successors.len() == 1 && !ir[ir[self].last()?].is_jump() && !self.is_return(ir)?)
    }

    pub fn add_instruction(self, ir: &mut Ir, instruction: InstructionRef) {
        ir[instruction].original_block = ir[self].block_id;
        ir[self].instructions.push(instruction);
    }

    pub fn insert_instruction(self, ir: &mut Ir, index: usize, instruction: InstructionRef) -> Result<()> {
        ir[instruction].original_block = ir[self].block_id;
        if index > ir[self].instructions.len() {
            return Err(Exception::list_insert());
        }
        ir[self].instructions.insert(index, instruction);
        Ok(())
    }

    /// Moves the instructions of another block to the end of this one.
    pub fn absorb_instructions(self, ir: &mut Ir, block: BlockRef, change_original: bool) {
        let mut instructions = std::mem::take(&mut ir[block].instructions);
        if change_original {
            let (from, to) = (ir[block].block_id, ir[self].block_id);
            for &instruction in &instructions {
                if ir[instruction].original_block == from {
                    ir[instruction].original_block = to;
                }
            }
        }
        ir[self].instructions.append(&mut instructions);
    }

    /// Adds this block to the predecessors of a successor, which are kept in the order of their indices. (The C# sorts
    /// them again each time.)
    fn add_to_predecessors(self, ir: &mut Ir, successor: BlockRef) {
        let index = ir[self].block_index;
        let predecessors = &ir[successor].predecessors;
        let position = match predecessors.last() {
            Some(&last) if ir[last].block_index > index => {
                predecessors.partition_point(|&predecessor| ir[predecessor].block_index <= index)
            }
            _ => predecessors.len(),
        };
        ir[successor].insert_predecessor(position, self);
    }

    pub fn add_successor(self, ir: &mut Ir, successor: BlockRef) {
        ir[self].successors.push(successor);
        self.add_to_predecessors(ir, successor);
    }

    pub fn insert_successor(self, ir: &mut Ir, index: usize, successor: BlockRef) -> Result<()> {
        if index > ir[self].successors.len() {
            return Err(Exception::list_insert());
        }
        ir[self].successors.insert(index, successor);
        self.add_to_predecessors(ir, successor);
        Ok(())
    }

    /// Replaces a successor with another one.
    pub fn change_successor(self, ir: &mut Ir, index: usize, successor: BlockRef) -> Result<()> {
        let Some(slot) = ir[self].successors.get_mut(index) else {
            return Err(Exception::new("Successor out of range"));
        };
        let old = std::mem::replace(slot, successor);
        ir[old].remove_predecessor(self);
        self.add_to_predecessors(ir, successor);
        Ok(())
    }

    /// Takes over all successors of another block.
    pub fn steal_successors(self, ir: &mut Ir, block: BlockRef) -> Result<()> {
        let successors = ir[block].successors.clone();
        for &successor in &successors {
            ir[self].successors.push(successor);
            ir[successor].remove_predecessor(block);
            self.add_to_predecessors(ir, successor);
            // The C# validates the edges of the successor here and those of this block at the end. Both lists always
            // change together, so that only finds something in a block that is its own successor.
            if successor == block {
                if let Some(&bad) = successors.iter().find(|&&s| !ir[s].predecessors.contains(&block)) {
                    let (name, bad) = (ir[block].name(), ir[bad].name());
                    return Err(Exception::new(format!(
                        "{name} successor {bad} does not contain {name} as predecessor"
                    )));
                }
            }
        }
        ir[block].successors.clear();
        Ok(())
    }

    pub fn clear_successors(self, ir: &mut Ir) {
        for successor in std::mem::take(&mut ir[self].successors) {
            ir[successor].remove_predecessor(self);
        }
    }

    /// Follows blocks that only jump on, up to where they end.
    pub fn peephole_successor(self, ir: &Ir) -> Result<BlockRef> {
        let mut block = self;
        let mut steps = 0;
        while let ([successor], [instruction]) = (&ir[block].successors[..], &ir[block].instructions[..]) {
            if !matches!(ir[*instruction].kind, InstructionKind::Jump(_)) {
                break;
            }
            block = *successor;
            steps += 1;
            if steps > ir.block_count() {
                return Err(Exception::stopped("A jump leads back to itself."));
            }
        }
        Ok(block)
    }

    /// The name with what is known about the loop or condition that starts here
    pub fn to_string_with_loop(self, ir: &Ir) -> String {
        let block = &ir[self];
        let mut ret = format!("{}:", block.name());
        if block.is_loop_head {
            ret += " (Loop head";
            ret += match block.loop_type {
                LoopType::None => "",
                LoopType::Pretested => ": pretested",
                LoopType::Posttested => ": posttested",
                LoopType::Endless => ": endless",
            };
            if !block.loop_latches.is_empty() {
                ret += " Latch: ";
                for &latch in &block.loop_latches {
                    ret += &format!("{}, ", ir[latch].name());
                }
            }
            if let Some(follow) = block.loop_follow {
                ret += &format!(" LoopFollow: {}", ir[follow].name());
            }
            if let Some(follow) = block.follow {
                ret += &format!(" IfFollow: {}", ir[follow].name());
            }
            ret += ")";
        } else if let Some(follow) = block.follow {
            ret += &format!("(IfFollow: {})", ir[follow].name());
        }
        ret
    }
}
