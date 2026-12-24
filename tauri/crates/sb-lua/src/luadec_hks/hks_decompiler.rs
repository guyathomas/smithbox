use crate::luadec_core::ir::{
    BinOp, BinOpType, ConditionalJumpLabel, ConstantType, ExpressionKind, ExpressionRef, FunctionCall, FunctionRef,
    Identifier, InitializerList, Instruction, InstructionKind, InstructionRef, Ir, ListRangeAssignment, OriginalOpType,
    Return, UnaryOp, UnaryOpType,
};
use crate::luadec_core::{lua_file, Exception, Interval, LanguageDecompiler, PassManager, Result};

/// Havok Script, the variant of Lua 5.1 in the character action scripts (`HksDecompiler`)
pub struct HksDecompiler;

const OP_NAMES: [&str; 92] = [
    "GETFIELD",
    "TEST",
    "CALL_I",
    "CALL_C",
    "EQ",
    "EQ_BK",
    "GETGLOBAL",
    "MOVE",
    "SELF",
    "RETURN",
    "GETTABLE_S",
    "GETTABLE_N",
    "GETTABLE",
    "LOADBOOL",
    "TFORLOOP",
    "SETFIELD",
    "SETTABLE_S",
    "SETTABLE_S_BK",
    "SETTABLE_N",
    "SETTABLE_N_BK",
    "SETTABLE",
    "SETTABLE_BK",
    "TAILCALL_I",
    "TAILCALL_C",
    "TAILCALL_M",
    "LOADK",
    "LOADNIL",
    "SETGLOBAL",
    "JMP",
    "CALL_M",
    "CALL",
    "INTRINSIC_INDEX",
    "INTRINSIC_NEWINDEX",
    "INTRINSIC_SELF",
    "INTRINSIC_INDEX_LITERAL",
    "INTRINSIC_NEWINDEX_LITERAL",
    "INTRINSIC_SELF_LITERAL",
    "TAILCALL",
    "GETUPVAL",
    "SETUPVAL",
    "ADD",
    "ADD_BK",
    "SUB",
    "SUB_BK",
    "MUL",
    "MUL_BK",
    "DIV",
    "DIV_BK",
    "MOD",
    "MOD_BK",
    "POW",
    "POW_BK",
    "NEWTABLE",
    "UNM",
    "NOT",
    "LEN",
    "LT",
    "LT_BK",
    "LE",
    "LE_BK",
    "CONCAT",
    "TESTSET",
    "FORPREP",
    "FORLOOP",
    "SETLIST",
    "CLOSE",
    "CLOSURE",
    "VARARG",
    "TAILCALL_I_R1",
    "CALL_I_R1",
    "SETUPVAL_R1",
    "TEST_R1",
    "NOT_R1",
    "GETFIELD_R1",
    "SETFIELD_R1",
    "NEWSTRUCT",
    "DATA",
    "SETSLOTN",
    "SETSLOTI",
    "SETSLOT",
    "SETSLOTS",
    "SETSLOTMT",
    "CHECKTYPE",
    "CHECKTYPES",
    "GETSLOT",
    "GETSLOTMT",
    "SELFSLOT",
    "SELFSLOTMT",
    "GETFIELD_MM",
    "CHECKTYPE_D",
    "GETSLOT_D",
    "GETGLOBAL_MEM",
];

const DATA: u32 = 76;

/// Translates the bytecode of one function.
struct Generator<'i, 'a> {
    ir: &'i mut Ir<'a>,
    function: &'a lua_file::Function,
    ir_function: FunctionRef,
    /// The first register assigned that isn't one of the parameters the file counts, which are only those that are used.
    /// The compiler keeps registers for the others as well, so this tells how many there are.
    first_assigned_register: Option<u32>,
    /// What the current instruction of the bytecode is translated to
    instructions: Vec<Instruction<'a>>,
}

