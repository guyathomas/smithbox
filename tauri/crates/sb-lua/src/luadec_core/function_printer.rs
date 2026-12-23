use super::ir::{
    Assignment, BinOp, BinOpType, BlockRef, Constant, ConstantType, ExpressionKind, ExpressionRef, FunctionCall,
    FunctionRef, Identifier, IdentifierType, IfStatement, InitializerList, InstructionKind, InstructionRef, Ir,
    ListRangeAssignment, NumericFor, PhiFunction, Return, UnaryOp, UnaryOpType, While,
};
use super::{Exception, Result, MAX_DEPTH};
use std::borrow::Cow;

/// A closure that stands in several places is printed several times, and a line within thousands of functions begins with
/// thousands of spaces, so the text of a damaged file can grow without end. The C# runs out of memory there.
const MAX_TEXT: usize = 256 << 20;

/// Prints a function with everything in it: as Lua source once it is a syntax tree, before that as blocks of
/// instructions.
pub struct FunctionPrinter<'i, 'a> {
    ir: &'i Ir<'a>,
    text: String,
    function_stack: Vec<FunctionRef>,
    indent_level: usize,
    depth: u32,
}

impl<'i> FunctionPrinter<'i, '_> {
    pub fn print_function(ir: &'i Ir, function: FunctionRef) -> Result<String> {
        let mut printer =
            FunctionPrinter { ir, text: String::new(), function_stack: Vec::new(), indent_level: 0, depth: 0 };
        printer.visit_function(function, None)?;
        printer.check_length()?;
        Ok(printer.text)
    }

    fn check_length(&self) -> Result<()> {
        if self.text.len() > MAX_TEXT {
            return Err(Exception::stopped("The decompiled text is too long."));
        }
        Ok(())
    }

    /// Appends text, or nothing once there is too much of it. That is an error at the end at the latest.
    fn append(&mut self, text: &str) {
        if self.text.len() <= MAX_TEXT {
            self.text.push_str(text);
        }
    }

    fn new_line(&mut self) {
        self.append("\n");
    }

    fn append_spaces(&mut self, count: usize) {
        self.append(&" ".repeat(count));
    }

    fn indent(&mut self) {
        self.append_spaces(4 * self.indent_level);
    }

    fn half_indent(&mut self) {
        self.append_spaces((4 * self.indent_level).saturating_sub(2));
    }

    /// Goes one level deeper into the tree, within limits.
    fn nested(&mut self, visit: impl FnOnce(&mut Self) -> Result<()>) -> Result<()> {
        if self.depth >= MAX_DEPTH {
            return Err(Exception::too_deep());
        }
        self.check_length()?;
        self.depth += 1;
        visit(self)?;
        self.depth -= 1;
        Ok(())
    }

    /// Appends items with ", " between them.
    fn visit_list<T>(
        &mut self,
        items: impl IntoIterator<Item = T>,
        mut visit: impl FnMut(&mut Self, T) -> Result<()>,
    ) -> Result<()> {
        for (i, item) in items.into_iter().enumerate() {
            if i > 0 {
                self.append(", ");
            }
            visit(self, item)?;
        }
        Ok(())
    }

    fn visit_function(&mut self, function: FunctionRef, name: Option<&str>) -> Result<()> {
        self.nested(|printer| {
            printer.function_stack.push(function);
            printer.visit_function_in_scope(function, name)?;
            printer.function_stack.pop();
            Ok(())
        })
    }

    fn visit_function_in_scope(&mut self, function: FunctionRef, name: Option<&str>) -> Result<()> {
        let ir = self.ir;
        let f = &ir[function];
        if f.function_id != 0 {
            self.append("function ");
            self.append(name.unwrap_or_default());
            self.append("(");
            self.visit_list(0..f.parameter_count, |printer, i| {
                printer.visit_identifier(Identifier::register(i as u32)?)
            })?;
            if f.is_varargs {
                self.append(if f.parameter_count > 0 { ", ..." } else { "..." });
            }
            self.append(")");
            self.new_line();
            self.indent_level += 1;
        }

        for warning in &f.warnings {
            self.indent();
            self.append(warning);
            self.new_line();
        }

        if !f.is_ast {
            self.visit_blocks_as_ir(function)?;
        } else if f.warnings.is_empty() {
            self.visit_basic_block(f.begin_block, false)?;
        }
        if f.function_id != 0 {
            self.indent_level -= 1;
            self.indent();
            self.append("end");
        }
        Ok(())
    }

    fn visit_blocks_as_ir(&mut self, function: FunctionRef) -> Result<()> {
        let ir = self.ir;
        let mut blocks = ir[function].block_list().to_vec();
        blocks.sort_by_key(|&block| ir[block].block_id);
        for b in blocks {
            if b == ir[function].end_block && b != ir[function].begin_block {
                continue;
            }
            let block = &ir[b];
            self.half_indent();
            self.append(&b.to_string_with_loop(ir));
            self.new_line();
            for &phi in block.phi_functions.values() {
                self.indent();
                self.visit_instruction(phi)?;
                self.new_line();
            }
            for &instruction in &block.instructions {
                if matches!(ir[instruction].kind, InstructionKind::Label(_)) {
                    self.half_indent();
                } else {
                    self.indent();
                }
                self.visit_instruction(instruction)?;
                self.new_line();
            }

            // Show where a block goes on if that isn't the next one
            if let Some(&last) = block.instructions.last() {
                let last = &ir[last];
                let goes_on = last.as_conditional_jump().is_some() || (!last.is_jump() && last.as_return().is_none());
                if goes_on {
                    let next = &ir[block.edge_true()?];
                    if next.block_id != block.block_id.wrapping_add(1) {
                        self.indent();
                        self.append(&format!("(goto {})", next.name()));
                        self.new_line();
                    }
                }
            }
        }
        Ok(())
    }

    fn visit_basic_block(&mut self, block: BlockRef, print_infinite_loop: bool) -> Result<()> {
        self.nested(|printer| printer.visit_basic_block_instructions(block, print_infinite_loop))
    }

    fn visit_basic_block_instructions(&mut self, block: BlockRef, print_infinite_loop: bool) -> Result<()> {
        let ir = self.ir;
        let block = &ir[block];
        let instruction_count = block.instructions.len();
        let (begin, count) = match (block.is_infinite_loop, print_infinite_loop) {
            (true, true) => (1, instruction_count),
            (true, false) => (0, 1),
            (false, _) => (0, instruction_count),
        };
        for j in begin..count {
            let instruction = block.instruction_at(j)?;
            // An empty line before and after anything with a closure
            if j != begin && (instruction.has_closure(ir) || block.instruction_at(j - 1)?.has_closure(ir)) {
                self.new_line();
            }
            self.indent();

            // A return or break that isn't at the end of the block needs its own scope to compile
            let kind = &ir[instruction].kind;
            let is_at_end = j + 1 == instruction_count
                || (j + 2 == instruction_count && ir[block.last()?].as_return().is_some_and(|ret| ret.is_implicit));
            if matches!(kind, InstructionKind::Return(ret) if !ret.is_implicit && !is_at_end)
                || (matches!(kind, InstructionKind::Break) && !is_at_end)
            {
                self.append("do");
                self.indent_level += 1;
                self.new_line();
                self.indent();
                self.visit_instruction(instruction)?;
                self.indent_level -= 1;
                self.new_line();
                self.indent();
                self.append("end");
            } else {
                self.visit_instruction(instruction)?;
            }

            if !matches!(kind, InstructionKind::IfStatement(_)) {
                self.new_line();
            }
        }
        Ok(())
    }

    /// Prints what comes after a loop or condition.
    fn visit_follow(&mut self, follow: Option<BlockRef>, after_new_line: bool) -> Result<()> {
        let Some(follow) = follow.filter(|&follow| self.ir[follow].has_instructions()) else { return Ok(()) };
        if after_new_line {
            self.new_line();
        }
        self.visit_basic_block(follow, false)
    }

    /// Prints a block one level further in.
    fn visit_body(&mut self, block: BlockRef, print_infinite_loop: bool) -> Result<()> {
        self.indent_level += 1;
        self.visit_basic_block(block, print_infinite_loop)?;
        self.indent_level -= 1;
        Ok(())
    }

    fn visit_instruction(&mut self, instruction: InstructionRef) -> Result<()> {
        let ir = self.ir;
        match &ir[instruction].kind {
            InstructionKind::Assignment(assignment) => self.visit_assignment(assignment)?,
            InstructionKind::Break => self.append("break"),
            InstructionKind::ClosureBinding(identifier) => {
                self.append("bind ");
                self.visit_identifier(*identifier)?;
            }
            InstructionKind::Data(_) => self.append("data"),
            InstructionKind::GenericFor(generic_for) => {
                self.append("for ");
                if let Some(iterator) = ir[generic_for.iterator].as_assignment() {
                    iterator.is_local_declaration.set(false);
                    iterator.is_generic_for_assignment.set(true);
                    self.visit_assignment(iterator)?;
                }
                self.append(" do\n");
                self.visit_body(generic_for.body, false)?;
                self.indent();
                self.append("end");
                self.visit_follow(generic_for.follow, true)?;
            }
            InstructionKind::IfStatement(if_statement) => self.visit_if_statement(if_statement)?,
            InstructionKind::JumpLabel(destination) => {
                self.append("goto ");
                self.visit_instruction(*destination)?;
            }
            InstructionKind::Jump(destination) => {
                self.append("goto ");
                self.append(&ir[*destination].name());
            }
            InstructionKind::ConditionalJumpLabel(jump) => {
                self.append("if ");
                self.visit_expression(jump.condition)?;
                self.append(" else goto ");
                self.visit_instruction(jump.destination)?;
            }
            InstructionKind::ConditionalJump { condition, destination } => {
                self.append("if ");
                self.visit_expression(*condition)?;
                self.append(" else goto ");
                self.append(&ir[*destination].name());
            }
            InstructionKind::Label(label) => self.append(&label.to_string()),
            InstructionKind::ListRangeAssignment(list) => self.visit_list_range_assignment(list)?,
            InstructionKind::NumericFor(numeric_for) => self.visit_numeric_for(numeric_for)?,
            InstructionKind::PhiFunction(phi) => self.visit_phi_function(phi)?,
            InstructionKind::Placeholder(text) => self.append(text),
            InstructionKind::Return(ret) => self.visit_return(ret)?,
            InstructionKind::While(while_loop) => self.visit_while(while_loop)?,
        }
        Ok(())
    }

    fn visit_assignment(&mut self, assignment: &Assignment) -> Result<()> {
        let ir = self.ir;
        if assignment.is_local_declaration.get() {
            self.append("local ");
        }
        if let (&[left], Some(right)) = (&assignment.left_list[..], assignment.right) {
            if let (Some(identifier), &ExpressionKind::Closure(function)) = (left.as_identifier(ir), &ir[right].kind) {
                // A local closure that captures itself has to be a "local function", since in "local f = function"
                // the f inside would be a global
                let is_recursive = || ir[function].up_value_bindings.contains(&identifier);
                if identifier.is_global() || (assignment.is_local_declaration.get() && is_recursive()) {
                    let name = self.lookup_name(identifier, self.function_stack.len())?.map(Cow::into_owned);
                    return self.visit_function(function, name.as_deref());
                }
            }
        }

        self.visit_list(&assignment.left_list, |printer, &left| printer.visit_expression(left))?;
        if let Some(right) = assignment.right {
            if !assignment.left_list.is_empty() {
                self.append(if assignment.is_generic_for_assignment.get() { " in " } else { " = " });
            }
            self.visit_expression(right)?;
        }
        Ok(())
    }

    fn visit_if_statement(&mut self, if_statement: &IfStatement) -> Result<()> {
        let ir = self.ir;
        self.append(if if_statement.is_else_if.get() { "elseif " } else { "if " });
        self.visit_expression(if_statement.condition)?;
        self.append(" then\n");
        if let Some(true_block) = if_statement.true_block {
            self.visit_body(true_block, false)?;
        }
        if let Some(false_block) = if_statement.false_block {
            let else_if = match ir[false_block].instructions[..] {
                [instruction] => match &ir[instruction].kind {
                    InstructionKind::IfStatement(inner) if inner.follow.is_none() => Some(inner),
                    _ => None,
                },
                _ => None,
            };
            if let Some(else_if) = else_if {
                else_if.is_else_if.set(true);
                self.visit_basic_block(false_block, false)?;
            } else {
                self.indent();
                self.append("else\n");
                self.visit_body(false_block, false)?;
            }
        }
        if !if_statement.is_else_if.get() {
            self.indent();
            self.append("end\n");
        }
        self.visit_follow(if_statement.follow, false)
    }

    fn visit_list_range_assignment(&mut self, list: &ListRangeAssignment) -> Result<()> {
        self.visit_list(list.indices.begin()..list.indices.end(), |printer, index| {
            printer.visit_expression(list.table)?;
            printer.append(&format!("[{index}]"));
            Ok(())
        })?;
        self.append(" = ");
        self.visit_list(&list.values, |printer, &value| printer.visit_expression(value))
    }

    fn visit_numeric_for(&mut self, numeric_for: &NumericFor) -> Result<()> {
        self.append("for ");
        if let Some(initial) = numeric_for.initial.and_then(|initial| self.ir[initial].as_assignment()) {
            initial.is_local_declaration.set(false);
            self.visit_assignment(initial)?;
        }
        self.append(", ");
        if let Some(limit) = numeric_for.limit {
            self.visit_expression(limit)?;
        }
        self.append(", ");
        self.visit_expression(numeric_for.increment)?;
        self.append(" do\n");
        self.visit_body(numeric_for.body, false)?;
        self.indent();
        self.append("end");
        self.visit_follow(numeric_for.follow, true)
    }

    fn visit_phi_function(&mut self, phi: &PhiFunction) -> Result<()> {
        self.visit_identifier(phi.left)?;
        self.append(" = phi(");
        self.visit_list(&phi.right, |printer, &right| {
            if right.is_null() {
                printer.append("undefined");
                Ok(())
            } else {
                printer.visit_identifier(right)
            }
        })?;
        self.append(")");
        Ok(())
    }

    fn visit_return(&mut self, ret: &Return) -> Result<()> {
        if ret.is_implicit {
            return Ok(());
        }
        self.append("return");
        if !ret.return_expressions.is_empty() {
            self.append(" ");
        }
        self.visit_list(&ret.return_expressions, |printer, &expression| printer.visit_expression(expression))
    }

    fn visit_while(&mut self, while_loop: &While) -> Result<()> {
        if while_loop.is_post_tested {
            self.append("repeat\n");
        } else {
            self.append("while ");
            self.visit_expression(while_loop.condition)?;
            self.append(" do\n");
        }
        self.visit_body(while_loop.body, while_loop.is_block_inlined)?;
        self.indent();
        if while_loop.is_post_tested {
            self.append("until ");
            self.visit_expression(while_loop.condition)?;
        } else {
            self.append("end");
        }
        self.visit_follow(while_loop.follow, true)
    }

    /// The name of an identifier of the function at a level of the function stack, counted from 1. An up-value has the
    /// name of its binding in the enclosing function, one level up.
    fn lookup_name(&self, mut identifier: Identifier, mut level: usize) -> Result<Option<Cow<'i, str>>> {
        let ir = self.ir;
        loop {
            let Some(&function) = level.checked_sub(1).and_then(|index| self.function_stack.get(index)) else {
                return Ok(None);
            };
            let function = &ir[function];
            match identifier.identifier_type() {
                IdentifierType::Register | IdentifierType::RenamedRegister => {
                    return Ok(function.identifier_names.get(&identifier).map(|name| name.as_str().into()));
                }
                IdentifierType::Global => {
                    let constant = function.constants.get(identifier.constant_id() as usize);
                    return match constant.ok_or_else(Exception::array_index)? {
                        super::lua_file::Constant::String(Some(name)) => Ok(Some(name.as_str().into())),
                        constant => Ok(Some(constant.to_string().into())),
                    };
                }
                IdentifierType::UpValue => {
                    let Some(&binding) = function.up_value_bindings.get(identifier.up_value_num() as usize) else {
                        return Ok(None);
                    };
                    identifier = binding;
                    level -= 1;
                }
                _ => return Ok(None),
            }
        }
    }

    fn visit_identifier(&mut self, identifier: Identifier) -> Result<()> {
        match self.lookup_name(identifier, self.function_stack.len())? {
            Some(name) => self.append(&name),
            None => self.append(&identifier.to_string()),
        }
        Ok(())
    }

    fn visit_expression(&mut self, expression: ExpressionRef) -> Result<()> {
        self.nested(|printer| match &printer.ir[expression].kind {
            ExpressionKind::Empty => Ok(()),
            ExpressionKind::Constant(constant) => {
                printer.visit_constant(constant);
                Ok(())
            }
            ExpressionKind::Closure(function) => printer.visit_function(*function, None),
            ExpressionKind::IdentifierReference { identifier, .. } => printer.visit_identifier(*identifier),
            &ExpressionKind::TableAccess { table, table_index, .. } => {
                printer.visit_expression(table)?;
                if let Some(name) = table_index.as_string(printer.ir) {
                    printer.append(".");
                    printer.append(name);
                } else {
                    printer.append("[");
                    printer.visit_expression(table_index)?;
                    printer.append("]");
                }
                Ok(())
            }
            ExpressionKind::Concat { expressions, has_parentheses } => {
                printer.visit_concat(expressions, *has_parentheses)
            }
            ExpressionKind::InitializerList(list) => printer.visit_initializer_list(list),
            ExpressionKind::BinOp(op) => printer.visit_bin_op(op),
            ExpressionKind::UnaryOp(op) => printer.visit_unary_op(op),
            ExpressionKind::FunctionCall(call) => printer.visit_function_call(call),
        })
    }

    fn visit_constant(&mut self, constant: &Constant) {
        match constant.const_type {
            ConstantType::Number(number) => self.append(&sb_params::format_f64(number)),
            ConstantType::Integer(integer) => self.append(&integer.to_string()),
            ConstantType::String(text) => {
                self.append("\"");
                self.append(text);
                self.append("\"");
            }
            ConstantType::Bool(value) => self.append(if value { "true" } else { "false" }),
            ConstantType::Varargs => self.append("..."),
            ConstantType::Nil => self.append("nil"),
        }
    }

    fn visit_concat(&mut self, expressions: &[ExpressionRef], has_parentheses: bool) -> Result<()> {
        if has_parentheses {
            self.append("(");
        }
        for (i, &expression) in expressions.iter().enumerate() {
            if i > 0 {
                self.append(" .. ");
            }
            self.visit_expression(expression)?;
        }
        if has_parentheses {
            self.append(")");
        }
        Ok(())
    }

    fn visit_initializer_list(&mut self, list: &InitializerList) -> Result<()> {
        let ir = self.ir;
        self.append("{");
        // The range that the last list element was in, since they are mostly in order
        let mut last_range = 0;
        let items = list.expressions.iter().zip(&list.assignments).enumerate();
        self.visit_list(items, |printer, (i, (&expression, &key))| {
            let ranges = &list.list_range_assignments;
            let is_in = |range: &super::Interval| range.contains(i as i32);
            if !ranges.get(last_range).is_some_and(is_in) {
                last_range = ranges.iter().position(is_in).unwrap_or(ranges.len());
            }
            if last_range == ranges.len() {
                match &ir[key].kind {
                    ExpressionKind::Constant(constant) => match constant.const_type {
                        ConstantType::Number(number) => printer.append(&format!("[{}] = ", number as i32)),
                        ConstantType::Integer(integer) => printer.append(&format!("[{}] = ", integer as i32)),
                        ConstantType::String(name) => {
                            printer.append(name);
                            printer.append(" = ");
                        }
                        _ => {}
                    },
                    _ => {
                        printer.append("[");
                        printer.visit_expression(key)?;
                        printer.append("] = ");
                    }
                }
            }
            printer.visit_expression(expression)
        })?;
        self.append("}");
        Ok(())
    }

    fn visit_bin_op(&mut self, op: &BinOp) -> Result<()> {
        let operator = match op.operation {
            BinOpType::Add => " + ",
            BinOpType::Div => " / ",
            BinOpType::FloorDiv => " // ",
            BinOpType::Mod => " % ",
            BinOpType::Mul => " * ",
            BinOpType::Pow => " ^ ",
            BinOpType::Sub => " - ",
            BinOpType::Equal => " == ",
            BinOpType::NotEqual => " ~= ",
            BinOpType::LessThan => " < ",
            BinOpType::LessEqual => " <= ",
            BinOpType::GreaterThan => " > ",
            BinOpType::GreaterEqual => " >= ",
            BinOpType::And => " and ",
            BinOpType::Or => " or ",
            BinOpType::BAnd => " & ",
            BinOpType::BOr => " | ",
            BinOpType::BxOr => " ~ ",
            BinOpType::ShiftRight => " >> ",
            BinOpType::ShiftLeft => " << ",
            BinOpType::LoopCompare => " >?= ",
        };
        if op.has_parentheses {
            self.append("(");
        }
        if op.has_implicit_not {
            self.append("not (");
        }
        self.visit_expression(op.left)?;
        self.append(operator);
        self.visit_expression(op.right)?;
        if op.has_implicit_not {
            self.append(")");
        }
        if op.has_parentheses {
            self.append(")");
        }
        Ok(())
    }

    fn visit_unary_op(&mut self, op: &UnaryOp) -> Result<()> {
        if op.has_parentheses {
            self.append("(");
        }
        self.append(match op.operation {
            UnaryOpType::Negate => "-",
            UnaryOpType::Not => "not ",
            UnaryOpType::BNot => "~",
            UnaryOpType::Length => "#",
        });
        self.visit_expression(op.expression)?;
        if op.has_parentheses {
            self.append(")");
        }
        Ok(())
    }

    fn visit_function_call(&mut self, call: &FunctionCall) -> Result<()> {
        let mut begin_arg = 0;
        let method = match self.ir[call.function].kind {
            ExpressionKind::TableAccess { table, table_index, .. } => {
                table_index.as_string(self.ir).map(|name| (table, name))
            }
            _ => None,
        };
        if let Some((table, name)) = method {
            self.visit_expression(table)?;
            if call.is_this_call {
                begin_arg = 1;
            }
            self.append(if call.is_this_call { ":" } else { "." });
            self.append(name);
        } else {
            self.visit_expression(call.function)?;
        }
        self.append("(");
        self.visit_list(call.args.iter().skip(begin_arg), |printer, &arg| printer.visit_expression(arg))?;
        self.append(")");
        Ok(())
    }
}
