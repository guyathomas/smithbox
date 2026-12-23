use super::instruction::get_list_register_range;
use super::{ExpressionRef, FunctionRef, Identifier, IdentifierSet, Ir};
use crate::luadec_core::{Exception, Interval, Result, MAX_DEPTH};
use std::collections::HashMap;

/// A computation that yields a value.
#[derive(Debug, Clone)]
pub struct Expression<'a> {
    pub kind: ExpressionKind<'a>,
    /// The registers this expression was first assigned to, before expression propagation
    pub original_assignment_registers: Interval,
    /// At least the depth of the tree below this expression
    depth: u32,
}

#[derive(Debug, Clone)]
pub enum ExpressionKind<'a> {
    /// Prints nothing
    Empty,
    Constant(Constant<'a>),
    Closure(FunctionRef),
    /// A register, up-value or global
    IdentifierReference {
        identifier: Identifier,
        /// The minimum id a constant needs to be inlined here. The compiler would have placed a lower one in the
        /// instruction itself, if it weren't part of a separate expression.
        min_constant_replacement: i32,
    },
    TableAccess {
        table: ExpressionRef,
        table_index: ExpressionRef,
        /// From a SELF instruction, so it is printed with ':'
        is_self_reference: bool,
    },
    Concat {
        expressions: Vec<ExpressionRef>,
        has_parentheses: bool,
    },
    InitializerList(InitializerList),
    BinOp(BinOp),
    UnaryOp(UnaryOp),
    FunctionCall(FunctionCall),
}

#[derive(Debug, Clone, Copy)]
pub struct Constant<'a> {
    pub const_type: ConstantType<'a>,
    /// The index in the function's constants, or -1
    pub constant_id: i32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ConstantType<'a> {
    Number(f64),
    Integer(u64),
    String(&'a str),
    Bool(bool),
    Varargs,
    Nil,
}

/// A table constructor. Both lists have the same length.
#[derive(Debug, Clone, Default)]
pub struct InitializerList {
    pub expressions: Vec<ExpressionRef>,
    /// The keys
    pub assignments: Vec<ExpressionRef>,
    /// Which of the expressions are list elements, printed without their key
    pub list_range_assignments: Vec<Interval>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinOpType {
    Add,
    Sub,
    Mul,
    Div,
    FloorDiv,
    Mod,
    Pow,
    Equal,
    NotEqual,
    LessThan,
    LessEqual,
    GreaterThan,
    GreaterEqual,
    And,
    Or,
    BAnd,
    BOr,
    BxOr,
    ShiftRight,
    ShiftLeft,
    LoopCompare,
}

/// The comparison instruction an operation comes from
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OriginalOpType {
    NotApplicable,
    Le,
    Lt,
    LeBk,
    LtBk,
}

#[derive(Debug, Clone, Copy)]
pub struct BinOp {
    pub left: ExpressionRef,
    pub right: ExpressionRef,
    pub operation: BinOpType,
    pub original_op: OriginalOpType,
    /// The compiler folds some "not" operators instead of generating an instruction. This keeps them until they can be
    /// factored out.
    pub has_implicit_not: bool,
    pub has_parentheses: bool,
    /// The result of merging two conditional blocks, which has implications on temporary registers
    pub is_merged_compound_conditional: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnaryOpType {
    Negate,
    Not,
    BNot,
    Length,
}

#[derive(Debug, Clone, Copy)]
pub struct UnaryOp {
    pub expression: ExpressionRef,
    pub operation: UnaryOpType,
    pub has_parentheses: bool,
    pub is_implicit: bool,
}

#[derive(Debug, Clone)]
pub struct FunctionCall {
    pub function: ExpressionRef,
    pub args: Vec<ExpressionRef>,
    pub begin_arg: u32,
    /// The instruction doesn't say how many values the call returns
    pub has_ambiguous_return_count: bool,
    /// The instruction doesn't say how many arguments the call has
    pub has_ambiguous_argument_count: bool,
    /// The index of the instruction that defined the function's register. Helps to decide what to inline.
    pub function_def_index: i32,
    /// Called with ':', so the first argument is implicit
    pub is_this_call: bool,
    /// Once the self argument has been replaced it is ignored, since it is no use of its own in the source
    self_replaced: bool,
}

impl<'a> Constant<'a> {
    pub fn new(const_type: ConstantType<'a>, constant_id: i32) -> Self {
        Self { const_type, constant_id }
    }

    /// The value of a number. Any other constant has 0 there.
    pub fn number(&self) -> f64 {
        match self.const_type {
            ConstantType::Number(number) => number,
            _ => 0.0,
        }
    }
}

impl BinOp {
    pub fn new(left: ExpressionRef, right: ExpressionRef, operation: BinOpType) -> Self {
        Self {
            left,
            right,
            operation,
            original_op: OriginalOpType::NotApplicable,
            has_implicit_not: false,
            has_parentheses: false,
            is_merged_compound_conditional: false,
        }
    }

    fn is_non_equality_comparison_op(&self) -> bool {
        use BinOpType::*;
        matches!(self.operation, LessThan | LessEqual | GreaterThan | GreaterEqual)
    }