impl<'a> Generator<'_, 'a> {
    fn register(&mut self, register: u32) -> Result<ExpressionRef> {
        let identifier = self.ir[self.ir_function].get_register(register)?;
        Ok(self.ir.identifier_reference(identifier))
    }

    fn registers(&mut self, registers: std::ops::Range<i32>) -> Result<Vec<ExpressionRef>> {
        registers.map(|register| self.register(register as u32)).collect()
    }

    fn constant(&mut self, id: u32) -> Result<ExpressionRef> {
        let constant = self.function.constants.get(id as usize).ok_or_else(Exception::array_index)?;
        let constant = match constant {
            lua_file::Constant::Number(number) => ConstantType::Number(*number),
            lua_file::Constant::String(text) => ConstantType::String(text.as_deref().unwrap_or_default()),
            lua_file::Constant::Boolean(value) => ConstantType::Bool(*value),
            lua_file::Constant::Int(_) | lua_file::Constant::Nil => ConstantType::Nil,
        };
        Ok(self.ir.constant(constant, id as i32))
    }

    /// A field's name, which is always a string, whatever the constant is
    fn name(&mut self, id: i32, constant_id: i32) -> Result<ExpressionRef> {
        let name = usize::try_from(id).ok().and_then(|id| self.function.constant_text(id));
        Ok(self.ir.constant(ConstantType::String(name.ok_or_else(Exception::array_index)?), constant_id))
    }

    /// The operand C: a register, or a constant if it is negative or `is_first_constant`
    fn register_or_constant(&mut self, c: i32, is_first_constant: bool) -> Result<ExpressionRef> {
        if c >= 0 && !is_first_constant {
            return self.register(c as u32);
        }
        self.constant(c.unsigned_abs())
    }

    fn first_assigned(&mut self, register: u32) {
        let parameter_count = self.ir[self.ir_function].parameter_count;
        if i64::from(register) >= parameter_count.into() && self.first_assigned_register.is_none() {
            self.first_assigned_register = Some(register);
        }
    }

    fn assign(&mut self, left: ExpressionRef, right: ExpressionRef) -> &mut Instruction<'a> {
        self.assign_list(vec![left], right)
    }

    fn assign_list(&mut self, left: Vec<ExpressionRef>, right: ExpressionRef) -> &mut Instruction<'a> {
        let assignment = self.ir.assignment(left, Some(right));
        self.instructions.push_mut(assignment)
    }

    /// Assigns to a register. The debug information may say that a local variable starts after that.
    fn assign_register(&mut self, a: u32, pc: i32, right: ExpressionKind<'a>) -> Result<()> {
        let right = self.ir.add_expression(right)?;
        self.assign_value(a, pc, right)
    }

    fn assign_value(&mut self, a: u32, pc: i32, right: ExpressionRef) -> Result<()> {
        let left = self.register(a)?;
        self.first_assigned(a);
        self.assign(left, right);
        self.check_local(pc);
        Ok(())
    }

    fn check_local(&mut self, pc: i32) {
        let locals = self.function.locals_at(pc.wrapping_add(1));
        if let Some(assignment) = self.instructions.last_mut().and_then(Instruction::as_assignment_mut) {
            assignment.local_assignments = locals;
        }
    }

    fn jump(&mut self, destination: i32) {
        let label = self.ir_function.get_label(self.ir, destination as u32);
        self.instructions.push(InstructionKind::JumpLabel(label).into());
    }

    fn jump_if(
        &mut self,
        destination: i32,
        condition: ExpressionRef,
        post_taken_assignment: Option<InstructionRef>,
        killed_locals: Interval,
    ) -> Result<()> {
        let destination = self.ir_function.get_label(self.ir, destination as u32);
        let jump = ConditionalJumpLabel::new(self.ir, destination, condition, post_taken_assignment, killed_locals)?;
        self.instructions.push(InstructionKind::ConditionalJumpLabel(jump).into());
        Ok(())
    }

    /// Translates an instruction. `next` reads the instruction after it.
    fn generate(&mut self, instruction: u32, pc: &mut i32, next: &mut dyn FnMut() -> Option<u32>) -> Result<()> {
        use ExpressionKind::IdentifierReference;
        let opcode = instruction >> 25;
        let a = instruction & 0xFF;
        let b = instruction >> 17 & 0xFF;
        // C has a ninth bit that says that the rest is a constant's index, which the C# turns into a minus sign. That
        // doesn't show for the first constant, and not all instructions here ask for this one.
        let is_first_constant = instruction >> 8 & 0x1FF == 0x100;
        let c = (instruction >> 8 & 0xFF) as i32 * if instruction >> 16 & 1 != 0 { -1 } else { 1 };
        let bx = instruction >> 8 & 0x1FFFF;
        let i = *pc;
        // The offset of a jump counts from -65535. (The C# takes the low 16 bits as a signed number unless the highest
        // bit is set. That is the same, except for jumps back by more than 32767 instructions.)
        let jump_offset = if bx & 0x10000 != 0 { (bx & 0xFFFF) as i32 } else { i32::from(bx as i16) };
        let jump_destination = i.wrapping_add(jump_offset + 2);
        let reference = |identifier| IdentifierReference { identifier, min_constant_replacement: 0 };
        match opcode {
            // GETFIELD, GETFIELD_R1
            0 | 73 => {
                let table = self.register(b)?;
                let table_index = self.name(c, -1)?;
                self.assign_register(
                    a,
                    i,
                    ExpressionKind::TableAccess { table, table_index, is_self_reference: false },
                )?;
            }
            // TEST, TEST_R1
            1 | 71 => {
                let mut condition = self.register(a)?;
                if c != 0 {
                    let not = UnaryOp::new(condition, UnaryOpType::Not);
                    condition = self.ir.add_expression(ExpressionKind::UnaryOp(not))?;
                }
                self.jump_if(i.wrapping_add(2), condition, None, Interval::default())?;
            }
            // CALL_I, CALL, CALL_I_R1
            2 | 30 | 69 => {
                let (a, b) = (a as i32, b as i32);
                let args = self.registers(a + 1..a + b)?;
                let returns = if c == 0 { a..a + 1 } else { a..a + c - 1 };
                returns.clone().for_each(|register| self.first_assigned(register as u32));
                let returns = self.registers(returns)?;
                let mut call = FunctionCall::new(self.register(a as u32)?, args);
                call.has_ambiguous_argument_count = b == 0;
                call.has_ambiguous_return_count = c == 0;
                call.begin_arg = a as u32 + 1;
                let call = self.ir.add_expression(ExpressionKind::FunctionCall(call))?;
                self.assign_list(returns, call);
                self.check_local(i);
            }
            // EQ, LT, LT_BK, LE, LE_BK
            4 | 56..=59 => {
                let (operation, original_op) = match opcode {
                    4 if a == 0 => (BinOpType::Equal, OriginalOpType::NotApplicable),
                    4 => (BinOpType::NotEqual, OriginalOpType::NotApplicable),
                    56 => (BinOpType::LessThan, OriginalOpType::Lt),
                    57 => (BinOpType::LessThan, OriginalOpType::LtBk),
                    58 => (BinOpType::LessEqual, OriginalOpType::Le),
                    _ => (BinOpType::LessEqual, OriginalOpType::LeBk),
                };
                let is_bk = matches!(opcode, 57 | 59);
                let left = if is_bk { self.constant(b)? } else { self.register(b)? };
                let right =
                    if is_bk { self.register(c as u32)? } else { self.register_or_constant(c, is_first_constant)? };
                let condition = self.ir.add_expression(ExpressionKind::BinOp(BinOp {
                    original_op,
                    has_implicit_not: opcode != 4 && a != 0,
                    ..BinOp::new(left, right, operation)
                }))?;
                self.jump_if(i.wrapping_add(2), condition, None, Interval::default())?;
            }
            // GETGLOBAL, GETGLOBAL_MEM
            6 | 91 => self.assign_register(a, i, reference(Identifier::global(bx)?))?,
            // MOVE
            7 => {
                let right = self.register(b)?;
                self.assign_value(a, i, right)?;
            }
            // SELF
            8 => {
                let left = self.register(a + 1)?;
                let right = self.register(b)?;
                self.assign(left, right).self_assign_min_register = a as i32;
                let table = self.register(b)?;
                let table_index = self.register_or_constant(c, is_first_constant)?;
                let access = ExpressionKind::TableAccess { table, table_index, is_self_reference: true };
                let right = self.ir.add_expression(access)?;
                let left = self.register(a)?;
                self.assign(left, right).self_assign_min_register = a as i32;
                self.first_assigned(a);
                self.first_assigned(a + 1);
            }
            // RETURN
            9 => {
                let (first, count) = (a as i32, b as i32);
                let return_expressions = self.registers(first..first + count - 1)?;
                let is_ambiguous_return_count = b == 0;
                let begin_ret = if is_ambiguous_return_count { a } else { 0 };
                let ret = Return { return_expressions, begin_ret, is_ambiguous_return_count, ..Default::default() };
                self.instructions.push(InstructionKind::Return(ret).into());
            }
            // GETTABLE_S, GETTABLE
            10 | 12 => {
                let table = self.register(b)?;
                let table_index = self.register_or_constant(c, is_first_constant)?;
                self.assign_register(
                    a,
                    i,
                    ExpressionKind::TableAccess { table, table_index, is_self_reference: false },
                )?;
            }
            // LOADBOOL
            13 => {
                let right = self.ir.constant(ConstantType::Bool(b == 1), -1);
                self.assign_value(a, i, right)?;
                if c > 0 {
                    self.jump(i.wrapping_add(2));
                }
            }
            // TFORLOOP
            14 => {
                let first = a as i32;
                let args = self.registers(first + 1..first + 3)?;
                let variables = if c == 0 { first + 2..first + 3 } else { first + 3..first + c + 3 };
                let left = self.registers(variables.clone())?;
                match c {
                    0 => self.first_assigned(a + 3),
                    _ => variables.for_each(|register| self.first_assigned(register as u32)),
                }
                let mut call = FunctionCall::new(self.register(a)?, args);
                call.has_ambiguous_return_count = c == 0;
                let call = self.ir.add_expression(ExpressionKind::FunctionCall(call))?;
                self.assign_list(left, call);
                self.check_local(i);
                let variable = self.register(a + 3)?;
                let nil = self.ir.constant(ConstantType::Nil, -1);
                let condition = BinOp::new(variable, nil, BinOpType::NotEqual);
                let condition = self.ir.add_expression(ExpressionKind::BinOp(condition))?;
                self.jump_if(i.wrapping_add(2), condition, None, Interval::new(first, first + c + 3))?;
            }
            // SETFIELD, SETFIELD_R1, SETTABLE_S, SETTABLE_S_BK, SETTABLE
            15..=17 | 20 | 74 => {
                let table = self.register(a)?;
                let table_index = match opcode {
                    15 | 74 => self.name(b as i32, b as i32)?,
                    17 => self.constant(b)?,
                    _ => self.register(b)?,
                };
                let access = ExpressionKind::TableAccess { table, table_index, is_self_reference: false };
                let left = self.ir.add_expression(access)?;
                // The C# takes the first constant for the first register here
                let right = self.register_or_constant(c, false)?;
                self.assign(left, right);
                if matches!(opcode, 15 | 74) {
                    self.check_local(i);
                }
            }
            // TAILCALL_I, TAILCALL_I_R1. The C# doesn't look for more arguments if the instruction doesn't count them.
            22 | 68 => {
                let (first, count) = (a as i32, b as i32);
                let args = self.registers(first + 1..first + count)?;
                let call = FunctionCall::new(self.register(a)?, args);
                let call = self.ir.add_expression(ExpressionKind::FunctionCall(call))?;
                let ret = Return { return_expressions: vec![call], is_tail_return: true, ..Default::default() };
                self.instructions.push(InstructionKind::Return(ret).into());
            }
            // LOADK
            25 => {
                let right = self.constant(bx)?;
                self.assign_value(a, i, right)?;
            }
            // LOADNIL
            26 => {
                let left = self.registers(a as i32..b as i32 + 1)?;
                (a..b + 1).for_each(|register| self.first_assigned(register));
                let right = self.ir.constant(ConstantType::Nil, -1);
                self.assign_list(left, right);
                self.check_local(i);
            }
            // SETGLOBAL
            27 => {
                let left = self.ir.identifier_reference(Identifier::global(bx)?);
                let right = self.register(a)?;
                self.assign(left, right);
            }
            // JMP
            28 => self.jump(jump_destination),
            // GETUPVAL
            38 => {
                let left = self.register(a)?;
                let right = self.ir.identifier_reference(Identifier::up_value(b)?);
                self.assign(left, right);
                self.first_assigned(a);
            }
            // SETUPVAL, SETUPVAL_R1
            39 | 70 => {
                let up_value = Identifier::up_value(b)?;
                if b as i32 >= self.ir[self.ir_function].up_value_count {
                    return Err(Exception::new(format!("Reference to unbound upvalue: {up_value}")));
                }
                let left = self.ir.identifier_reference(up_value);
                let right = self.register(a)?;
                self.assign(left, right);
            }
            // ADD, SUB, MUL, DIV, MOD, POW, and the same with a constant on the left (_BK)
            40..=51 => {
                let operation = match opcode {
                    40 | 41 => BinOpType::Add,
                    42 | 43 => BinOpType::Sub,
                    44 | 45 => BinOpType::Mul,
                    46 | 47 => BinOpType::Div,
                    48 | 49 => BinOpType::Mod,
                    _ => BinOpType::Pow,
                };
                let is_bk = opcode % 2 == 1;
                let left = if is_bk { self.constant(b)? } else { self.register(b)? };
                let right =
                    if is_bk { self.register(c as u32)? } else { self.register_or_constant(c, is_first_constant)? };
                self.assign_register(a, i, ExpressionKind::BinOp(BinOp::new(left, right, operation)))?;
            }
            // NEWTABLE
            52 => {
                self.assign_register(a, i, ExpressionKind::InitializerList(InitializerList::default()))?;
                if let Some(assignment) = self.instructions.last_mut().and_then(Instruction::as_assignment_mut) {
                    assignment.vararg_assignment_reg = a;
                }
            }
            // UNM, NOT, LEN
            53..=55 => {
                let operation = match opcode {
                    53 => UnaryOpType::Negate,
                    54 => UnaryOpType::Not,
                    _ => UnaryOpType::Length,
                };
                let operand = self.register(b)?;
                self.assign_register(a, i, ExpressionKind::UnaryOp(UnaryOp::new(operand, operation)))?;
            }
            // CONCAT
            60 => {
                let expressions = self.registers(b as i32..c + 1)?;
                self.assign_register(a, i, ExpressionKind::Concat { expressions, has_parentheses: false })?;
            }
            // FORPREP. Assigning the variable, limit and step to themselves as local variables keeps what was assigned
            // to them before from being taken for local variables.
            62 => {
                for register in a..a + 3 {
                    let left = self.register(register)?;
                    let right = self.register(register)?;
                    if let InstructionKind::Assignment(assignment) = &self.assign(left, right).kind {
                        assignment.is_local_declaration.set(true);
                    }
                    self.first_assigned(register);
                    if register == a {
                        self.check_local(i.wrapping_add(1));
                    }
                }
                self.first_assigned(a + 3);
                self.jump(jump_destination);
            }
            // FORLOOP. The body has a copy of the variable in the register after the step.
            63 => {
                let left = self.register(a)?;
                let operand = self.register(a)?;
                let step = self.register(a + 2)?;
                let sum = self.ir.add_expression(ExpressionKind::BinOp(BinOp::new(operand, step, BinOpType::Add)))?;
                self.assign(left, sum);
                let copy = self.register(a + 3)?;
                let variable = self.register(a)?;
                let mut post_taken_assignment = self.ir.assignment(vec![copy], Some(variable));
                if let Some(assignment) = post_taken_assignment.as_assignment_mut() {
                    assignment.propagate_always = true;
                }
                let post_taken_assignment = self.ir.add_instruction(post_taken_assignment);
                let variable = self.register(a)?;
                let limit = self.register(a + 1)?;
                let condition = BinOp::new(variable, limit, BinOpType::LoopCompare);
                let condition = self.ir.add_expression(ExpressionKind::BinOp(condition))?;
                self.jump_if(
                    jump_destination,
                    condition,
                    Some(post_taken_assignment),
                    Interval::new(a as i32, a as i32 + 4),
                )?;
            }
            // SETLIST
            64 if b == 0 => {
                // The values are the varargs. (The C# ignores any other list whose length isn't in the instruction.)
                if c == 1 {
                    let left = self.register(a)?;
                    let right = self.register(a + 1)?;
                    if let Some(assignment) = self.assign(left, right).as_assignment_mut() {
                        assignment.vararg_assignment_reg = a;
                        assignment.is_ambiguous_vararg = true;
                    }
                    self.check_local(i);
                }
            }
            64 => {
                let (register, count) = (a as i32, b as i32);
                let values = self.registers(register + 1..register + 1 + count)?;
                let table = self.register(a)?;
                let first = (c - 1) * 50 + 1;
                let indices = Interval::new(first, first + count);
                let list = InstructionKind::ListRangeAssignment(ListRangeAssignment { table, indices, values });
                self.instructions.push(Instruction { always_temporary_register: register + 1, ..list.into() });
            }
            // CLOSURE
            66 => {
                let closure = self.ir[self.ir_function].lookup_closure(bx)?;
                self.assign_register(a, i, ExpressionKind::Closure(closure))?;
                if let Some(assignment) = self.instructions.last_mut() {
                    assignment.op_location = i;
                }

                // A DATA follows for each up-value of the closure and says which register it is. (Those that are
                // up-values of this function probably look different, which the C# doesn't know about.)
                for _ in 0..self.ir[closure].up_value_count {
                    *pc = pc.wrapping_add(1);
                    let next = next().ok_or_else(|| {
                        Exception::new("Remaining size of stream was smaller than requested number of bytes.")
                    })?;
                    if next >> 25 != DATA {
                        return Err(Exception::new("Expected a data instruction for closure upValue binding"));
                    }
                    let identifier = Identifier::register(next >> 8 & 0x1FFFF)?;
                    self.instructions
                        .push(Instruction { op_location: *pc, ..InstructionKind::ClosureBinding(identifier).into() });
                }
            }
            // VARARG
            67 => {
                let registers = if b == 0 { a..a + 1 } else { a..a + b };
                registers.clone().for_each(|register| self.first_assigned(register));
                let left = self.registers(registers.start as i32..registers.end as i32)?;
                let right = self.ir.identifier_reference(Identifier::var_args());
                if let Some(assignment) = self.assign_list(left, right).as_assignment_mut() {
                    assignment.is_ambiguous_vararg = b == 0;
                    assignment.vararg_assignment_reg = if b == 0 { a } else { 0 };
                }
                self.check_local(i);
                self.ir[self.ir_function].is_varargs = true;
            }
            DATA => {
                let locals = self.function.locals_at(i.wrapping_add(1));
                self.instructions.push(InstructionKind::Data(locals).into());
            }
            _ => {
                let name = OP_NAMES.get(opcode as usize).ok_or_else(Exception::array_index)?;
                return Err(Exception::new(format!("Unimplemented opcode {name}")));
            }
        }
        Ok(())
    }
}

