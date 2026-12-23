use super::{BlockRef, FunctionRef, Identifier, IdentifierSet, InstructionRef, Ir};
use crate::luadec_core::cfg::BasicBlock;
use crate::luadec_core::{lua_file, Exception, NetDictionary, Result};
use std::collections::HashMap;

/// A Lua function: a control flow graph (later a syntax tree) of blocks with instructions, and the functions within it.
#[derive(Debug)]
pub struct Function<'a> {
    pub closures: Vec<FunctionRef>,
    /// The labels by the position in the bytecode they stand at
    pub labels: NetDictionary<u32, InstructionRef>,
    pub constants: &'a [lua_file::Constant],
    /// The graph has been turned into a syntax tree
    pub is_ast: bool,
    /// The block a call starts at
    pub begin_block: BlockRef,
    /// The empty block after the end of the function and all returns
    pub end_block: BlockRef,
    pub(in crate::luadec_core) block_list: Vec<BlockRef>,
    /// All the renamed SSA variables
    pub ssa_variables: IdentifierSet,
    pub renamed_register_counts: Option<Vec<u32>>,
    pub function_id: i32,
    /// The names of the parameters, if there is debug information
    pub argument_names: Option<Vec<&'a lua_file::Local>>,
    pub is_varargs: bool,
    /// What the up-values are in the enclosing function
    pub up_value_bindings: Vec<Identifier>,
    pub identifier_names: HashMap<Identifier, String>,
    pub warnings: Vec<String>,
    /// The value of an assignment that runs after a jump was taken stands in several places (Havok Script).
    pub has_shared_expressions: bool,
    current_block_id: i32,
    pub parameter_count: i32,
    /// The number of registers before renaming, parameters included
    pub register_count: i32,
    pub up_value_count: i32,
}

/// What `ComputeGlobalLiveness` finds out about the registers of a function.
#[derive(Debug)]
pub struct Liveness {
    /// The registers each block defines, by block index
    pub killed_identifiers: Vec<IdentifierSet>,
    /// The registers live at the end of each block, by block index
    pub live_out: Vec<IdentifierSet>,
    /// The registers used in another block than the one that defines them
    pub global_identifiers: Vec<Identifier>,
}

/// How many registers may be live at the ends of all blocks together. Each takes up to 32 bytes.
const MAX_LIVE: usize = 10_000_000;

impl Function<'_> {
    pub(super) fn new(function_id: i32, block: BlockRef) -> Self {
        Self {
            closures: Vec::new(),
            labels: NetDictionary::new(),
            constants: &[],
            is_ast: false,
            begin_block: block,
            end_block: block,
            block_list: vec![block],
            ssa_variables: IdentifierSet::new(),
            renamed_register_counts: None,
            function_id,
            argument_names: None,
            is_varargs: false,
            up_value_bindings: Vec::new(),
            identifier_names: HashMap::new(),
            warnings: Vec::new(),
            has_shared_expressions: false,
            current_block_id: 1,
            parameter_count: 0,
            register_count: 0,
            up_value_count: 0,
        }
    }

    pub fn block_list(&self) -> &[BlockRef] {
        &self.block_list
    }

    pub fn lookup_closure(&self, i: u32) -> Result<FunctionRef> {
        self.closures.get(i as usize).copied().ok_or_else(Exception::list_index)
    }

    /// A register's identifier. Raises the register count if needed.
    pub fn get_register(&mut self, reg: u32) -> Result<Identifier> {
        let identifier = Identifier::register(reg)?;
        self.register_count = self.register_count.max(reg as i32 + 1);
        Ok(identifier)
    }

    pub fn clear_blocks(&mut self) {
        self.block_list.clear();
    }

    pub fn block_at(&self, index: usize) -> Result<BlockRef> {
        self.block_list.get(index).copied().ok_or_else(Exception::list_index)
    }
}