    fn is_comparison_op(&self) -> bool {
        self.is_non_equality_comparison_op() || matches!(self.operation, BinOpType::Equal | BinOpType::NotEqual)
    }

    fn is_boolean_op(&self) -> bool {
        matches!(self.operation, BinOpType::And | BinOpType::Or)
    }

    fn is_conditional_op(&self) -> bool {
        self.is_comparison_op() || self.is_boolean_op()
    }

    /// Negates the operation as a single condition.
    pub fn negate_condition(&mut self) -> Result<()> {
        use BinOpType::*;
        self.operation = match self.operation {
            Equal => NotEqual,
            NotEqual => Equal,
            LessThan => GreaterEqual,
            LessEqual => GreaterThan,
            GreaterThan => LessEqual,
            GreaterEqual => LessThan,
            LoopCompare => LoopCompare,
            _ => return Err(Exception::new("Attempting to negate non-conditional binary operation")),
        };
        Ok(())
    }

    /// Negates the operation as a condition that may be made of several parts.
    pub fn negate_conditional_expression(&mut self) -> Result<()> {
        if !self.is_conditional_op() {
            return Err(Exception::new("Unexpected negation of non boolean op"));
        }
        self.has_implicit_not = !self.has_implicit_not;
        Ok(())
    }

    /// The lower the number, the higher the precedence.
    fn precedence(&self) -> i32 {
        use BinOpType::*;
        match self.operation {
            Pow => 0,
            Mul | Div | FloorDiv | Mod => 2,
            Add | Sub => 3,
            ShiftRight | ShiftLeft => 4,
            BAnd => 5,
            BxOr => 6,
            BOr => 7,
            Equal | NotEqual | LessThan | LessEqual | GreaterThan | GreaterEqual | LoopCompare => 8,
            And => 9,
            Or => 10,
        }
    }
}

impl UnaryOp {
    pub fn new(expression: ExpressionRef, operation: UnaryOpType) -> Self {
        Self { expression, operation, has_parentheses: false, is_implicit: false }
    }
}

impl FunctionCall {
    pub fn new(function: ExpressionRef, args: Vec<ExpressionRef>) -> Self {
        Self {
            function,
            args,
            begin_arg: 0,
            has_ambiguous_return_count: false,
            has_ambiguous_argument_count: false,
            function_def_index: -1,
            is_this_call: false,
            self_replaced: false,
        }
    }

    fn first_arg(&self) -> usize {
        self.self_replaced.into()
    }

    /// The arguments without a replaced self argument
    fn used_args(&self) -> &[ExpressionRef] {
        self.args.get(self.first_arg()..).unwrap_or_default()
    }
}

/// A use of a register within an expression or instruction.
#[derive(Debug, Clone, Copy)]
pub struct Use {
    pub identifier: Identifier,
    /// Whether it is an operand of a binary operation
    pub in_bin_op: bool,
}

/// The lower of two constant ids, where -1 is none.
fn lowest_id(left: i32, right: i32) -> i32 {
    match (left, right) {
        (-1, id) | (id, -1) => id,
        _ => left.min(right),
    }
}

impl<'a> Ir<'a> {
    /// Adds an expression. Fails if the tree gets too deep.
    pub fn add_expression(&mut self, kind: ExpressionKind<'a>) -> Result<ExpressionRef> {
        use ExpressionKind::*;
        let depth = |expression: &ExpressionRef| self[*expression].depth;
        let below = match &kind {
            Empty | Constant(_) | Closure(_) | IdentifierReference { .. } => 0,
            TableAccess { table, table_index, .. } => depth(table).max(depth(table_index)),
            Concat { expressions, .. } => expressions.iter().map(depth).max().unwrap_or(0),
            InitializerList(list) => list.expressions.iter().chain(&list.assignments).map(depth).max().unwrap_or(0),
            BinOp(op) => depth(&op.left).max(depth(&op.right)),
            UnaryOp(op) => depth(&op.expression),
            FunctionCall(call) => call.args.iter().map(depth).max().unwrap_or(0).max(depth(&call.function)),
        };
        if below >= MAX_DEPTH {
            return Err(Exception::too_deep());
        }
        Ok(self.push_expression(Expression {
            kind,
            original_assignment_registers: Interval::default(),
            depth: below + 1,
        }))
    }

    pub fn identifier_reference(&mut self, identifier: Identifier) -> ExpressionRef {
        self.push_expression(Expression {
            kind: ExpressionKind::IdentifierReference { identifier, min_constant_replacement: 0 },
            original_assignment_registers: Interval::default(),
            depth: 1,
        })
    }

    pub fn constant(&mut self, const_type: ConstantType<'a>, constant_id: i32) -> ExpressionRef {
        self.push_expression(Expression {
            kind: ExpressionKind::Constant(Constant { const_type, constant_id }),
            original_assignment_registers: Interval::default(),
            depth: 1,
        })
    }

    /// Notes that a child of an expression has changed.
    fn update_depth(&mut self, expression: ExpressionRef, child: ExpressionRef) -> Result<()> {
        let below = self[child].depth;
        if below >= MAX_DEPTH {
            return Err(Exception::too_deep());
        }
        let expression = &mut self[expression];
        expression.depth = expression.depth.max(below + 1);
        Ok(())
    }

