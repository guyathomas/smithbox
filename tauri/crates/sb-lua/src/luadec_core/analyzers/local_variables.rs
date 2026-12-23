use super::DominanceAnalyzer;
use crate::luadec_core::ir::{
    BlockRef, ExpressionKind, ExpressionRef, FunctionRef, Identifier, IdentifierSet, InstructionKind, InstructionRef,
    Ir, Use,
};
use crate::luadec_core::{Exception, Interval, NetDictionary, Result, MAX_DEPTH};
use std::collections::HashSet;

/// Finds the identifiers that are likely local variables, whose definitions shouldn't be inlined.
#[derive(Debug)]
pub struct LocalVariablesAnalyzer {
    /// The subscripts of renamed registers as bits, by register number
    renamed: Vec<Vec<u64>>,
    other: HashSet<Identifier>,
}

impl LocalVariablesAnalyzer {
    pub fn run(ir: &mut Ir, function: FunctionRef, dominance: &DominanceAnalyzer) -> Result<Self> {
        find_function_def_indices(ir, function)?;
        let ir = &*ir;
        let register_count = ir[function].register_count.max(0) as usize;
        // The C# takes an array from the pool, which is larger than asked for
        let pooled = if register_count == 0 { 0 } else { register_count.next_power_of_two().max(16) };
        let mut visitor = Visitor {
            ir,
            function,
            dominance,
            register_count,
            block_locals: vec![Interval::default(); pooled],
            locals: Self { renamed: vec![Vec::new(); 256], other: HashSet::new() },
            uses: Vec::new(),
            defines_set: IdentifierSet::with_capacity(2),
        };
        visitor.visit(ir[function].begin_block, ir[function].parameter_count.wrapping_sub(1), 0)?;
        Ok(visitor.locals)
    }

    pub fn is_local(&self, identifier: Identifier) -> bool {
        if !identifier.is_renamed_register() {
            return self.other.contains(&identifier);
        }
        let subscript = identifier.reg_subscript_num() as usize;
        self.renamed
            .get(identifier.reg_num() as usize)
            .and_then(|bits| bits.get(subscript / 64))
            .is_some_and(|bits| bits >> (subscript % 64) & 1 != 0)
    }

    fn add(&mut self, identifier: Identifier) {
        if identifier.is_renamed_register() {
            let subscript = identifier.reg_subscript_num() as i32;
            self.add_range(identifier.reg_num() as usize, Interval::single(subscript));
        } else {
            self.other.insert(identifier);
        }
    }

    fn add_range(&mut self, register: usize, subscripts: Interval) {
        let (begin, end) = (subscripts.begin().max(0) as usize, subscripts.end().max(0) as usize);
        let Some(bits) = self.renamed.get_mut(register).filter(|_| begin < end) else { return };
        if bits.len() < end.div_ceil(64) {
            bits.resize(end.div_ceil(64), 0);
        }
        let (first, last) = (begin / 64, (end - 1) / 64);
        for (word, bits) in bits.iter_mut().enumerate().take(last + 1).skip(first) {
            let from = if word == first { begin % 64 } else { 0 };
            let to = if word == last { (end - 1) % 64 } else { 63 };
            *bits |= u64::MAX << from & u64::MAX >> (63 - to);
        }
    }
}

/// Lua generates the code of expressions recursively: for a call, the function is loaded to a register first, then all
/// the arguments are computed, and at last the function is called. So the index of the instruction that loaded the
/// function tells which expressions were part of the call in the source.
fn find_function_def_indices(ir: &mut Ir, function: FunctionRef) -> Result<()> {
    let is_register_table = |ir: &Ir, right: ExpressionRef| right.register_base(ir).is_some();
    let mut defines = NetDictionary::new();
    let mut self_identifiers = IdentifierSet::new();
    for b in 0..ir[function].block_list().len() {
        let block = ir[function].block_list()[b];
        defines.clear();
        self_identifiers.clear();
        for i in 0..ir[block].instructions.len() {
            let instruction = ir[block].instructions[i];
            if let Some(define) = instruction.get_single_define(ir) {
                defines.add(define, ir[instruction].instruction_indices.begin())?;
                if ir[instruction].self_assign_min_register < i32::MAX {
                    let right = ir[instruction].as_single_assignment().and_then(|(assignment, _)| assignment.right);
                    if right.is_some_and(|right| is_register_table(ir, right)) {
                        self_identifiers.insert(define);
                    }
                }
            }

            let (call, is_tail_call) = match &ir[instruction].kind {
                InstructionKind::Assignment(assignment) => (assignment.right, false),
                InstructionKind::Return(ret) => match ret.return_expressions[..] {
                    [expression] => (Some(expression), true),
                    _ => (None, true),
                },
                _ => (None, false),
            };
            let Some(call) = call else { continue };
            let ExpressionKind::FunctionCall(function_call) = &ir[call].kind else { continue };
            if function_call.function_def_index != -1 {
                continue;
            }
            let Some(register) = function_call.function.register_base(ir) else { continue };
            let Some(&index) = defines.get(register) else {
                if is_tail_call {
                    return Err(Exception::key_not_found(register));
                }
                continue;
            };
            // If a self op was used, the first argument is loaded before the function's name
            let index = if self_identifiers.contains(register) { index - 1 } else { index };
            if let ExpressionKind::FunctionCall(function_call) = &mut ir[call].kind {
                function_call.function_def_index = index;
            }
        }
    }
    Ok(())
}

