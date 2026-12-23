use super::expression::Use;
use super::{
    BlockRef, ConstantType, ExpressionKind, ExpressionRef, FunctionRef, Identifier, IdentifierSet, InstructionRef, Ir,
};
use crate::luadec_core::{lua_file, Interval, Result};
use std::cell::Cell;
use std::fmt::{self, Display};

/// A single instruction or statement, first translated from an instruction of the bytecode, then turned into more
/// powerful ones.
#[derive(Debug, Clone)]
pub struct Instruction<'a> {
    pub kind: InstructionKind<'a>,
    /// The bytecode instruction that this comes from
    pub op_location: i32,
    /// The id of the block that this was in at first
    pub original_block: i32,
    /// The instructions of the first IR that this one represents
    pub instruction_indices: Interval,
    /// The registers that those instructions assigned
    pub defined_registers: Interval,
    /// The registers whose assignments were inlined into this one
    pub inlined_registers: Interval,
    /// Assignments of the SELF instruction are always temporary, so this keeps the lowest register of one
    pub self_assign_min_register: i32,
    /// Registers from this one on are always temporary ones when this instruction starts
    pub always_temporary_register: i32,
}

#[derive(Debug, Clone)]
pub enum InstructionKind<'a> {
    Assignment(Assignment<'a>),
    Break,
    /// Comes after the assignment of a closure and adds an up-value to it
    ClosureBinding(Identifier),
    /// An instruction of Havok Script that does nothing. Local variables often start at the last one.
    Data(Option<Vec<&'a lua_file::Local>>),
    GenericFor(GenericFor),
    IfStatement(IfStatement),
    /// Jumps to a [`Label`]
    JumpLabel(InstructionRef),
    Jump(BlockRef),
    ConditionalJumpLabel(ConditionalJumpLabel),
    ConditionalJump {
        condition: ExpressionRef,
        destination: BlockRef,
    },
    Label(Label),
    ListRangeAssignment(ListRangeAssignment),
    NumericFor(NumericFor),
    PhiFunction(PhiFunction),
    /// An instruction that isn't translated, as text
    Placeholder(String),
    Return(Return),
    While(While),
}

/// `Identifier, ... := Expression`
#[derive(Debug, Clone, Default)]
pub struct Assignment<'a> {
    /// References to identifiers or table accesses
    pub left_list: Vec<ExpressionRef>,
    pub right: Option<ExpressionRef>,
    /// The local variables that start here, if there is debug information
    pub local_assignments: Option<Vec<&'a lua_file::Local>>,
    /// Always inline the value, even if it's used more than once
    pub propagate_always: bool,
    /// Assigns an unknown number of varargs
    pub is_ambiguous_vararg: bool,
    pub vararg_assignment_reg: u32,
    /// The first assignment of a local variable, printed with "local"
    pub is_local_declaration: Cell<bool>,
    /// Printed with "in" instead of "="
    pub is_generic_for_assignment: Cell<bool>,
}

#[derive(Debug, Clone, Copy)]
pub struct GenericFor {
    /// An assignment
    pub iterator: InstructionRef,
    pub body: BlockRef,
    pub follow: Option<BlockRef>,
}

#[derive(Debug, Clone, Copy)]
pub struct NumericFor {
    /// An assignment
    pub initial: Option<InstructionRef>,
    pub limit: Option<ExpressionRef>,
    pub increment: ExpressionRef,
    pub body: BlockRef,
    pub follow: Option<BlockRef>,
}

#[derive(Debug, Clone)]
pub struct IfStatement {
    pub condition: ExpressionRef,
    pub true_block: Option<BlockRef>,
    pub false_block: Option<BlockRef>,
    pub follow: Option<BlockRef>,
    pub is_else_if: Cell<bool>,
}