    pub fn add_table_element(&mut self, list: ExpressionRef, key: ExpressionRef, value: ExpressionRef) -> Result<()> {
        if let ExpressionKind::InitializerList(list) = &mut self[list].kind {
            list.assignments.push(key);
            list.expressions.push(value);
        }
        self.update_depth(list, key)?;
        self.update_depth(list, value)
    }

    pub fn add_list_range(&mut self, list: ExpressionRef, range: Interval, values: &[ExpressionRef]) -> Result<()> {
        for &value in values {
            self.update_depth(list, value)?;
        }
        let keys: Vec<_> =
            (range.begin()..range.end()).map(|i| self.constant(ConstantType::Number(i.into()), -1)).collect();
        if let ExpressionKind::InitializerList(list) = &mut self[list].kind {
            let begin = list.expressions.len() as i32;
            list.list_range_assignments.push(Interval::new(begin, begin + values.len() as i32));
            list.expressions.extend(values);
            list.assignments.extend(keys);
        }
        Ok(())
    }
}

impl ExpressionRef {
    /// The identifier, if the expression is a reference to one
    pub fn as_identifier(self, ir: &Ir) -> Option<Identifier> {
        match ir[self].kind {
            ExpressionKind::IdentifierReference { identifier, .. } => Some(identifier),
            _ => None,
        }
    }

    /// The register, if the expression is a reference to one
    pub fn as_register(self, ir: &Ir) -> Option<Identifier> {
        self.as_identifier(ir).filter(|identifier| identifier.is_register())
    }

    pub fn set_identifier(self, ir: &mut Ir, new_identifier: Identifier) {
        if let ExpressionKind::IdentifierReference { identifier, .. } = &mut ir[self].kind {
            *identifier = new_identifier;
        }
    }

    pub fn as_bin_op<'i>(self, ir: &'i Ir) -> Option<&'i BinOp> {
        match &ir[self].kind {
            ExpressionKind::BinOp(op) => Some(op),
            _ => None,
        }
    }