/// Lua's simple compiler has no register allocation to speak of. A local variable keeps one register for its whole
/// scope, while the temporaries of an expression are free again as soon as it is evaluated. So if the next register
/// defined after the first use of another one is not that one, it is likely a local variable.
struct Visitor<'i, 'a> {
    ir: &'i Ir<'a>,
    function: FunctionRef,
    dominance: &'i DominanceAnalyzer,
    register_count: usize,
    /// The subscripts of each register that are local variables of the current block
    block_locals: Vec<Interval>,
    locals: LocalVariablesAnalyzer,
    uses: Vec<Use>,
    defines_set: IdentifierSet,
}

/// The registers that this block has used last, and which may turn out to be locals or temporaries
type RecentlyUsed = NetDictionary<u32, Identifier>;

impl Visitor<'_, '_> {
    fn block_locals(&mut self, identifier: Identifier) -> Result<&mut Interval> {
        self.block_locals.get_mut(identifier.reg_num() as usize).ok_or_else(Exception::array_index)
    }

    fn is_local(&mut self, identifier: Identifier) -> Result<bool> {
        Ok(self.locals.is_local(identifier) || {
            let locals = self.block_locals(identifier)?;
            locals.count() > 0 && locals.contains(identifier.reg_subscript_num() as i32)
        })
    }

    fn add_local(&mut self, identifier: Identifier) -> Result<()> {
        self.block_locals(identifier)?.add_to_range(identifier.reg_subscript_num() as i32);
        Ok(())
    }

    /// Marks the registers used last below `end` as locals and forgets the others.
    fn add_recently_used(&mut self, recently_used: &mut RecentlyUsed, end: i64, max_local: &mut i32) -> Result<()> {
        for (register, &identifier) in recently_used.iter() {
            if i64::from(register) < end {
                self.add_local(identifier)?;
                *max_local = (*max_local).max(register as i32);
            }
        }
        recently_used.clear();
        Ok(())
    }