#[derive(Debug, Clone, Copy)]
pub struct While {
    pub condition: ExpressionRef,
    pub body: BlockRef,
    pub follow: Option<BlockRef>,
    pub is_post_tested: bool,
    pub is_block_inlined: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct ConditionalJumpLabel {
    pub destination: InstructionRef,
    pub condition: ExpressionRef,
    /// An assignment that runs after the jump was taken (Havok Script). It is moved to the destination block once
    /// there is a control flow graph.
    pub post_taken_assignment: Option<InstructionRef>,
    /// Local variables that end at this jump, whether they are still in scope or not. The compiler often creates the
    /// variables of a loop before the scope of the loop begins.
    pub killed_locals: Interval,
}

impl ConditionalJumpLabel {
    pub fn new(
        ir: &mut Ir,
        destination: InstructionRef,
        condition: ExpressionRef,
        post_taken_assignment: Option<InstructionRef>,
        killed_locals: Interval,
    ) -> Result<Self> {
        // The bytecode has the condition for going on
        if let ExpressionKind::BinOp(op) = &mut ir[condition].kind {
            op.negate_condition()?;
        }
        Ok(Self { destination, condition, post_taken_assignment, killed_locals })
    }
}

/// A jump target
#[derive(Debug, Clone, Copy)]
pub struct Label {
    pub id: u32,
    pub usage_count: i32,
}

/// Sets a range of a table's elements. Comes from the SETLIST instruction.
#[derive(Debug, Clone)]
pub struct ListRangeAssignment {
    /// A reference to an identifier
    pub table: ExpressionRef,
    pub indices: Interval,
    /// One for each index
    pub values: Vec<ExpressionRef>,
}

#[derive(Debug, Clone)]
pub struct PhiFunction {
    pub left: Identifier,
    /// One for each predecessor of the block
    pub right: Vec<Identifier>,
}

#[derive(Debug, Clone, Default)]
pub struct Return {
    pub return_expressions: Vec<ExpressionRef>,
    pub begin_ret: u32,
    pub is_ambiguous_return_count: bool,
    /// The return at the end of every function, which isn't printed
    pub is_implicit: bool,
    pub is_tail_return: bool,
}

impl<'a> From<InstructionKind<'a>> for Instruction<'a> {
    fn from(kind: InstructionKind<'a>) -> Self {
        Self {
            kind,
            op_location: -1,
            original_block: -1,
            instruction_indices: Interval::default(),
            defined_registers: Interval::default(),
            inlined_registers: Interval::default(),
            self_assign_min_register: i32::MAX,
            always_temporary_register: i32::MAX,
        }
    }
}

impl Assignment<'_> {
    pub fn is_single_assignment(&self) -> bool {
        self.left_list.len() == 1
    }
}