impl FunctionRef {
    /// The label at a position in the bytecode, with one more use
    pub fn get_label(self, ir: &mut Ir, pc: u32) -> InstructionRef {
        if let Some(&label) = ir[self].labels.get(pc) {
            if let Some(label) = ir[label].as_label_mut() {
                label.usage_count += 1;
            }
            return label;
        }
        let id = ir[self].labels.len() as u32;
        let label = ir.add_instruction(super::InstructionKind::Label(super::Label { id, usage_count: 1 }));
        ir[label].op_location = pc as i32;
        ir[self].labels.try_add(pc, label);
        label
    }

    /// Creates a block without adding it to the list.
    pub fn create_basic_block(self, ir: &mut Ir, end: bool) -> BlockRef {
        let function = &mut ir[self];
        let id = if end {
            i32::MAX
        } else {
            function.current_block_id += 1;
            function.current_block_id - 1
        };
        ir.add_block(BasicBlock::new(id))
    }

    pub fn add_basic_block(self, ir: &mut Ir, block: BlockRef) {
        ir[block].block_index = ir[self].block_list.len();
        ir[self].block_list.push(block);
    }

    pub fn create_and_add_basic_block(self, ir: &mut Ir) -> BlockRef {
        let block = self.create_basic_block(ir, false);
        self.add_basic_block(ir, block);
        block
    }

    pub fn remove_block_at(self, ir: &mut Ir, index: usize) -> Result<()> {
        if index >= ir[self].block_list.len() {
            return Err(Exception::list_index());
        }
        ir[self].block_list.remove(index);
        self.refresh_block_indices(ir, index);
        Ok(())
    }

    pub fn remove_all_blocks(self, ir: &mut Ir, matches: impl Fn(BlockRef) -> bool) {
        ir[self].block_list.retain(|&block| !matches(block));
        self.refresh_block_indices(ir, 0);
    }

    /// The next block in the order of the program, regardless of control flow
    pub fn next_block(self, ir: &Ir, block: BlockRef) -> Option<BlockRef> {
        ir[self].block_list.get(ir[block].block_index + 1).copied()
    }

    fn refresh_block_indices(self, ir: &mut Ir, first: usize) {
        for i in first..ir[self].block_list.len() {
            let block = ir[self].block_list[i];
            ir[block].block_index = i;
        }
    }

