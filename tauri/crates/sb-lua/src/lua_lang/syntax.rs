//! The syntax tree the parser builds. Every node keeps the range of tokens it was parsed from (`first..=last`, indexes into
//! `LuaParseResult::tokens`), so views can show a node's source text and edits can replace a literal exactly where it is.
//!
//! The nodes are in lists of the tree and refer to each other by number, where the C# has references to objects: a chain of
//! a hundred thousand additions is a tree as deep, and neither walking nor dropping this one can overflow the stack. An id
//! is only good for the tree it comes from.

use std::ops::Index;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct BlockId(u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct StatId(u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ExprId(u32);

#[derive(Debug, Clone, PartialEq, Default)]
pub struct LuaBlock {
    pub first: usize,
    pub last: usize,
    pub stats: Vec<StatId>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LuaStat {
    pub first: usize,
    pub last: usize,
    pub kind: LuaStatKind,
}

#[derive(Debug, Clone, PartialEq)]
pub enum LuaStatKind {
    /// The if and elseif clauses in order, then the else block
    If {
        clauses: Vec<LuaClause>,
        else_body: Option<BlockId>,
    },
    Assign {
        targets: Vec<ExprId>,
        values: Vec<ExprId>,
    },
    Local {
        names: Vec<String>,
        values: Vec<ExprId>,
    },
    /// `call` is always a `LuaExprKind::Call`
    Call {
        call: ExprId,
    },
    /// `function a.b:c(...) end`, or `local function a(...) end`; `function` is always a `LuaExprKind::Function`
    Function {
        name: String,
        is_local: bool,
        function: ExprId,
    },
    Return {
        values: Vec<ExprId>,
    },
    /// while, numeric and generic for, repeat, do: only the body matters to the views, so conditions aren't in the tree
    Loop {
        keyword: &'static str,
        body: BlockId,
    },
    Break,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LuaClause {
    pub condition: ExprId,
    pub body: BlockId,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LuaExpr {
    pub first: usize,
    pub last: usize,
    pub kind: LuaExprKind,
}

#[derive(Debug, Clone, PartialEq)]
pub enum LuaExprKind {
    Number(f64),
    String,
    /// nil, true or false
    Constant(&'static str),
    Name(String),
    /// `object.name`
    Field {
        object: ExprId,
        name: String,
    },
    /// `object[key]`
    Index {
        object: ExprId,
        key: ExprId,
    },
    Call(LuaCall),
    Function(LuaFunction),
    Binary {
        operator: &'static str,
        left: ExprId,
        right: ExprId,
    },
    Unary {
        operator: &'static str,
        operand: ExprId,
    },
    Paren(ExprId),
    /// The fields in order
    Table(Vec<LuaTableField>),
}

/// `f(args)`, or `obj:method(args)`
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LuaCall {
    pub callee: ExprId,
    pub method: Option<String>,
    pub arguments: Vec<ExprId>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LuaFunction {
    pub parameters: Vec<String>,
    pub is_vararg: bool,
    pub body: BlockId,
}

/// `[key] = value` (key), `name = value` (name), or a positional value (neither)
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LuaTableField {
    pub key: Option<ExprId>,
    pub name: Option<String>,
    pub value: ExprId,
}

/// Anything with a range of tokens.
pub trait LuaNode {
    fn first(&self) -> usize;
    fn last(&self) -> usize;
}

macro_rules! nodes {
    ($($node:ty),*) => {$(
        impl LuaNode for $node {
            fn first(&self) -> usize {
                self.first
            }

            fn last(&self) -> usize {
                self.last
            }
        }
    )*};
}

nodes!(LuaBlock, LuaStat, LuaExpr);

/// A script's syntax tree. `tree[id]` is a node.
#[derive(Debug, Clone, PartialEq)]
pub struct LuaTree {
    blocks: Vec<LuaBlock>,
    stats: Vec<LuaStat>,
    exprs: Vec<LuaExpr>,
    main: BlockId,
}

impl Index<BlockId> for LuaTree {
    type Output = LuaBlock;

    fn index(&self, id: BlockId) -> &LuaBlock {
        &self.blocks[id.0 as usize]
    }
}

impl Index<StatId> for LuaTree {
    type Output = LuaStat;

    fn index(&self, id: StatId) -> &LuaStat {
        &self.stats[id.0 as usize]
    }
}

impl Index<ExprId> for LuaTree {
    type Output = LuaExpr;

    fn index(&self, id: ExprId) -> &LuaExpr {
        &self.exprs[id.0 as usize]
    }
}

impl LuaTree {
    pub(super) fn new() -> Self {
        Self { blocks: Vec::new(), stats: Vec::new(), exprs: Vec::new(), main: BlockId(0) }
    }

    // A node has at least one token of its own, or is a block between two, so there are fewer than bytes in a source

    pub(super) fn add_block(&mut self, block: LuaBlock) -> BlockId {
        self.blocks.push(block);
        BlockId(self.blocks.len() as u32 - 1)
    }

    pub(super) fn add_stat(&mut self, stat: LuaStat) -> StatId {
        self.stats.push(stat);
        StatId(self.stats.len() as u32 - 1)
    }

    pub(super) fn add_expr(&mut self, expr: LuaExpr) -> ExprId {
        self.exprs.push(expr);
        ExprId(self.exprs.len() as u32 - 1)
    }

    pub(super) fn set_main(&mut self, main: BlockId) {
        self.main = main;
    }

    /// The main chunk
    pub fn main(&self) -> BlockId {
        self.main
    }

    /// The main chunk's statements, in order
    pub fn top_level(&self) -> impl Iterator<Item = &LuaStat> {
        self.stats_of(self.main)
    }

    /// A block's own statements, in order
    pub fn stats_of(&self, block: BlockId) -> impl Iterator<Item = &LuaStat> {
        self[block].stats.iter().map(|&stat| &self[stat])
    }

    /// The name if the expression is a plain one
    pub fn name(&self, expr: ExprId) -> Option<&str> {
        match &self[expr].kind {
            LuaExprKind::Name(name) => Some(name),
            _ => None,
        }
    }

    pub fn call(&self, expr: ExprId) -> Option<&LuaCall> {
        match &self[expr].kind {
            LuaExprKind::Call(call) => Some(call),
            _ => None,
        }
    }

    pub fn function(&self, expr: ExprId) -> Option<&LuaFunction> {
        match &self[expr].kind {
            LuaExprKind::Function(function) => Some(function),
            _ => None,
        }
    }

    /// The main chunk's global functions (function name(…)) in order, each with its `LuaExprKind::Function`. Of several
    /// with one name, the C#'s `AddGlobalFunctions` keeps the first.
    pub fn global_functions(&self) -> impl Iterator<Item = (&str, ExprId)> {
        self.top_level().filter_map(|stat| match &stat.kind {
            LuaStatKind::Function { name, is_local: false, function } if !name.contains(['.', ':']) => {
                Some((name.as_str(), *function))
            }
            _ => None,
        })
    }

    /// A number literal, with a leading minus folded in; `None` for anything else
    pub fn as_number(&self, expr: ExprId) -> Option<f64> {
        match self[expr].kind {
            LuaExprKind::Number(value) => Some(value),
            LuaExprKind::Unary { operator: "-", operand } => match self[operand].kind {
                LuaExprKind::Number(value) => Some(-value),
                _ => None,
            },
            _ => None,
        }
    }

    /// Every statement in a block and the blocks under it, depth first, in source order
    pub fn all_statements(&self, block: BlockId) -> AllStatements<'_> {
        AllStatements { tree: self, pending: self[block].stats.iter().rev().copied().collect() }
    }

    /// The blocks of a statement: clauses then else, a loop's body, or a function's
    pub fn child_blocks(&self, stat: StatId) -> Vec<BlockId> {
        match &self[stat].kind {
            LuaStatKind::If { clauses, else_body } => clauses.iter().map(|c| c.body).chain(*else_body).collect(),
            LuaStatKind::Loop { body, .. } => vec![*body],
            LuaStatKind::Function { function, .. } => self.function(*function).map(|f| f.body).into_iter().collect(),
            _ => Vec::new(),
        }
    }

    /// Every call in a statement's own expressions (not in the blocks under it, nor in nested functions), each before the
    /// calls in its callee and arguments
    pub fn calls(&self, stat: StatId) -> Calls<'_> {
        let mut calls = Calls { tree: self, pending: Vec::new() };
        match &self[stat].kind {
            LuaStatKind::Call { call } => calls.pending.push(*call),
            LuaStatKind::Assign { targets, values } => calls.push(targets.iter().chain(values).copied()),
            LuaStatKind::Local { values, .. } | LuaStatKind::Return { values } => calls.push(values.iter().copied()),
            LuaStatKind::If { clauses, .. } => calls.push(clauses.iter().map(|c| c.condition)),
            LuaStatKind::Function { .. } | LuaStatKind::Loop { .. } | LuaStatKind::Break => {}
        }
        calls
    }

    /// As `calls`, in an expression
    pub fn calls_in(&self, expr: ExprId) -> Calls<'_> {
        Calls { tree: self, pending: vec![expr] }
    }
}

/// See `LuaTree::all_statements`.
pub struct AllStatements<'a> {
    tree: &'a LuaTree,
    /// The next one is last
    pending: Vec<StatId>,
}

impl Iterator for AllStatements<'_> {
    type Item = StatId;

    fn next(&mut self) -> Option<StatId> {
        let stat = self.pending.pop()?;
        for block in self.tree.child_blocks(stat).into_iter().rev() {
            self.pending.extend(self.tree[block].stats.iter().rev());
        }
        Some(stat)
    }
}

/// See `LuaTree::calls`.
pub struct Calls<'a> {
    tree: &'a LuaTree,
    /// The next one is last
    pending: Vec<ExprId>,
}

impl Calls<'_> {
    fn push(&mut self, exprs: impl DoubleEndedIterator<Item = ExprId>) {
        self.pending.extend(exprs.rev());
    }
}

impl<'a> Iterator for Calls<'a> {
    type Item = ExprId;

    fn next(&mut self) -> Option<ExprId> {
        while let Some(expr) = self.pending.pop() {
            match &self.tree[expr].kind {
                LuaExprKind::Call(call) => {
                    self.push(std::iter::once(call.callee).chain(call.arguments.iter().copied()));
                    return Some(expr);
                }
                LuaExprKind::Field { object, .. } => self.pending.push(*object),
                LuaExprKind::Index { object, key } => self.push([*object, *key].into_iter()),
                LuaExprKind::Binary { left, right, .. } => self.push([*left, *right].into_iter()),
                LuaExprKind::Unary { operand, .. } => self.pending.push(*operand),
                LuaExprKind::Paren(inner) => self.pending.push(*inner),
                LuaExprKind::Table(fields) => {
                    self.push(fields.iter().flat_map(|field| field.key.into_iter().chain([field.value])));
                }
                LuaExprKind::Number(_)
                | LuaExprKind::String
                | LuaExprKind::Constant(_)
                | LuaExprKind::Name(_)
                | LuaExprKind::Function(_) => {}
            }
        }
        None
    }
}