impl<'a> Instruction<'a> {
    pub fn as_assignment(&self) -> Option<&Assignment<'a>> {
        match &self.kind {
            InstructionKind::Assignment(assignment) => Some(assignment),
            _ => None,
        }
    }

    pub fn as_assignment_mut(&mut self) -> Option<&mut Assignment<'a>> {
        match &mut self.kind {
            InstructionKind::Assignment(assignment) => Some(assignment),
            _ => None,
        }
    }

    /// The assignment and its only target, if there is just one
    pub fn as_single_assignment(&self) -> Option<(&Assignment<'a>, ExpressionRef)> {
        let assignment = self.as_assignment()?;
        match assignment.left_list[..] {
            [left] => Some((assignment, left)),
            _ => None,
        }
    }

    pub fn as_return(&self) -> Option<&Return> {
        match &self.kind {
            InstructionKind::Return(ret) => Some(ret),
            _ => None,
        }
    }

    pub fn as_label_mut(&mut self) -> Option<&mut Label> {
        match &mut self.kind {
            InstructionKind::Label(label) => Some(label),
            _ => None,
        }
    }

    pub fn as_phi_function(&self) -> Option<&PhiFunction> {
        match &self.kind {
            InstructionKind::PhiFunction(phi) => Some(phi),
            _ => None,
        }
    }

    pub fn as_phi_function_mut(&mut self) -> Option<&mut PhiFunction> {
        match &mut self.kind {
            InstructionKind::PhiFunction(phi) => Some(phi),
            _ => None,
        }
    }

    /// The condition of either kind of conditional jump
    fn condition(&self) -> Option<ExpressionRef> {
        match self.kind {
            InstructionKind::ConditionalJumpLabel(ConditionalJumpLabel { condition, .. })
            | InstructionKind::ConditionalJump { condition, .. } => Some(condition),
            _ => None,
        }
    }

    /// The condition of a jump to a block
    pub fn as_conditional_jump(&self) -> Option<ExpressionRef> {
        match self.kind {
            InstructionKind::ConditionalJump { condition, .. } => Some(condition),
            _ => None,
        }
    }

    /// The destination of an unconditional jump to a block
    pub fn as_jump(&self) -> Option<BlockRef> {
        match self.kind {
            InstructionKind::Jump(destination) => Some(destination),
            _ => None,
        }
    }

    /// `IJump`: any jump to a block
    pub fn is_jump(&self) -> bool {
        matches!(self.kind, InstructionKind::Jump(_) | InstructionKind::ConditionalJump { .. })
    }
}

impl<'a> Ir<'a> {
    /// `new Assignment(...)`: the registers assigned become the original ones of the value.
    pub fn assignment(&mut self, left_list: Vec<ExpressionRef>, right: Option<ExpressionRef>) -> Instruction<'a> {
        let mut defined_registers = Interval::default();
        for left in &left_list {
            if let Some(register) = left.as_register(self) {
                let register = register.reg_num() as i32;
                defined_registers.add_to_range(register);
                if let Some(right) = right {
                    self[right].original_assignment_registers.add_to_range(register);
                }
            }
        }
        let assignment = Assignment { left_list, right, ..Default::default() };
        Instruction { defined_registers, ..InstructionKind::Assignment(assignment).into() }
    }
}

/// The range of registers of expressions that the compiler evaluated one after the other
pub(super) fn get_list_register_range<'e>(
    ir: &Ir,
    expressions: impl IntoIterator<Item = &'e ExpressionRef>,
) -> Interval {
    let ranges: Vec<_> = expressions.into_iter().map(|expression| expression.get_register_ranges(ir)).collect();
    let mut temporaries = Interval::default();
    for &(original, _) in &ranges {
        temporaries.add_to_temporary_register_range(original, false);
    }
    for &(_, temporary) in &ranges {
        temporaries.merge_temporary_register_range(temporary);
    }
    temporaries
}

impl InstructionRef {
    /// An item of the instruction's list: the targets of an assignment, the values of a list range or those of a return
    fn list_item(self, ir: &Ir, index: usize) -> Option<ExpressionRef> {
        match &ir[self].kind {
            InstructionKind::Assignment(assignment) => assignment.left_list.get(index).copied(),
            InstructionKind::ListRangeAssignment(list) => list.values.get(index).copied(),
            InstructionKind::Return(ret) => ret.return_expressions.get(index).copied(),
            _ => None,
        }
    }

    /// Takes over the ranges of another instruction that this one replaces.
    pub fn absorb(self, ir: &mut Ir, other: InstructionRef) {
        let other = &ir[other];
        let (indices, defined, min) =
            (other.instruction_indices, other.defined_registers, other.self_assign_min_register);
        let own = &mut ir[self];
        own.instruction_indices = own.instruction_indices.union_with(indices);
        own.defined_registers = own.defined_registers.union_with(defined);
        own.inlined_registers = own.inlined_registers.union_with(defined);
        own.self_assign_min_register = own.self_assign_min_register.min(min);
    }