    /// Computes which registers are live where. The C# iterates over bit sets of all registers for all blocks. This
    /// follows each register from its uses up to its definitions instead, which finds the same sets.
    pub fn compute_global_liveness(self, ir: &mut Ir, all_registers: &IdentifierSet) -> Result<Liveness> {
        self.refresh_block_indices(ir, 0);
        let ir = &*ir;
        let block_list = &ir[self].block_list;

        let mut ids = NetDictionary::with_capacity(all_registers.len());
        for (id, register) in all_registers.iter().enumerate() {
            ids.try_add(register, id);
        }
        let id_of = |register: Identifier| ids.get(register).copied().ok_or_else(|| Exception::key_not_found(register));

        // The blocks that define each register, and those that use it before they define it
        let mut killed = vec![Vec::new(); all_registers.len()];
        let mut upward_exposed = vec![Vec::new(); all_registers.len()];
        let mut defines_set = IdentifierSet::with_capacity(2);
        let mut uses_set = IdentifierSet::with_capacity(10);
        let mark = |blocks: &mut Vec<usize>, block: usize| {
            if blocks.last() != Some(&block) {
                blocks.push(block);
            }
        };
        for (b, &block) in block_list.iter().enumerate() {
            for phi in ir[block].phi_functions.values() {
                if let Some(phi) = ir[*phi].as_phi_function() {
                    mark(&mut killed[id_of(phi.left)?], b);
                }
            }
            for instruction in &ir[block].instructions {
                uses_set.clear();
                instruction.get_used_registers(ir, &mut uses_set);
                for register in uses_set.iter() {
                    let id = id_of(register)?;
                    if killed[id].last() != Some(&b) {
                        mark(&mut upward_exposed[id], b);
                    }
                }
                defines_set.clear();
                instruction.get_defined_registers(ir, &mut defines_set);
                for register in defines_set.iter() {
                    mark(&mut killed[id_of(register)?], b);
                }
            }
        }

        let mut liveness = Liveness {
            killed_identifiers: vec![IdentifierSet::new(); block_list.len()],
            live_out: vec![IdentifierSet::new(); block_list.len()],
            global_identifiers: Vec::new(),
        };
        // The last register that is done with each block
        let mut is_killed = vec![usize::MAX; block_list.len()];
        let mut is_live_in = vec![usize::MAX; block_list.len()];
        let mut live_count = 0;
        let mut work = Vec::new();
        for (id, register) in all_registers.iter().enumerate() {
            for &b in &killed[id] {
                is_killed[b] = id;
                liveness.killed_identifiers[b].insert(register);
            }
            if upward_exposed[id].is_empty() {
                continue;
            }
            liveness.global_identifiers.push(register);
            for &b in &upward_exposed[id] {
                is_live_in[b] = id;
                work.push(b);
            }
            while let Some(b) = work.pop() {
                for predecessor in ir[block_list[b]].predecessors() {
                    let p = ir[*predecessor].block_index;
                    liveness.live_out.get_mut(p).ok_or_else(Exception::array_index)?.insert(register);
                    live_count += 1;
                    if is_killed[p] != id && is_live_in[p] != id {
                        is_live_in[p] = id;
                        work.push(p);
                    }
                }
                if live_count > MAX_LIVE {
                    return Err(Exception::stopped("The function is too large."));
                }
            }
        }
        Ok(liveness)
    }

    /// The blocks in postorder, or None for each block that can't be reached.
    pub fn postorder_traversal(
        self,
        ir: &mut Ir,
        reverse: bool,
        skip_end_block: bool,
    ) -> Result<Vec<Option<BlockRef>>> {
        self.refresh_block_indices(ir, 0);
        let function = &ir[self];
        let block_count = function.block_list.len();
        let mut visited = vec![false; block_count];
        let mut visit = |block: BlockRef| {
            let visited = visited
                .get_mut(ir[block].block_index)
                .ok_or_else(|| Exception::new("Specified argument was out of the range of valid values."))?;
            Ok(!std::mem::replace(visited, true))
        };
        let length = if skip_end_block {
            visit(function.end_block)?;
            block_count.saturating_sub(1)
        } else {
            block_count
        };

        let mut ret = Vec::with_capacity(length);
        // The blocks being visited, with the next successor to look at
        visit(function.begin_block)?;
        let mut stack = vec![(function.begin_block, 0)];
        while let Some((block, next)) = stack.last_mut() {
            let Some(&successor) = ir[*block].successors().get(*next) else {
                ret.push(Some(*block));
                stack.pop();
                continue;
            };
            *next += 1;
            if visit(successor)? {
                stack.push((successor, 0));
            }
        }
        if ret.len() > length {
            return Err(Exception::array_index());
        }
        ret.resize(length, None);
        if reverse {
            ret.reverse();
        }
        Ok(ret)
    }

    /// Numbers the blocks in the order of their reverse postorder traversal. Fails if there are blocks that can't be
    /// reached.
    pub fn number_reverse_postorder(self, ir: &mut Ir, skip_end_block: bool) -> Result<Vec<BlockRef>> {
        let ordering = self.postorder_traversal(ir, true, skip_end_block)?;
        let ordering: Vec<_> = ordering.into_iter().collect::<Option<_>>().ok_or_else(Exception::null_reference)?;
        for (i, &block) in ordering.iter().enumerate() {
            ir[block].reverse_postorder_number = i as i32;
        }
        Ok(ordering)
    }
}