    pub fn as_bin_op_mut<'i>(self, ir: &'i mut Ir) -> Option<&'i mut BinOp> {
        match &mut ir[self].kind {
            ExpressionKind::BinOp(op) => Some(op),
            _ => None,
        }
    }

    /// The register that this is a reference to, or the table of this access (`IAssignable.RegisterBase`)
    pub fn register_base(self, ir: &Ir) -> Option<Identifier> {
        match ir[self].kind {
            ExpressionKind::TableAccess { table, .. } => table.as_register(ir),
            _ => self.as_register(ir),
        }
    }

    pub fn is_function_call(self, ir: &Ir) -> bool {
        matches!(ir[self].kind, ExpressionKind::FunctionCall(_))
    }

    pub fn get_used_registers(self, ir: &Ir, uses: &mut IdentifierSet) {
        use ExpressionKind::*;
        match &ir[self].kind {
            Empty | Constant(_) => {}
            Closure(function) => {
                uses.union_with(ir[*function].up_value_bindings.iter().copied().filter(|b| b.is_register()));
            }
            IdentifierReference { identifier, .. } => {
                if identifier.is_register() {
                    uses.insert(*identifier);
                }
            }
            TableAccess { table, table_index, .. } => {
                table.get_used_registers(ir, uses);
                table_index.get_used_registers(ir, uses);
            }
            Concat { expressions, .. } => {
                for expression in expressions {
                    expression.get_used_registers(ir, uses);
                }
            }
            InitializerList(list) => {
                for expression in list.expressions.iter().chain(&list.assignments) {
                    expression.get_used_registers(ir, uses);
                }
            }
            BinOp(op) => {
                op.left.get_used_registers(ir, uses);
                op.right.get_used_registers(ir, uses);
            }
            UnaryOp(op) => op.expression.get_used_registers(ir, uses),
            FunctionCall(call) => {
                for arg in call.used_args() {
                    arg.get_used_registers(ir, uses);
                }
                call.function.get_used_registers(ir, uses);
            }
        }
    }

    /// The range of registers used here that may be temporary ones: the highest contiguous range in the order the
    /// compiler uses them.
    pub fn get_temporary_register_range(self, ir: &Ir) -> Interval {
        use ExpressionKind::*;
        let mut temporaries = Interval::default();
        match &ir[self].kind {
            Empty | Constant(_) | Closure(_) => {}
            IdentifierReference { identifier, .. } => {
                if identifier.is_register() {
                    temporaries = Interval::single(identifier.reg_num() as i32);
                }
            }
            TableAccess { table, table_index, .. } => {
                let (table_original, table) = table.get_register_ranges(ir);
                let (index_original, index) = table_index.get_register_ranges(ir);
                temporaries.add_to_temporary_register_range(table_original, false);
                temporaries.add_to_temporary_register_range(index_original, false);
                temporaries.merge_temporary_register_range(table);
                temporaries.merge_temporary_register_range(index);
            }
            Concat { expressions, .. } => temporaries = get_list_register_range(ir, expressions),
            InitializerList(list) => {
                for (assignment, expression) in list.assignments.iter().zip(&list.expressions) {
                    temporaries.merge_temporary_register_range(assignment.get_temporary_register_range(ir));
                    temporaries.merge_temporary_register_range(expression.get_temporary_register_range(ir));
                }
            }
            BinOp(op) => {
                let mut left = op.left.get_register_ranges(ir);
                let mut right = op.right.get_register_ranges(ir);

                // The compiler may have swapped the arguments of a comparison, so take the lowest interval first
                if op.is_non_equality_comparison_op()
                    && left.0.count() > 0
                    && right.0.count() > 0
                    && right.0.begin() < left.0.begin()
                {
                    std::mem::swap(&mut left, &mut right);
                }

                // The right side of a compound conditional has no temporaries left and should be ignored
                temporaries.add_to_temporary_register_range(left.0, false);
                temporaries.add_to_temporary_register_range(right.0, op.is_merged_compound_conditional);
                temporaries.merge_temporary_register_range(left.1);
                temporaries.merge_temporary_register_range(right.1);
            }
            UnaryOp(op) => {
                let (original, range) = op.expression.get_register_ranges(ir);
                temporaries.add_to_temporary_register_range(original, false);
                temporaries.merge_temporary_register_range(range);
            }
            FunctionCall(call) => {
                let (function_original, function) = call.function.get_register_ranges(ir);
                let args: Vec<_> = call.args.iter().map(|arg| arg.get_register_ranges(ir)).collect();
                temporaries.add_to_temporary_register_range(function_original, false);
                for &(original, _) in &args {
                    temporaries.add_to_temporary_register_range(original, false);
                }
                temporaries.merge_temporary_register_range(function);
                for &(_, range) in args.iter().skip(call.first_arg()) {
                    temporaries.merge_temporary_register_range(range);
                }
            }
        }
        temporaries
    }

    /// `GetOriginalUseRegisters`, the temporary registers discounting any inlining, and `GetTemporaryRegisterRange`. The
    /// C# computes the second one again for the first, at every level of the tree.
    pub(super) fn get_register_ranges(self, ir: &Ir) -> (Interval, Interval) {
        let temporary = self.get_temporary_register_range(ir);
        let original = ir[self].original_assignment_registers;
        (if original.count() == 0 { temporary } else { original }, temporary)
    }

    pub fn rename_uses(self, ir: &mut Ir, original: Identifier, new_identifier: Identifier) {
        use ExpressionKind::*;
        match &mut ir[self].kind {
            Empty | Constant(_) => {}
            &mut Closure(function) => {
                for binding in &mut ir[function].up_value_bindings {
                    if *binding == original {
                        *binding = new_identifier;
                    }
                }
            }
            IdentifierReference { identifier, .. } => {
                if *identifier == original {
                    *identifier = new_identifier;
                }
            }
            &mut TableAccess { table, table_index, .. } => {
                table.rename_uses(ir, original, new_identifier);
                table_index.rename_uses(ir, original, new_identifier);
            }
            Concat { .. } | InitializerList(_) | FunctionCall(_) => {
                let mut index = 0;
                while let Some(child) = self.used_child(ir, index) {
                    child.rename_uses(ir, original, new_identifier);
                    index += 1;
                }
            }
            &mut BinOp(op) => {
                op.left.rename_uses(ir, original, new_identifier);
                op.right.rename_uses(ir, original, new_identifier);
            }
            &mut UnaryOp(op) => op.expression.rename_uses(ir, original, new_identifier),
        }
    }

    /// The children of an expression with a list of them, in the order `RenameUses` has
    fn used_child(self, ir: &Ir, index: usize) -> Option<ExpressionRef> {
        match &ir[self].kind {
            ExpressionKind::Concat { expressions, .. } => expressions.get(index).copied(),
            ExpressionKind::InitializerList(list) => list
                .expressions
                .get(index)
                .or_else(|| list.assignments.get(index.checked_sub(list.expressions.len())?))
                .copied(),
            ExpressionKind::FunctionCall(call) => match index {
                0 => Some(call.function),
                _ => call.used_args().get(index - 1).copied(),
            },
            _ => None,
        }
    }

    /// Fails if an expression contains itself. That can happen when it stands in several places (Havok Script) and one of
    /// them is within a value that is moved to another. The C# overflows its stack then. Also fails if there are far too
    /// many expressions in this one, counting each as often as it stands there, which can double with each move.
    pub fn check_tree(self, ir: &Ir) -> Result<()> {
        use ExpressionKind::*;
        let children = |expression: Self| match &ir[expression].kind {
            Empty | Constant(_) | Closure(_) | IdentifierReference { .. } => Vec::new(),
            &TableAccess { table, table_index, .. } => vec![table, table_index],
            Concat { expressions, .. } => expressions.clone(),
            InitializerList(list) => [&list.expressions[..], &list.assignments].concat(),
            BinOp(op) => vec![op.left, op.right],
            UnaryOp(op) => vec![op.expression],
            FunctionCall(call) => [&[call.function], &call.args[..]].concat(),
        };
        let max_size = ir.expressions.len().max(100_000);
        // The size of each expression found so far, or none if it is on the way to the current one
        let mut found = HashMap::from([(self, None)]);
        let mut stack = vec![(self, children(self), 1)];
        while let Some((expression, rest, size)) = stack.last_mut() {
            if *size > max_size {
                return Err(Exception::stopped("The function is too large."));
            }
            let Some(child) = rest.pop() else {
                let size = *size;
                found.insert(*expression, Some(size));
                stack.pop();
                if let Some((_, _, parent_size)) = stack.last_mut() {
                    *parent_size += size;
                }
                continue;
            };
            match found.get(&child) {
                Some(Some(child_size)) => *size += child_size,
                None if stack.len() < MAX_DEPTH as usize => {
                    found.insert(child, None);
                    stack.push((child, children(child), 1));
                }
                _ => return Err(Exception::too_deep()),
            }
        }
        Ok(())
    }

    pub(super) fn should_replace(self, ir: &Ir, original: Identifier, replacement: ExpressionRef) -> bool {
        let ExpressionKind::IdentifierReference { identifier, min_constant_replacement } = ir[self].kind else {
            return false;
        };
        if let ExpressionKind::Constant(constant) = ir[replacement].kind {
            if constant.constant_id < min_constant_replacement && constant.constant_id != -1 {
                return false;
            }
        }
        identifier == original
    }

    /// Replaces the uses of an identifier with an expression. Which of them, and that it often stops after the first,
    /// is as in the C#.
    pub fn replace_uses(self, ir: &mut Ir, original: Identifier, sub: ExpressionRef) -> Result<bool> {
        use ExpressionKind::*;
        match &ir[self].kind {
            Empty | Constant(_) | Closure(_) => Ok(false),
            IdentifierReference { identifier, .. } => {
                if *identifier != original {
                    return Ok(false);
                }
                let Some(identifier) = sub.as_identifier(ir) else { return Ok(false) };
                self.set_identifier(ir, identifier);
                Ok(true)
            }
            &TableAccess { table, table_index, .. } => {
                let mut changed = self.replace_child(ir, original, sub, table_index, false, |kind| match kind {
                    TableAccess { table_index, .. } => Some(table_index),
                    _ => None,
                })?;

                // Don't substitute in initializer lists
                if matches!(ir[sub].kind, InitializerList(_)) {
                    return Ok(changed);
                }

                changed = self.replace_child(ir, original, sub, table, changed, |kind| match kind {
                    TableAccess { table, .. } => Some(table),
                    _ => None,
                })?;
                Ok(changed)
            }
            Concat { expressions, .. } => {
                let mut replaced = false;
                for (i, expression) in expressions.clone().into_iter().enumerate() {
                    replaced = self.replace_child(ir, original, sub, expression, replaced, |kind| match kind {
                        Concat { expressions, .. } => expressions.get_mut(i),
                        _ => None,
                    })?;
                }
                Ok(replaced)
            }
            InitializerList(list) => {
                let mut replaced = false;
                let pairs: Vec<_> = list.assignments.iter().copied().zip(list.expressions.iter().copied()).collect();
                for (i, (assignment, expression)) in pairs.into_iter().enumerate() {
                    replaced = self.replace_child(ir, original, sub, assignment, replaced, |kind| match kind {
                        InitializerList(list) => list.assignments.get_mut(i),
                        _ => None,
                    })?;
                    replaced = self.replace_child(ir, original, sub, expression, replaced, |kind| match kind {
                        InitializerList(list) => list.expressions.get_mut(i),
                        _ => None,
                    })?;
                }
                Ok(replaced)
            }
            &BinOp(op) => {
                let mut replaced = self.replace_child(ir, original, sub, op.left, false, |kind| match kind {
                    BinOp(op) => Some(&mut op.left),
                    _ => None,
                })?;

                // Don't perform replacements on the right side if it's been merged in
                if op.is_merged_compound_conditional {
                    return Ok(replaced);
                }

                replaced = self.replace_child(ir, original, sub, op.right, replaced, |kind| match kind {
                    BinOp(op) => Some(&mut op.right),
                    _ => None,
                })?;
                Ok(replaced)
            }
            &UnaryOp(op) => self.replace_child(ir, original, sub, op.expression, false, |kind| match kind {
                UnaryOp(op) => Some(&mut op.expression),
                _ => None,
            }),
            FunctionCall(_) => self.replace_uses_in_call(ir, original, sub),
        }
    }

    /// Replaces a child if it is the identifier, or else looks for it in the child unless something has been replaced
    /// already. Returns whether anything has been replaced so far.
    fn replace_child(
        self,
        ir: &mut Ir,
        original: Identifier,
        sub: ExpressionRef,
        child: ExpressionRef,
        replaced: bool,
        place: impl for<'e> Fn(&'e mut ExpressionKind) -> Option<&'e mut ExpressionRef>,
    ) -> Result<bool> {
        if child.should_replace(ir, original, sub) {
            if let Some(place) = place(&mut ir[self].kind) {
                *place = sub;
            }
            ir.update_depth(self, sub)?;
            return Ok(true);
        }
        if replaced {
            return Ok(true);
        }
        let replaced = child.replace_uses(ir, original, sub)?;
        if replaced {
            ir.update_depth(self, child)?;
        }
        Ok(replaced)
    }

    fn replace_uses_in_call(self, ir: &mut Ir, original: Identifier, sub: ExpressionRef) -> Result<bool> {
        let call = |ir: &Ir| match &ir[self].kind {
            ExpressionKind::FunctionCall(call) => Some((call.function, call.first_arg(), call.is_this_call)),
            _ => None,
        };
        let Some((function, _, _)) = call(ir) else { return Ok(false) };
        let (can_be_called, is_self_reference) = match ir[sub].kind {
            ExpressionKind::TableAccess { is_self_reference, .. } => (true, is_self_reference),
            ExpressionKind::IdentifierReference { .. }
            | ExpressionKind::Constant(_)
            | ExpressionKind::FunctionCall(_) => (true, false),
            _ => (false, false),
        };
        let mut replaced;
        if function.should_replace(ir, original, sub) && can_be_called {
            if let ExpressionKind::FunctionCall(call) = &mut ir[self].kind {
                call.is_this_call |= is_self_reference;
                call.function = sub;
            }
            ir.update_depth(self, sub)?;
            replaced = true;
        } else {
            replaced = function.replace_uses(ir, original, sub)?;
            if replaced {
                ir.update_depth(self, function)?;
            }
        }

        let Some((_, first_arg, is_this_call)) = call(ir) else { return Ok(replaced) };
        let mut i = first_arg;
        loop {
            let arg = match &ir[self].kind {
                ExpressionKind::FunctionCall(call) => call.args.get(i).copied(),
                _ => None,
            };
            let Some(arg) = arg else { return Ok(replaced) };
            let is_self = i == 0 && is_this_call && arg.should_replace(ir, original, sub);
            replaced = self.replace_child(ir, original, sub, arg, replaced, |kind| match kind {
                ExpressionKind::FunctionCall(call) => call.args.get_mut(i),
                _ => None,
            })?;
            if is_self {
                if let ExpressionKind::FunctionCall(call) = &mut ir[self].kind {
                    call.self_replaced = true;
                }
            }
            i += 1;
        }
    }

    pub fn use_count(self, ir: &Ir, identifier: Identifier) -> i32 {
        use ExpressionKind::*;
        let sum = |expressions: &[ExpressionRef]| -> i32 {
            expressions.iter().map(|expression| expression.use_count(ir, identifier)).sum()
        };
        match &ir[self].kind {
            Empty | Constant(_) => 0,
            // Twice the count makes sure that the identifier becomes a local and isn't inlined
            Closure(function) => {
                ir[*function].up_value_bindings.iter().filter(|&&binding| binding == identifier).count() as i32 * 2
            }
            IdentifierReference { identifier: own, .. } => (*own == identifier).into(),
            TableAccess { table, table_index, .. } => {
                table_index.use_count(ir, identifier) + table.use_count(ir, identifier)
            }
            Concat { expressions, .. } => sum(expressions),
            InitializerList(list) => sum(&list.assignments) + sum(&list.expressions),
            BinOp(op) => op.left.use_count(ir, identifier) + op.right.use_count(ir, identifier),
            UnaryOp(op) => op.expression.use_count(ir, identifier),
            FunctionCall(call) => call.function.use_count(ir, identifier) + sum(call.used_args()),
        }
    }

    pub fn get_lowest_constant_id(self, ir: &Ir) -> i32 {
        use ExpressionKind::*;
        let lowest = |expressions: &[ExpressionRef]| {
            expressions.iter().fold(-1, |id, expression| lowest_id(id, expression.get_lowest_constant_id(ir)))
        };
        match &ir[self].kind {
            Empty | Closure(_) => -1,
            Constant(constant) => constant.constant_id,
            IdentifierReference { identifier, .. } => {
                if identifier.is_global() {
                    identifier.constant_id() as i32
                } else {
                    0
                }
            }
            TableAccess { table, table_index, .. } => {
                lowest_id(table.get_lowest_constant_id(ir), table_index.get_lowest_constant_id(ir))
            }
            Concat { expressions, .. } => lowest(expressions),
            InitializerList(list) => lowest_id(lowest(&list.assignments), lowest(&list.expressions)),
            BinOp(op) => lowest_id(op.left.get_lowest_constant_id(ir), op.right.get_lowest_constant_id(ir)),
            UnaryOp(op) => op.expression.get_lowest_constant_id(ir),
            FunctionCall(call) => lowest_id(call.function.get_lowest_constant_id(ir), lowest(call.used_args())),
        }
    }

    /// `HasClosure`
    pub fn has_closure(self, ir: &Ir) -> bool {
        use ExpressionKind::*;
        let any = |expressions: &[ExpressionRef]| expressions.iter().any(|expression| expression.has_closure(ir));
        match &ir[self].kind {
            Empty | Constant(_) | IdentifierReference { .. } => false,
            Closure(_) => true,
            TableAccess { table, table_index, .. } => table.has_closure(ir) || table_index.has_closure(ir),
            Concat { expressions, .. } => any(expressions),
            InitializerList(list) => any(&list.assignments) || any(&list.expressions),
            BinOp(op) => op.left.has_closure(ir) || op.right.has_closure(ir),
            UnaryOp(op) => op.expression.has_closure(ir),
            FunctionCall(call) => any(call.used_args()) || call.function.has_closure(ir),
        }
    }

    /// Collects the uses in the order the compiler generated them (`IterateUses`).
    pub(super) fn iterate_uses(self, ir: &Ir, uses: &mut Vec<Use>) {
        use ExpressionKind::*;
        let mut visit = |child: ExpressionRef, in_bin_op: bool| child.iterate_uses_successor(ir, in_bin_op, uses);
        match &ir[self].kind {
            Empty | Constant(_) | Closure(_) | IdentifierReference { .. } => {}
            TableAccess { table, table_index, .. } => {
                visit(*table, false);
                visit(*table_index, false);
            }
            Concat { expressions, .. } => expressions.iter().for_each(|&expression| visit(expression, false)),
            InitializerList(list) => {
                for (&assignment, &expression) in list.assignments.iter().zip(&list.expressions) {
                    visit(assignment, false);
                    visit(expression, false);
                }
            }
            BinOp(op) => {
                visit(op.left, true);
                visit(op.right, true);
            }
            UnaryOp(op) => visit(op.expression, false),
            FunctionCall(call) => {
                visit(call.function, false);
                call.used_args().iter().for_each(|&arg| visit(arg, false));
            }
        }
    }

    pub(super) fn iterate_uses_successor(self, ir: &Ir, in_bin_op: bool, uses: &mut Vec<Use>) {
        match self.as_register(ir) {
            Some(identifier) => uses.push(Use { identifier, in_bin_op }),
            None => self.iterate_uses(ir, uses),
        }
    }

    /// The precedence of an operator
    fn precedence(self, ir: &Ir) -> Option<i32> {
        match &ir[self].kind {
            ExpressionKind::Concat { .. } => Some(4),
            ExpressionKind::BinOp(op) => Some(op.precedence()),
            ExpressionKind::UnaryOp(_) => Some(1),
            _ => None,
        }
    }

    fn set_has_parentheses(self, ir: &mut Ir) {
        match &mut ir[self].kind {
            ExpressionKind::Concat { has_parentheses, .. } => *has_parentheses = true,
            ExpressionKind::BinOp(op) => op.has_parentheses = true,
            ExpressionKind::UnaryOp(op) => op.has_parentheses = true,
            _ => {}
        }
    }

    /// Adds the parentheses that the precedence of the operators needs.
    pub fn parenthesize(self, ir: &mut Ir) {
        use ExpressionKind::*;
        match &ir[self].kind {
            Empty | Constant(_) | Closure(_) | IdentifierReference { .. } => {}
            &TableAccess { table, table_index, .. } => {
                table.parenthesize(ir);
                table_index.parenthesize(ir);
            }
            // The operands themselves are left as they are
            Concat { expressions, .. } => {
                for expression in expressions.clone() {
                    if expression.precedence(ir).is_some_and(|precedence| precedence > 4) {
                        expression.set_has_parentheses(ir);
                    }
                }
            }
            InitializerList(list) => {
                for expression in list.expressions.clone() {
                    expression.parenthesize(ir);
                }
            }
            &BinOp(op) => self.parenthesize_bin_op(ir, op),
            &UnaryOp(op) => {
                if op.expression.precedence(ir).is_some_and(|precedence| precedence > 1) {
                    op.expression.set_has_parentheses(ir);
                }
                op.expression.parenthesize(ir);
            }
            FunctionCall(call) => {
                let function = call.function;
                let args = call.args.clone();
                function.parenthesize(ir);
                for arg in args {
                    arg.parenthesize(ir);
                }

                // ':' and '.' have a higher precedence than any operator
                if let &TableAccess { table, table_index, .. } = &ir[function].kind {
                    if table_index.as_string(ir).is_some() && table.precedence(ir).is_some() {
                        table.set_has_parentheses(ir);
                    }
                }
            }
        }
    }

    fn parenthesize_bin_op(self, ir: &mut Ir, mut op: BinOp) {
        // If left has a lower precedence than this op, then add parentheses to evaluate it first. If the right side
        // is of equal precedence, then we also need to insert parentheses.
        let precedence = op.precedence();
        if op.left.precedence(ir).is_some_and(|left| left > precedence) {
            op.left.set_has_parentheses(ir);
        }
        if op
            .right
            .precedence(ir)
            .is_some_and(|right| right > precedence || (right == precedence && !op.is_conditional_op()))
        {
            op.right.set_has_parentheses(ir);
        }

        // If we're a comparison op, we may need to swap the left and right if they both refer to constants, or if they
        // both were temporary registers with the left register being greater than the right one. This indicates that
        // the Lua compiler swapped the operands when emitting the op, and we must swap back in the source code.
        if op.is_non_equality_comparison_op() {
            let left_const_id = op.left.get_lowest_constant_id(ir);
            let right_const_id = op.right.get_lowest_constant_id(ir);
            let left = ir[op.left].original_assignment_registers;
            let right = ir[op.right].original_assignment_registers;
            if (left_const_id != -1
                && right_const_id != -1
                && left_const_id > right_const_id
                && (left.count() == 0 || right.count() == 0))
                || (left.count() > 0 && right.count() > 0 && left.begin() > right.begin())
            {
                op = BinOp {
                    left: op.right,
                    right: op.left,
                    operation: match op.operation {
                        BinOpType::LessThan => BinOpType::GreaterThan,
                        BinOpType::GreaterThan => BinOpType::LessThan,
                        BinOpType::LessEqual => BinOpType::GreaterEqual,
                        BinOpType::GreaterEqual => BinOpType::LessEqual,
                        operation => operation,
                    },
                    ..op
                };
                ir[self].kind = ExpressionKind::BinOp(op);
            }
        }

        op.left.parenthesize(ir);
        op.right.parenthesize(ir);
    }

    /// The text, if the expression is a string constant
    pub fn as_string<'a>(self, ir: &Ir<'a>) -> Option<&'a str> {
        match ir[self].kind {
            ExpressionKind::Constant(Constant { const_type: ConstantType::String(text), .. }) => Some(text),
            _ => None,
        }
    }

    /// `NegateConditionalExpression` of a binary or unary operation. Anything else stays as it is.
    pub fn negate_conditional_expression(self, ir: &mut Ir) -> Result<()> {
        match ir[self].kind {
            ExpressionKind::BinOp(ref mut op) => op.negate_conditional_expression(),
            ExpressionKind::UnaryOp(op) => match op.expression.as_bin_op_mut(ir) {
                Some(inner) if op.operation == UnaryOpType::Not => inner.negate_conditional_expression(),
                _ => Err(Exception::new("Attempting to negate non-not expression")),
            },
            _ => Ok(()),
        }
    }

    fn is_not_op(self, ir: &Ir) -> bool {
        matches!(ir[self].kind, ExpressionKind::UnaryOp(UnaryOp { operation: UnaryOpType::Not, .. }))
    }

    fn is_conditional_op(self, ir: &Ir) -> bool {
        self.as_bin_op(ir).is_some_and(BinOp::is_conditional_op) || self.is_not_op(ir)
    }

    /// Applies or factors out implicit "nots", so that the text compiles to the same instructions as the bytecode has.
    pub fn solve_conditional_expression(self, ir: &mut Ir, mut negated: bool) -> Result<()> {
        let mut op = match ir[self].kind {
            ExpressionKind::BinOp(op) => op,
            // Explicit nots are always emitted, so pass through
            ExpressionKind::UnaryOp(op) if op.operation == UnaryOpType::Not => {
                return op.expression.solve_conditional_expression(ir, negated)
            }
            _ => return Ok(()),
        };
        if !op.is_conditional_op() {
            return Ok(());
        }

        // Whether DeMorgan's law can be used on the operands
        let is_valid = |ir: &Ir, op: &BinOp| {
            [op.left, op.right].into_iter().any(|operand| match ir[operand].kind {
                ExpressionKind::BinOp(_) => true,
                ExpressionKind::UnaryOp(op) => op.is_implicit,
                _ => false,
            })
        };
        // Takes the nots out of an operand
        let negate_operand = |ir: &mut Ir, operand: ExpressionRef, clear: bool| match &mut ir[operand].kind {
            ExpressionKind::BinOp(op) => {
                op.has_implicit_not = !clear && !op.has_implicit_not;
                operand
            }
            ExpressionKind::UnaryOp(op) => op.expression,
            _ => operand,
        };
        let swap_and_or =
            |operation: BinOpType| if operation == BinOpType::And { BinOpType::Or } else { BinOpType::And };

        // The first thing we need to do is if we have an implicit not try to eliminate it by applying a transform
        if op.has_implicit_not && matches!(op.operation, BinOpType::Equal | BinOpType::NotEqual) {
            // Comparison op negation is trivial
            op.negate_condition()?;
            op.has_implicit_not = false;
        } else if op.has_implicit_not
            && op.is_boolean_op()
            && op.left.is_conditional_op(ir)
            && op.right.is_conditional_op(ir)
            && is_valid(ir, &op)
        {
            // not (a and b) -> not a or not b
            // not (a or b) -> not a and not b
            op.left = negate_operand(ir, op.left, false);
            op.right = negate_operand(ir, op.right, false);
            op.operation = swap_and_or(op.operation);
            op.has_implicit_not = false;
        }
        ir[self].kind = ExpressionKind::BinOp(op);

        // If we have an unresolved implicit not, flip the negated flag
        negated ^= op.has_implicit_not;
        let negated_left = if op.operation == BinOpType::Or { !negated } else { negated };

        // Process the children if they are conditional expressions as well
        if op.left.is_conditional_op(ir) {
            op.left.solve_conditional_expression(ir, negated_left)?;
        }
        if op.right.is_conditional_op(ir) {
            op.right.solve_conditional_expression(ir, negated)?;
        }

        // If we are a boolean op, see if child expressions now have an implicit not that can be factored out
        let has_not = |ir: &Ir, operand: ExpressionRef| {
            operand.as_bin_op(ir).is_some_and(|op| op.is_conditional_op() && op.has_implicit_not)
                || operand.is_not_op(ir)
        };
        if op.is_boolean_op() && has_not(ir, op.left) && has_not(ir, op.right) && is_valid(ir, &op) {
            op.left = negate_operand(ir, op.left, true);
            op.right = negate_operand(ir, op.right, true);
            op.operation = swap_and_or(op.operation);
            op.has_implicit_not = true;
            ir[self].kind = ExpressionKind::BinOp(op);
        }
        Ok(())
    }
}