    pub fn get_defined_registers(self, ir: &Ir, defines: &mut IdentifierSet) {
        match &ir[self].kind {
            InstructionKind::Assignment(assignment) => {
                for left in &assignment.left_list {
                    if let Some(register) = left.as_register(ir) {
                        defines.insert(register);
                    }
                }
            }
            InstructionKind::PhiFunction(phi) => {
                defines.insert(phi.left);
            }
            _ => {}
        }
    }

    /// The identifier that this instruction defines, if it is only one
    pub fn get_single_define(self, ir: &Ir) -> Option<Identifier> {
        match &ir[self].kind {
            InstructionKind::Assignment(assignment) => {
                let mut registers = assignment.left_list.iter().filter_map(|left| left.as_register(ir));
                let register = registers.next()?;
                registers.next().is_none().then_some(register)
            }
            InstructionKind::PhiFunction(phi) => Some(phi.left),
            _ => None,
        }
    }

    pub fn get_used_registers(self, ir: &Ir, uses: &mut IdentifierSet) {
        let instruction = &ir[self];
        match &instruction.kind {
            InstructionKind::Assignment(assignment) => {
                for left in &assignment.left_list {
                    if matches!(ir[*left].kind, ExpressionKind::TableAccess { .. }) {
                        left.get_used_registers(ir, uses);
                    }
                }
                if let Some(right) = assignment.right {
                    right.get_used_registers(ir, uses);
                }
            }
            InstructionKind::ClosureBinding(identifier) => {
                if identifier.is_register() {
                    uses.insert(*identifier);
                }
            }
            InstructionKind::ListRangeAssignment(list) => {
                list.table.get_used_registers(ir, uses);
                for value in &list.values {
                    value.get_used_registers(ir, uses);
                }
            }
            InstructionKind::PhiFunction(phi) => uses.union_with(phi.right.iter().copied().filter(|id| !id.is_null())),
            InstructionKind::Return(ret) => {
                for expression in &ret.return_expressions {
                    expression.get_used_registers(ir, uses);
                }
            }
            _ => {
                if let Some(condition) = instruction.condition() {
                    condition.get_used_registers(ir, uses);
                }
            }
        }
    }

    pub fn get_temporary_register_range(self, ir: &Ir) -> Interval {
        let instruction = &ir[self];
        match &instruction.kind {
            InstructionKind::Assignment(assignment) => {
                let is_access = |left: &&ExpressionRef| matches!(ir[**left].kind, ExpressionKind::TableAccess { .. });
                get_list_register_range(ir, assignment.left_list.iter().filter(is_access).chain(&assignment.right))
            }
            InstructionKind::ListRangeAssignment(list) => {
                get_list_register_range(ir, std::iter::once(&list.table).chain(&list.values))
            }
            InstructionKind::Return(ret) => get_list_register_range(ir, &ret.return_expressions),
            _ => get_list_register_range(ir, &instruction.condition()),
        }
    }

    pub fn rename_defines(self, ir: &mut Ir, original: Identifier, new_identifier: Identifier) {
        match &mut ir[self].kind {
            InstructionKind::Assignment(_) => {
                let mut index = 0;
                while let Some(left) = self.list_item(ir, index) {
                    if left.as_identifier(ir) == Some(original) {
                        left.set_identifier(ir, new_identifier);
                    }
                    index += 1;
                }
            }
            InstructionKind::PhiFunction(phi) if phi.left == original => phi.left = new_identifier,
            _ => {}
        }
    }