impl LanguageDecompiler for HksDecompiler {
    fn initialize_function<'a>(
        &self,
        functions: &'a [lua_file::Function],
        function: &'a lua_file::Function,
        ir: &mut Ir<'a>,
        ir_function: FunctionRef,
    ) -> Result<()> {
        for &child in &function.child_functions {
            let closure = ir.add_function(child as i32);
            // The analysis of the enclosing function needs this
            let child = functions.get(child).ok_or_else(Exception::list_index)?;
            ir[closure].up_value_count = child.up_values_count;
            ir[ir_function].closures.push(closure);
        }
        ir[ir_function].argument_names = function.locals_at(0);
        Ok(())
    }

    fn generate_ir<'a>(
        &self,
        function: &'a lua_file::Function,
        ir: &mut Ir<'a>,
        ir_function: FunctionRef,
    ) -> Result<()> {
        let mut generator =
            Generator { ir, function, ir_function, first_assigned_register: None, instructions: Vec::new() };
        let mut bytecode = function.bytecode.as_chunks().0.iter().map(|&bytes| u32::from_be_bytes(bytes));
        let mut pc = 0;
        while let Some(instruction) = bytecode.next() {
            generator.generate(instruction, &mut pc, &mut || bytecode.next())?;
            generator.ir.check_size()?;
            let begin = generator.ir[ir_function].begin_block;
            for mut instruction in std::mem::take(&mut generator.instructions) {
                if instruction.op_location == -1 {
                    instruction.op_location = pc;
                }
                instruction.instruction_indices = Interval::single(generator.ir[begin].instructions.len() as i32);
                let instruction = generator.ir.add_instruction(instruction);
                generator.ir[begin].instructions.push(instruction);
            }
            pc = pc.wrapping_add(1);
        }

        // The file doesn't count parameters that aren't used, but all registers below the first one assigned are some
        let first_assigned = generator.first_assigned_register.map_or(-1, |register| register as i32);
        let function = &mut ir[ir_function];
        let parameter_count = first_assigned - i32::from(function.is_varargs);
        function.parameter_count = function.parameter_count.max(parameter_count);
        Ok(())
    }

    fn add_decompile_passes(&self, pass_manager: &mut PassManager) {
        use super::{cleanup_havok_instructions, merge_multiple_bool_assignment};
        use crate::luadec_passes::*;
        pass_manager.add_pass("apply-labels", apply_labels::run);
        pass_manager.add_pass("cleanup-havok-instructions", cleanup_havok_instructions::run);
        pass_manager.add_pass("vararg-list-assignment", rewrite_vararg_list_assignment::run);
        pass_manager.add_pass("merge-multiple-bool-assignment", merge_multiple_bool_assignment::run);
        pass_manager.add_pass("merge-conditional-jumps", merge_conditional_jumps::run);
        pass_manager.add_pass("validate-jump-dest-labels", validate_jump_destination_labels::run);

        pass_manager.add_pass("build-cfg", build_control_flow_graph::run);
        pass_manager.add_pass("resolve-ambiguous-call-args", resolve_ambiguous_call_arguments::run);
        pass_manager.add_pass("ssa-transform", ssa_transform::run);
        pass_manager.add_pass("resolve-closure-up-values-50", resolve_closure_up_values_50::run);
        pass_manager.add_pass("eliminate-dead-phi-1", eliminate_dead_assignments::run);
        pass_manager.add_pass("eliminate-unused-phi", eliminate_unused_phi_functions::run);
        pass_manager.add_pass("detect-list-initializers-initial", detect_list_initializers::run);

        pass_manager.push_loop_until_unchanged();
        pass_manager.add_pass("expression-propagation-1", expression_propagation::run);
        pass_manager.add_pass("detect-list-initializers", detect_list_initializers::run);
        pass_manager.add_pass("merge-compound-conditionals", merge_compound_conditionals::run);
        pass_manager.add_pass("merge-conditional-assignments", merge_conditional_assignments::run);
        pass_manager.pop_loop_until_unchanged();

        pass_manager.add_pass("detect-loops", detect_loops::run);
        pass_manager.add_pass("detect-break-continue", structure_loop_breaks::run);
        pass_manager.add_pass("detect-two-way-conditionals", detect_two_way_conditionals::run);
        pass_manager.add_pass("simplify-if-else-follow-chain", simplify_if_else_follow_chain::run);
        pass_manager.add_pass("eliminate-dead-phi-2", eliminate_dead_assignments::run);
        pass_manager.add_pass("expression-propagation-3", expression_propagation::run);

        pass_manager.add_pass("drop-ssa-subscripts", drop_ssa_subscripts::run);
        pass_manager.add_pass("detect-local-variables", detect_local_variables::run);
        pass_manager.add_pass("rename-local-variables", rename_variables::run);
        pass_manager.add_pass("solve-expressions", solve_expressions::run);
        pass_manager.add_pass("parenthesize", parenthesize::run);

        pass_manager.add_pass("build-ast", ast_transform::run);
    }
}
