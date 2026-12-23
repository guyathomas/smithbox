use crate::luadec_core::ir::{
    BinOp, BinOpType, ConditionalJumpLabel, ConstantType, ExpressionKind, ExpressionRef, FunctionCall, FunctionRef,
    Identifier, InitializerList, Instruction, InstructionKind, Ir, ListRangeAssignment, OriginalOpType, Return,
    UnaryOp, UnaryOpType,
};
use crate::luadec_core::{lua_file, Exception, Interval, LanguageDecompiler, PassManager, Result};

/// Lua 5.0
pub struct Lua50Decompiler;

const OP_NAMES: [&str; 35] = [
    "MOVE",
    "LOADK",
    "LOADBOOL",
    "LOADNIL",
    "GETUPVAL",
    "GETGLOBAL",
    "GETTABLE",
    "SETGLOBAL",
    "SETUPVAL",
    "SETTABLE",
    "NEWTABLE",
    "SELF",
    "ADD",
    "SUB",
    "MUL",
    "DIV",
    "POW",
    "UNM",
    "NOT",
    "CONCAT",
    "JMP",
    "EQ",
    "LT",
    "LE",
    "TEST",
    "CALL",
    "TAILCALL",
    "RETURN",
    "FORLOOP",
    "TFORLOOP",
    "TFORPREP",
    "SETLIST",
    "SETLISTTO",
    "CLOSE",
    "CLOSURE",
];

/// Translates the bytecode of one function.
struct Generator<'i, 'a> {
    ir: &'i mut Ir<'a>,
    function: &'a lua_file::Function,
    ir_function: FunctionRef,
    /// What the current instruction of the bytecode is translated to
    instructions: Vec<Instruction<'a>>,
}

