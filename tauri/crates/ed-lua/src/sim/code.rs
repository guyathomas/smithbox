//! Looking at scripts: what the C# does with patterns on its nodes.

use sb_lua::lua_lang::{BlockId, ExprId, LuaCall, LuaExprKind, LuaFunction, LuaNode, LuaParseResult, LuaTree};

/// The tokens a part of a script is made of, the first and the last. `LuaParseResult::source_of` gives its text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct LuaSpan {
    pub first: usize,
    pub last: usize,
}

impl LuaNode for LuaSpan {
    fn first(&self) -> usize {
        self.first
    }

    fn last(&self) -> usize {
        self.last
    }
}

/// A script that has a tree.
#[derive(Clone, Copy)]
pub(super) struct Code<'a> {
    pub parse: &'a LuaParseResult,
    pub tree: &'a LuaTree,
}

impl<'a> Code<'a> {
    pub fn of(parse: &'a LuaParseResult) -> Option<Self> {
        Some(Self { parse, tree: parse.tree.as_ref()? })
    }

    pub fn kind(self, expr: ExprId) -> &'a LuaExprKind {
        &self.tree[expr].kind
    }

    pub fn span(self, expr: ExprId) -> LuaSpan {
        LuaSpan { first: self.tree[expr].first, last: self.tree[expr].last }
    }

    pub fn line(self, expr: ExprId) -> usize {
        self.parse.line_of(&self.tree[expr])
    }

    pub fn name(self, expr: ExprId) -> Option<&'a str> {
        self.tree.name(expr)
    }

    pub fn is_name(self, expr: ExprId, name: &str) -> bool {
        self.name(expr) == Some(name)
    }

    pub fn number(self, expr: ExprId) -> Option<f64> {
        self.tree.as_number(expr)
    }

    pub fn call(self, expr: ExprId) -> Option<&'a LuaCall> {
        self.tree.call(expr)
    }

    pub fn function(self, expr: ExprId) -> Option<&'a LuaFunction> {
        self.tree.function(expr)
    }

    pub fn body(self, function: ExprId) -> Option<BlockId> {
        self.function(function).map(|function| function.body)
    }

    /// The function's first parameter, which is the goal itself in a goal's method
    pub fn self_name(self, function: ExprId) -> Option<&'a str> {
        self.function(function)?.parameters.first().map(String::as_str)
    }

    /// The name a call calls: the global's, whether the call names a method of it or not
    pub fn callee(self, call: &LuaCall) -> Option<&'a str> {
        self.name(call.callee)
    }

    /// The name a plain call `name(…)` calls
    pub fn plain_callee(self, call: &LuaCall) -> Option<&'a str> {
        if call.method.is_some() {
            return None;
        }
        self.callee(call)
    }

    /// Every call in a block's statements, in source order
    pub fn calls(self, block: BlockId) -> impl Iterator<Item = (ExprId, &'a LuaCall)> {
        let statements = self.tree.all_statements(block).flat_map(move |stat| self.tree.calls(stat));
        statements.filter_map(move |expr| Some((expr, self.call(expr)?)))
    }

    /// `object[key]` of a named table, with a number as the key: that number as an int
    pub fn numbered_field(self, target: ExprId, table: &str) -> Option<i32> {
        match self.kind(target) {
            LuaExprKind::Index { object, key } if self.is_name(*object, table) => self.number(*key).map(|n| n as i32),
            _ => None,
        }
    }
}

pub(super) fn is_arithmetic(operator: &str) -> bool {
    matches!(operator, "+" | "-" | "*" | "/" | "^")
}

/// The numbers a random roll is between: ai:GetRandam_Int(low, high)
pub(super) fn random_range(code: Code, call: &LuaCall) -> Option<(f64, f64)> {
    let &[low, high] = call.arguments.as_slice() else { return None };
    if !matches!(call.method.as_deref(), Some("GetRandam_Int" | "GetRandam_Float")) {
        return None;
    }
    Some((code.number(low)?, code.number(high)?))
}

/// SetCoolTime(ai, goal, anim, seconds, weight, k): the weight, or 0 while the animation is cooling down
pub(super) fn is_cooldown(code: Code, call: &LuaCall) -> bool {
    code.callee(call) == Some("SetCoolTime") && call.arguments.len() >= 5
}