    pub fn rename_uses(self, ir: &mut Ir, original: Identifier, new_identifier: Identifier) {
        // The expression beside the list
        let single = match &mut ir[self].kind {
            InstructionKind::Assignment(assignment) => assignment.right,
            InstructionKind::ListRangeAssignment(list) => Some(list.table),
            InstructionKind::ClosureBinding(identifier) => {
                if *identifier == original {
                    *identifier = new_identifier;
                }
                None
            }
            InstructionKind::PhiFunction(phi) => {
                for id in &mut phi.right {
                    if *id == original {
                        *id = new_identifier;
                    }
                }
                None
            }
            _ => ir[self].condition(),
        };
        let is_assignment = ir[self].as_assignment().is_some();
        let mut index = 0;
        while let Some(expression) = self.list_item(ir, index) {
            // A target that isn't a table access is a definition
            if !is_assignment || matches!(ir[expression].kind, ExpressionKind::TableAccess { .. }) {
                expression.rename_uses(ir, original, new_identifier);
            }
            index += 1;
        }
        if let Some(single) = single {
            single.rename_uses(ir, original, new_identifier);
        }
    }

    pub fn replace_uses(self, ir: &mut Ir, original: Identifier, sub: ExpressionRef) -> Result<bool> {
        let mut replaced = false;
        match &ir[self].kind {
            InstructionKind::Assignment(assignment) => {
                let right = assignment.right;
                let mut index = 0;
                while let Some(left) = self.list_item(ir, index) {
                    if matches!(ir[left].kind, ExpressionKind::TableAccess { .. }) {
                        replaced = replaced || left.replace_uses(ir, original, sub)?;
                    }
                    index += 1;
                }
                if let Some(right) = right {
                    if right.should_replace(ir, original, sub) {
                        replaced = true;
                        if let Some(assignment) = ir[self].as_assignment_mut() {
                            assignment.right = Some(sub);
                        }
                    } else {
                        replaced = replaced || right.replace_uses(ir, original, sub)?;
                    }
                }
            }
            InstructionKind::ListRangeAssignment(list) => {
                for (i, value) in list.values.clone().into_iter().enumerate() {
                    if value.should_replace(ir, original, sub) {
                        replaced = true;
                        if let InstructionKind::ListRangeAssignment(list) = &mut ir[self].kind {
                            list.values[i] = sub;
                        }
                    } else {
                        // Unlike elsewhere, this goes on after the first replacement
                        replaced |= value.replace_uses(ir, original, sub)?;
                    }
                }
            }
            InstructionKind::Return(ret) => {
                for (i, expression) in ret.return_expressions.clone().into_iter().enumerate() {
                    if expression.should_replace(ir, original, sub) {
                        replaced = true;
                        if let InstructionKind::Return(ret) = &mut ir[self].kind {
                            ret.return_expressions[i] = sub;
                        }
                    } else {
                        replaced = replaced || expression.replace_uses(ir, original, sub)?;
                    }
                }
            }
            _ => {
                if let Some(old) = ir[self].condition() {
                    if !old.should_replace(ir, original, sub) {
                        return old.replace_uses(ir, original, sub);
                    }
                    replaced = true;
                    if let InstructionKind::ConditionalJumpLabel(ConditionalJumpLabel { condition, .. })
                    | InstructionKind::ConditionalJump { condition, .. } = &mut ir[self].kind
                    {
                        *condition = sub;
                    }
                }
            }
        }
        Ok(replaced)
    }

    pub fn use_count(self, ir: &Ir, identifier: Identifier) -> i32 {
        let instruction = &ir[self];
        let sum = |expressions: &[ExpressionRef]| -> i32 {
            expressions.iter().map(|expression| expression.use_count(ir, identifier)).sum()
        };
        match &instruction.kind {
            InstructionKind::Assignment(assignment) => {
                let left: i32 = assignment
                    .left_list
                    .iter()
                    .filter(|left| matches!(ir[**left].kind, ExpressionKind::TableAccess { .. }))
                    .map(|left| left.use_count(ir, identifier))
                    .sum();
                left + assignment.right.map_or(0, |right| right.use_count(ir, identifier))
            }
            InstructionKind::ClosureBinding(own) => (*own == identifier).into(),
            InstructionKind::ListRangeAssignment(list) => list.table.use_count(ir, identifier) + sum(&list.values),
            InstructionKind::Return(ret) => sum(&ret.return_expressions),
            _ => instruction.condition().map_or(0, |condition| condition.use_count(ir, identifier)),
        }
    }