impl<'a> Generator<'_, 'a> {
    fn register(&mut self, register: u32) -> Result<ExpressionRef> {
        let identifier = self.ir[self.ir_function].get_register(register)?;
        Ok(self.ir.identifier_reference(identifier))
    }

    fn registers(&mut self, registers: std::ops::Range<u32>) -> Result<Vec<ExpressionRef>> {
        registers.map(|register| self.register(register)).collect()
    }

    fn constant(&mut self, id: u32) -> Result<ExpressionRef> {
        let constant = self.function.constants.get(id as usize).ok_or_else(Exception::array_index)?;
        let constant = match constant {
            lua_file::Constant::Number(number) => ConstantType::Number(*number),
            lua_file::Constant::String(text) => ConstantType::String(text.as_deref().unwrap_or_default()),
            lua_file::Constant::Int(integer) => ConstantType::Integer(*integer),
            lua_file::Constant::Boolean(_) | lua_file::Constant::Nil => ConstantType::Nil,
        };
        Ok(self.ir.constant(constant, id as i32))
    }

    /// An operand that is either a register or a constant
    fn register_or_constant(&mut self, value: u32) -> Result<ExpressionRef> {
        if value >= 250 {
            return self.constant(value - 250);
        }
        let register = self.register(value)?;
        if let ExpressionKind::IdentifierReference { min_constant_replacement, .. } = &mut self.ir[register].kind {
            // A constant with a lower id would be in the instruction itself
            *min_constant_replacement = 261;
        }
        Ok(register)
    }

    fn assign(&mut self, left: ExpressionRef, right: ExpressionRef) {
        let assignment = self.ir.assignment(vec![left], Some(right));
        self.instructions.push(assignment);
    }

    /// Assigns to a register. The debug information may say that a local variable starts after that.
    fn assign_register(&mut self, a: u32, pc: i32, right: ExpressionKind<'a>) -> Result<()> {
        let left = self.register(a)?;
        let right = self.ir.add_expression(right)?;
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
        condition: impl FnOnce(&mut Self) -> Result<ExpressionRef>,
        killed_locals: Interval,
    ) -> Result<()> {
        let destination = self.ir_function.get_label(self.ir, destination as u32);
        let condition = condition(self)?;
        let jump = ConditionalJumpLabel::new(self.ir, destination, condition, None, killed_locals)?;
        self.instructions.push(InstructionKind::ConditionalJumpLabel(jump).into());
        Ok(())
    }

    fn function_call(&mut self, a: u32, args: Vec<ExpressionRef>) -> Result<FunctionCall> {
        Ok(FunctionCall::new(self.register(a)?, args))
    }

    /// Translates an instruction. `next` reads the instruction after it.
    fn generate(&mut self, instruction: u32, pc: &mut i32, next: &mut dyn FnMut() -> Option<u32>) -> Result<()> {
        use ExpressionKind::IdentifierReference;
        let a = instruction >> 24;
        let b = instruction >> 15 & 0x1FF;
        let c = instruction >> 6 & 0x1FF;
        let bx = instruction >> 6 & 0x3FFFF;
        let sbx = bx as i32 - 0x1FFFF;
        let i = *pc;
        let reference = |identifier| IdentifierReference { identifier, min_constant_replacement: 0 };
        let up_value = |generator: &Self| {
            let up_value = Identifier::up_value(b)?;
            if b as i32 >= generator.ir[generator.ir_function].up_value_count {
                return Err(Exception::new("Reference to unbound upvalue"));
            }
            Ok(reference(up_value))
        };
        let opcode = instruction & 0x3F;
        match opcode {
            // MOVE
            0 => {
                let right = self.ir[self.ir_function].get_register(b)?;
                self.assign_register(a, i, reference(right))?;
            }
            // LOADK
            1 => {
                let left = self.register(a)?;
                let right = self.constant(bx)?;
                self.assign(left, right);
                self.check_local(i);
            }
            // LOADBOOL
            2 => {
                let left = self.register(a)?;
                let right = self.ir.constant(ConstantType::Bool(b == 1), -1);
                self.assign(left, right);
                self.check_local(i);
                if c > 0 {
                    self.jump(i.wrapping_add(2));
                }
            }
            // LOADNIL: one assignment for each register, since the compiler fuses those that follow each other
            3 => {
                for register in a..b + 1 {
                    let left = self.register(register)?;
                    let right = self.ir.constant(ConstantType::Nil, -1);
                    self.assign(left, right);
                }
            }
            // GETUPVAL
            4 => {
                let right = up_value(self)?;
                self.assign_register(a, i, right)?;
            }
            // GETGLOBAL
            5 => self.assign_register(a, i, reference(Identifier::global(bx)?))?,
            // GETTABLE
            6 => {
                let table = self.register(b)?;
                let table_index = self.register_or_constant(c)?;
                self.assign_register(
                    a,
                    i,
                    ExpressionKind::TableAccess { table, table_index, is_self_reference: false },
                )?;
            }
            // SETGLOBAL
            7 => {
                let left = self.ir.identifier_reference(Identifier::global(bx)?);
                let right = self.register(a)?;
                self.assign(left, right);
            }
            // SETUPVAL
            8 => {
                let left = up_value(self)?;
                let left = self.ir.add_expression(left)?;
                let right = self.register(a)?;
                self.assign(left, right);
            }
            // SETTABLE
            9 => {
                let table = self.register(a)?;
                let table_index = self.register_or_constant(b)?;
                let access = ExpressionKind::TableAccess { table, table_index, is_self_reference: false };
                let left = self.ir.add_expression(access)?;
                let right = self.register_or_constant(c)?;
                self.assign(left, right);
            }
            // NEWTABLE
            10 => self.assign_register(a, i, ExpressionKind::InitializerList(InitializerList::default()))?,
            // SELF
            11 => {
                let left = self.register(a + 1)?;
                let right = self.register(b)?;
                self.assign(left, right);
                let table = self.register(b)?;
                let table_index = self.register_or_constant(c)?;
                let access = ExpressionKind::TableAccess { table, table_index, is_self_reference: true };
                let right = self.ir.add_expression(access)?;
                let left = self.register(a)?;
                self.assign(left, right);
                for assignment in &mut self.instructions {
                    assignment.self_assign_min_register = a as i32;
                }
            }
            // ADD, SUB, MUL, DIV, POW
            12..=16 => {
                let operation = match opcode {
                    12 => BinOpType::Add,
                    13 => BinOpType::Sub,
                    14 => BinOpType::Mul,
                    15 => BinOpType::Div,
                    _ => BinOpType::Pow,
                };
                let left = self.register_or_constant(b)?;
                let right = self.register_or_constant(c)?;
                self.assign_register(a, i, ExpressionKind::BinOp(BinOp::new(left, right, operation)))?;
            }
            // UNM, NOT
            17 | 18 => {
                let operation = if opcode == 17 { UnaryOpType::Negate } else { UnaryOpType::Not };
                let operand = self.register(b)?;
                self.assign_register(a, i, ExpressionKind::UnaryOp(UnaryOp::new(operand, operation)))?;
            }
            // CONCAT
            19 => {
                let expressions = self.registers(b..c + 1)?;
                self.assign_register(a, i, ExpressionKind::Concat { expressions, has_parentheses: false })?;
            }
            // JMP, TFORPREP
            20 | 30 => self.jump(i.wrapping_add(sbx + 1)),
            // EQ, LT, LE
            21..=23 => {
                let (operation, original_op) = match opcode {
                    21 if a == 0 => (BinOpType::Equal, OriginalOpType::NotApplicable),
                    21 => (BinOpType::NotEqual, OriginalOpType::NotApplicable),
                    22 => (BinOpType::LessThan, OriginalOpType::Lt),
                    _ => (BinOpType::LessEqual, OriginalOpType::Le),
                };
                self.jump_if(
                    i.wrapping_add(2),
                    |generator| {
                        let left = generator.register_or_constant(b)?;
                        let right = generator.register_or_constant(c)?;
                        generator.ir.add_expression(ExpressionKind::BinOp(BinOp {
                            original_op,
                            has_implicit_not: opcode != 21 && a != 0,
                            ..BinOp::new(left, right, operation)
                        }))
                    },
                    Interval::default(),
                )?;
            }
            // TEST. With a != b (x = y or z), R(a) := R(b) stands between this jump and the JMP after it, so they
            // aren't merged, and the condition is read as that of going on. So it is the other way round then.
            24 => {
                self.jump_if(
                    i.wrapping_add(2),
                    |generator| {
                        let operand = generator.register_or_constant(b)?;
                        if (c == 0) != (a != b) {
                            return Ok(operand);
                        }
                        generator.ir.add_expression(ExpressionKind::UnaryOp(UnaryOp::new(operand, UnaryOpType::Not)))
                    },
                    Interval::default(),
                )?;
                if a != b {
                    let left = self.register(a)?;
                    let right = self.register(b)?;
                    self.assign(left, right);
                }
            }
            // CALL, TAILCALL
            25 | 26 => {
                let args = self.registers(a + 1..a + b)?;
                let returns = match c {
                    0 => a..a + 1,
                    _ => a..a + c - 1,
                };
                let returns = self.registers(returns)?;
                let mut call = self.function_call(a, args)?;
                call.has_ambiguous_argument_count = b == 0;
                call.has_ambiguous_return_count = c == 0 && opcode == 25;
                call.begin_arg = a + 1;
                let call = self.ir.add_expression(ExpressionKind::FunctionCall(call))?;
                if opcode == 26 {
                    let ret = Return { return_expressions: vec![call], is_tail_return: true, ..Default::default() };
                    self.instructions.push(InstructionKind::Return(ret).into());
                } else {
                    let assignment = self.ir.assignment(returns, Some(call));
                    self.instructions.push(assignment);
                    self.check_local(i);
                }
            }
            // RETURN
            27 => {
                let return_expressions = self.registers(a..(a + b).saturating_sub(1).max(a))?;
                let is_ambiguous_return_count = b == 0;
                let begin_ret = if is_ambiguous_return_count { a } else { 0 };
                let ret = Return { return_expressions, begin_ret, is_ambiguous_return_count, ..Default::default() };
                self.instructions.push(InstructionKind::Return(ret).into());
            }
            // FORLOOP
            28 => {
                let left = self.register(a)?;
                let operand = self.register(a)?;
                let step = self.register(a + 2)?;
                let sum = self.ir.add_expression(ExpressionKind::BinOp(BinOp::new(operand, step, BinOpType::Add)))?;
                self.assign(left, sum);
                self.jump_if(
                    i.wrapping_add(1 + sbx),
                    |generator| {
                        let left = generator.register(a)?;
                        let right = generator.register(a + 1)?;
                        generator.ir.add_expression(ExpressionKind::BinOp(BinOp::new(
                            left,
                            right,
                            BinOpType::LoopCompare,
                        )))
                    },
                    Interval::new(a as i32, a as i32 + 3),
                )?;
            }
            // TFORLOOP
            29 => {
                let args = self.registers(a + 1..a + 3)?;
                let variables = self.registers(a + 2..a + 3 + c)?;
                let mut call = self.function_call(a, args)?;
                call.has_ambiguous_return_count = c == 0;
                let call = self.ir.add_expression(ExpressionKind::FunctionCall(call))?;
                let assignment = self.ir.assignment(variables, Some(call));
                self.instructions.push(assignment);
                self.check_local(i);
                self.jump_if(
                    i.wrapping_add(2),
                    |generator| {
                        let left = generator.register(a + 2)?;
                        let right = generator.ir.constant(ConstantType::Nil, -1);
                        generator.ir.add_expression(ExpressionKind::BinOp(BinOp::new(left, right, BinOpType::NotEqual)))
                    },
                    Interval::new(a as i32, (a + c) as i32 + 3),
                )?;
            }
            // SETLIST, SETLISTTO
            31 | 32 => {
                let count = bx % 32 + 1;
                let values = self.registers(a + 1..a + 1 + count)?;
                let table = self.register(a)?;
                let first = (bx - bx % 32 + 1) as i32;
                let indices = Interval::new(first, first + count as i32);
                let list = InstructionKind::ListRangeAssignment(ListRangeAssignment { table, indices, values });
                self.instructions
                    .push(Instruction { always_temporary_register: a as i32 + 1, ..Instruction::from(list) });
            }
            // CLOSURE
            34 => {
                let closure = self.ir[self.ir_function].lookup_closure(bx)?;
                self.assign_register(a, i, ExpressionKind::Closure(closure))?;
                if let Some(assignment) = self.instructions.last_mut() {
                    assignment.op_location = i;
                }

                // A MOVE or GETUPVAL follows for each up-value of the closure. It isn't executed but only says which
                // register or up-value it is.
                for _ in 0..self.ir[closure].up_value_count {
                    *pc = pc.wrapping_add(1);
                    let next = next();
                    let next = next.ok_or_else(|| Exception::new("Unable to read beyond the end of the stream."))?;
                    let b = next >> 15 & 0x1FF;
                    let identifier = match next & 0x3F {
                        0 => Identifier::register(b)?,
                        4 => Identifier::up_value(b)?,
                        _ => {
                            return Err(Exception::new(
                                "Expected a move or getUpValue instruction for closure upValue binding",
                            ))
                        }
                    };
                    self.instructions.push(Instruction {
                        op_location: *pc,
                        ..Instruction::from(InstructionKind::ClosureBinding(identifier))
                    });
                }
            }
            // CLOSE and anything unknown
            _ => {
                let name = OP_NAMES.get(opcode as usize).ok_or_else(Exception::array_index)?;
                self.instructions.push(InstructionKind::Placeholder(format!("{name} {a} {b} {c}")).into());
            }
        }
        Ok(())
    }
}

