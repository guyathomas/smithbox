//! The intermediate representation. The C# shares its objects freely (a propagated expression stands in several places,
//! and a later change reaches all of them), so everything lives in the arenas of one [`Ir`] and is referred to by number.

mod expression;
mod function;
mod identifier;
mod instruction;

pub use expression::{
    BinOp, BinOpType, Constant, ConstantType, Expression, ExpressionKind, FunctionCall, InitializerList,
    OriginalOpType, UnaryOp, UnaryOpType, Use,
};
pub use function::{Function, Liveness};
pub use identifier::{Identifier, IdentifierSet, IdentifierType};
pub use instruction::{
    Assignment, ConditionalJumpLabel, GenericFor, IfStatement, Instruction, InstructionKind, Label,
    ListRangeAssignment, NumericFor, PhiFunction, Return, While,
};

use super::cfg::BasicBlock;
use super::{lua_file, NetKey};
use std::ops::{Index, IndexMut};

macro_rules! arena_ref {
    ($(#[$doc:meta])* $name:ident, $arena:ident, $type:ty) => {
        $(#[$doc])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name(u32);

        impl NetKey for $name {
            fn key_hash(self) -> u32 {
                self.0.key_hash()
            }
        }

        impl<'a> Index<$name> for Ir<'a> {
            type Output = $type;

            fn index(&self, index: $name) -> &$type {
                &self.$arena[index.0 as usize]
            }
        }

        impl<'a> IndexMut<$name> for Ir<'a> {
            fn index_mut(&mut self, index: $name) -> &mut $type {
                &mut self.$arena[index.0 as usize]
            }
        }
    };
}

arena_ref!(FunctionRef, functions, Function<'a>);
arena_ref!(BlockRef, blocks, BasicBlock);
arena_ref!(InstructionRef, instructions, Instruction<'a>);
arena_ref!(ExpressionRef, expressions, Expression<'a>);

/// All the functions of a file with their blocks, instructions and expressions. References are only made by the methods
/// that add an object, and objects are never removed, so a reference is always valid.
#[derive(Debug, Default)]
pub struct Ir<'a> {
    functions: Vec<Function<'a>>,
    blocks: Vec<BasicBlock>,
    instructions: Vec<Instruction<'a>>,
    expressions: Vec<Expression<'a>>,
}

impl<'a> Ir<'a> {
    pub fn new() -> Self {
        Self::default()
    }

    /// `new Function(functionId)`, which comes with one basic block.
    pub fn add_function(&mut self, function_id: i32) -> FunctionRef {
        let block = self.add_block(BasicBlock::new(0));
        self.functions.push(Function::new(function_id, block));
        FunctionRef((self.functions.len() - 1) as u32)
    }

    pub(super) fn add_block(&mut self, block: BasicBlock) -> BlockRef {
        self.blocks.push(block);
        BlockRef((self.blocks.len() - 1) as u32)
    }

    pub fn add_instruction(&mut self, instruction: impl Into<Instruction<'a>>) -> InstructionRef {
        self.instructions.push(instruction.into());
        InstructionRef((self.instructions.len() - 1) as u32)
    }

    fn push_expression(&mut self, expression: Expression<'a>) -> ExpressionRef {
        self.expressions.push(expression);
        ExpressionRef((self.expressions.len() - 1) as u32)
    }

    pub fn block_count(&self) -> usize {
        self.blocks.len()
    }

    pub fn instruction_count(&self) -> usize {
        self.instructions.len()
    }

    pub fn expression_count(&self) -> usize {
        self.expressions.len()
    }

    /// The constants of a function, as the bytecode file has them.
    pub fn constants(&self, function: FunctionRef) -> &'a [lua_file::Constant] {
        self[function].constants
    }
}