    /// Whether there is a closure in this instruction itself, not in the blocks below it.
    pub fn has_closure(self, ir: &Ir) -> bool {
        let instruction = &ir[self];
        match &instruction.kind {
            InstructionKind::Assignment(assignment) => {
                assignment.left_list.iter().chain(&assignment.right).any(|expression| expression.has_closure(ir))
            }
            InstructionKind::GenericFor(generic_for) => generic_for.iterator.has_closure(ir),
            InstructionKind::NumericFor(numeric_for) => {
                numeric_for.initial.is_some_and(|initial| initial.has_closure(ir))
                    || numeric_for.limit.is_some_and(|limit| limit.has_closure(ir))
                    || numeric_for.increment.has_closure(ir)
            }
            InstructionKind::IfStatement(if_statement) => if_statement.condition.has_closure(ir),
            InstructionKind::While(while_loop) => while_loop.condition.has_closure(ir),
            InstructionKind::ListRangeAssignment(list) => {
                list.table.has_closure(ir) || list.values.iter().any(|value| value.has_closure(ir))
            }
            InstructionKind::Return(ret) => ret.return_expressions.iter().any(|expression| expression.has_closure(ir)),
            _ => instruction.condition().is_some_and(|condition| condition.has_closure(ir)),
        }
    }

    /// Collects the uses in the order the compiler generated them.
    pub fn iterate_uses(self, ir: &Ir, uses: &mut Vec<Use>) {
        let instruction = &ir[self];
        match &instruction.kind {
            InstructionKind::Assignment(assignment) => {
                for left in &assignment.left_list {
                    left.iterate_uses(ir, uses);
                }
                if let Some(right) = assignment.right {
                    right.iterate_uses_successor(ir, false, uses);
                }
            }
            InstructionKind::ListRangeAssignment(list) => {
                list.table.iterate_uses_successor(ir, false, uses);
                for value in &list.values {
                    value.iterate_uses_successor(ir, false, uses);
                }
            }
            InstructionKind::Return(ret) => {
                for expression in &ret.return_expressions {
                    expression.iterate_uses_successor(ir, false, uses);
                }
            }
            _ => {
                if let Some(condition) = instruction.condition() {
                    condition.iterate_uses_successor(ir, false, uses);
                }
            }
        }
    }

    pub fn parenthesize(self, ir: &mut Ir) {
        let instruction = &ir[self];
        let expressions: Vec<_> = match &instruction.kind {
            InstructionKind::Assignment(assignment) => {
                assignment.left_list.iter().chain(&assignment.right).copied().collect()
            }
            InstructionKind::Return(ret) => ret.return_expressions.clone(),
            _ => instruction.condition().into_iter().collect(),
        };
        for expression in expressions {
            expression.parenthesize(ir);
        }
    }

    /// The function, if this declares a global one (`IsFunctionDeclaration`), with the name's identifier
    pub fn as_function_declaration(self, ir: &Ir) -> Option<(Identifier, FunctionRef)> {
        let (assignment, left) = ir[self].as_single_assignment()?;
        let identifier = left.as_identifier(ir).filter(|identifier| identifier.is_global())?;
        match ir[assignment.right?].kind {
            ExpressionKind::Closure(function) => Some((identifier, function)),
            _ => None,
        }
    }

    /// Whether this assigns the boolean to one register, and which
    pub fn as_bool_assignment(self, ir: &Ir, value: bool) -> Option<ExpressionRef> {
        let (assignment, left) = ir[self].as_single_assignment()?;
        left.as_register(ir)?;
        match ir[assignment.right?].kind {
            ExpressionKind::Constant(constant) if constant.const_type == ConstantType::Bool(value) => Some(left),
            _ => None,
        }
    }
}

impl Display for Label {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Label_{}:", self.id)
    }
}