impl LanguageDecompiler for Lua50Decompiler {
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
            ir[closure].up_value_count = child.num_up_values.into();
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
        let mut generator = Generator { ir, function, ir_function, instructions: Vec::new() };
        let mut bytecode = function.bytecode.as_chunks().0.iter().map(|&bytes| u32::from_le_bytes(bytes));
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
        Ok(())
    }

    fn add_decompile_passes(&self, pass_manager: &mut PassManager) {
        use super::*;
        pass_manager.add_pass("apply-labels", apply_labels::run);
        pass_manager.add_pass("vararg-list-assignment", rewrite_vararg_list_assignment::run);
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

        pass_manager.add_pass("multi-assignment-propagation", multi_assignment_propagation::run);
        pass_manager.add_pass("eliminate-dead-phi-2", eliminate_dead_assignments::run);
        pass_manager.add_pass("validate-liveness-no-interference", validate_liveness_no_interference::run);
        pass_manager.add_pass("detect-loops", detect_loops::run);
        pass_manager.add_pass("detect-break-continue", structure_loop_breaks::run);
        pass_manager.add_pass("detect-two-way-conditionals", detect_two_way_conditionals::run);
        pass_manager.add_pass("simplify-if-else-follow-chain", simplify_if_else_follow_chain::run);

        pass_manager.add_pass("drop-ssa-subscripts", drop_ssa_subscripts::run);
        pass_manager.add_pass("detect-local-variables", detect_local_variables::run);
        pass_manager.add_pass("rename-local-variables", rename_variables::run);
        pass_manager.add_pass("solve-expressions", solve_expressions::run);
        pass_manager.add_pass("parenthesize", parenthesize::run);

        pass_manager.add_pass("build-ast", ast_transform::run);
        pass_manager.add_pass("remove-fallthrough-jumps", remove_fallthrough_jumps::run);
    }
}