    fn visit(&mut self, b: BlockRef, incoming_max_local_register: i32, depth: u32) -> Result<i32> {
        if depth > MAX_DEPTH {
            return Err(Exception::too_deep());
        }
        let ir = self.ir;
        let block = &ir[b];
        let mut max_local = incoming_max_local_register;

        // The definitions that are never used in this block, which are very likely locals
        let mut unused_defines = IdentifierSet::new();
        let mut recently_used = RecentlyUsed::new();
        self.block_locals.fill(Interval::default());

        let mut i = 0;
        while let Some(&instruction) = block.instructions.get(i) {
            let min_temporary_use =
                self.visit_uses(instruction, &mut unused_defines, &mut recently_used, &mut max_local)?;

            // Each define is on its own. Those of a multiple assignment are really all locals or all temporaries.
            let mut defines_set = std::mem::take(&mut self.defines_set);
            defines_set.clear();
            instruction.get_defined_registers(ir, &mut defines_set);
            for def in defines_set.iter() {
                // Because of the i += 1 below, the C# may look at the next instruction here
                let instruction = &ir[block.instruction_at(i)?];

                // Self instructions always use the next free temporary registers. So any pending uses up to this
                // instruction that haven't been redefined yet are locals.
                if instruction.self_assign_min_register < i32::MAX && instruction.inlined_registers.count() == 0 {
                    let min = instruction.self_assign_min_register.into();
                    self.add_recently_used(&mut recently_used, min, &mut max_local)?;
                    i += 1;
                    continue;
                }

                // This assignment is always the declaration of a new local, so earlier locals in the register were
                // temporaries. Pending uses that are lower are locals, those that are greater temporaries.
                if instruction.as_assignment().is_some_and(|assignment| assignment.is_local_declaration.get()) {
                    self.add_local(def)?;
                    max_local = max_local.max(def.reg_num() as i32);
                    self.add_recently_used(&mut recently_used, def.reg_num().into(), &mut 0)?;
                    self.block_locals(def)?.set_begin(def.reg_subscript_num() as i32);
                    continue;
                }

                // A known local
                if def.reg_num() as i32 <= max_local {
                    self.add_local(def)?;
                    continue;
                }

                unused_defines.insert(def);

                // The compiler selects the next register that is free. So:
                // 1. If this redefines a presumed temporary that was used recently, it is likely a temporary, since it
                //    was the first one selected. All pending registers that are lower are locals then.
                // 2. If this assignment uses a presumed temporary with a lower register, the register of that one isn't
                //    reused, so it is likely a local.
                if recently_used.contains_key(def.reg_num()) || def.reg_num() > min_temporary_use {
                    self.add_recently_used(&mut recently_used, def.reg_num().into(), &mut max_local)?;
                }
            }
            self.defines_set = defines_set;
            i += 1;
        }

        for unused in unused_defines.iter() {
            self.add_local(unused)?;
            max_local = max_local.max(unused.reg_num() as i32);
        }
        for register in 0..self.register_count {
            let subscripts = self.block_locals[register];
            if subscripts.count() > 0 {
                self.locals.add_range(register, subscripts);
            }
        }

        // Visit the blocks below in the dominance tree. The lowest register they define that isn't a known local is
        // the first one that was free there, so any pending register of this block that is lower is a local. The
        // variables of a loop go out of scope at its exit.
        let mut max_register = max_local;
        if block.killed_locals.count() > 0 {
            max_register = max_register.min(block.killed_locals.begin().wrapping_sub(1));
        }
        let mut min_child_define = i32::MAX;
        for successor in self.dominance.successor_blocks(ir, self.function, b)? {
            min_child_define = min_child_define.min(self.visit(successor, max_register, depth + 1)?);
        }
        if min_child_define != i32::MAX {
            for (register, &identifier) in recently_used.iter() {
                if i64::from(register) < min_child_define.into() {
                    self.locals.add(identifier);
                }
            }
        }

        // The register of the first define that isn't an incoming local
        let mut first_temporary_define = i32::MAX;
        for &instruction in &block.instructions {
            let inlined = ir[instruction].inlined_registers;
            if inlined.count() > 0 {
                first_temporary_define = inlined.begin();
            }
            if let Some(def) = instruction.get_single_define(ir) {
                if def.reg_num() as i32 > incoming_max_local_register {
                    first_temporary_define = first_temporary_define.min(def.reg_num() as i32);
                }
            }
            first_temporary_define = first_temporary_define.min(ir[instruction].self_assign_min_register);
            if first_temporary_define != i32::MAX {
                return Ok(first_temporary_define);
            }
        }
        Ok(min_child_define)
    }

    /// Looks at the registers that an instruction uses. Returns the lowest one that may be a temporary.
    fn visit_uses(
        &mut self,
        instruction: InstructionRef,
        unused_defines: &mut IdentifierSet,
        recently_used: &mut RecentlyUsed,
        max_local: &mut i32,
    ) -> Result<u32> {
        let mut min_temporary_use = i32::MAX as u32;
        let mut temporary_uses = Interval::default();
        let mut uses = std::mem::take(&mut self.uses);
        uses.clear();
        instruction.iterate_uses(self.ir, &mut uses);
        for &Use { identifier, in_bin_op } in &uses {
            let register = identifier.reg_num() as i32;
            unused_defines.remove(identifier);

            // The instruction (such as SETLIST) says that registers from a certain one on are always temporaries, so
            // they are no locals even if they have been marked already
            if register >= self.ir[instruction].always_temporary_register {
                *max_local = (register - 1).min(*max_local);
                for locals in self.block_locals.iter_mut().take(self.register_count).skip(register as usize) {
                    if locals.count() == 0 {
                        break;
                    }
                    *locals = Interval::default();
                }
                recently_used.remove(identifier.reg_num());
            }

            if register <= *max_local {
                continue;
            }
            if self.is_local(identifier)? {
                *max_local = register;
                continue;
            }

            // The uses are in the order that the compiler emits them, so the registers of temporaries increase. Any use
            // out of this order is likely one of a local, and so is another use of a register that wasn't redefined.
            if recently_used.contains_key(identifier.reg_num())
                || (!in_bin_op && temporary_uses.count() > 0 && register < temporary_uses.end())
            {
                self.add_local(identifier)?;
                *max_local = register;
                recently_used.remove(identifier.reg_num());
                continue;
            }

            recently_used.set(identifier.reg_num(), identifier);
            min_temporary_use = min_temporary_use.min(identifier.reg_num());
            temporary_uses.add_to_range(register);
        }
        self.uses = uses;
        Ok(min_temporary_use)
    }
}
