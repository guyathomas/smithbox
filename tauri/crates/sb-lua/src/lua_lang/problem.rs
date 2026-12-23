//! What is wrong with a script. The crate knows no other language than English: a message carries the key of its text in
//! the localization files and what the text's `{0}`, `{1}` … stand for, and its `Display` is the English text.

use std::fmt;

/// A syntax problem in Lua source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LuaProblem {
    /// 1-based
    pub line: usize,
    /// 1-based. For a string or comment that is left open over several lines, this is counted from the start of the
    /// last one (`line`), as in the C#, so it can be zero or less.
    pub column: isize,
    pub message: LuaMessage,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LuaMessage {
    Expected {
        what: &'static str,
        near: LuaNear,
    },
    /// A construct opened by `who` on an earlier line isn't closed.
    ExpectedToClose {
        what: &'static str,
        who: &'static str,
        line: usize,
        near: LuaNear,
    },
    ExpectedName(LuaNear),
    ExpectedFor(LuaNear),
    ExpectedEndOfFile(LuaNear),
    /// `return` or `break` with something after it.
    MustBeLast(&'static str),
    CannotAssign,
    NotAStatement,
    UnexpectedSymbol(LuaNear),
    UnexpectedCharacter(char),
    BadNumber(String),
    UnfinishedString,
    UnfinishedLongString,
    UnfinishedLongComment,
    NoLengthOperator,
    NoModuloOperator,
    NoVarargExpression,
    /// Not in the C#, which ends with a stack overflow.
    TooDeep,
}

/// What stands where a problem was found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LuaNear {
    EndOfFile,
    Token(String),
}

/// What one of a text's `{0}`, `{1}` … stands for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LuaArgument {
    Text(String),
    /// The localized text of this key
    Key(&'static str),
}

impl LuaNear {
    const END_OF_FILE: &'static str = "LUA_Syntax_End_Of_File";

    fn argument(&self) -> LuaArgument {
        match self {
            Self::EndOfFile => LuaArgument::Key(Self::END_OF_FILE),
            Self::Token(_) => LuaArgument::Text(self.to_string()),
        }
    }
}

impl fmt::Display for LuaNear {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EndOfFile => f.write_str("end of file"),
            Self::Token(text) => write!(f, "'{text}'"),
        }
    }
}

impl LuaMessage {
    /// The key of the text in the localization files
    pub fn key(&self) -> &'static str {
        match self {
            Self::Expected { .. } => "LUA_Syntax_Expected",
            Self::ExpectedToClose { .. } => "LUA_Syntax_Expected_To_Close",
            Self::ExpectedName(_) => "LUA_Syntax_Expected_Name",
            Self::ExpectedFor(_) => "LUA_Syntax_Expected_For",
            Self::ExpectedEndOfFile(_) => "LUA_Syntax_Expected_End_Of_File",
            Self::MustBeLast(_) => "LUA_Syntax_Must_Be_Last",
            Self::CannotAssign => "LUA_Syntax_Cannot_Assign",
            Self::NotAStatement => "LUA_Syntax_Not_A_Statement",
            Self::UnexpectedSymbol(_) => "LUA_Syntax_Unexpected_Symbol",
            Self::UnexpectedCharacter(_) => "LUA_Syntax_Unexpected_Character",
            Self::BadNumber(_) => "LUA_Syntax_Bad_Number",
            Self::UnfinishedString => "LUA_Syntax_Unfinished_String",
            Self::UnfinishedLongString => "LUA_Syntax_Unfinished_Long_String",
            Self::UnfinishedLongComment => "LUA_Syntax_Unfinished_Long_Comment",
            Self::NoLengthOperator => "LUA_Syntax_No_Length_Operator",
            Self::NoModuloOperator => "LUA_Syntax_No_Modulo_Operator",
            Self::NoVarargExpression => "LUA_Syntax_No_Vararg_Expression",
            Self::TooDeep => "LUA_Syntax_Too_Deep",
        }
    }

    /// What the text's `{0}`, `{1}` … stand for, in order
    pub fn arguments(&self) -> Vec<LuaArgument> {
        let text = |text: &dyn fmt::Display| LuaArgument::Text(text.to_string());
        match self {
            Self::Expected { what, near } => vec![text(what), near.argument()],
            Self::ExpectedToClose { what, who, line, near } => vec![text(what), text(who), text(line), near.argument()],
            Self::ExpectedName(near)
            | Self::ExpectedFor(near)
            | Self::ExpectedEndOfFile(near)
            | Self::UnexpectedSymbol(near) => vec![near.argument()],
            Self::MustBeLast(word) => vec![text(word)],
            Self::UnexpectedCharacter(character) => vec![text(character)],
            Self::BadNumber(number) => vec![text(number)],
            _ => Vec::new(),
        }
    }
}

impl fmt::Display for LuaMessage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Expected { what, near } => write!(f, "'{what}' expected near {near}"),
            Self::ExpectedToClose { what, who, line, near } => {
                write!(f, "'{what}' expected (to close '{who}' at line {line}) near {near}")
            }
            Self::ExpectedName(near) => write!(f, "name expected near {near}"),
            Self::ExpectedFor(near) => write!(f, "'=' or 'in' expected near {near}"),
            Self::ExpectedEndOfFile(near) => write!(f, "end of file expected near {near}"),
            Self::MustBeLast(word) => write!(f, "'{word}' must be the last statement of its block"),
            Self::CannotAssign => f.write_str("can't assign to this (only a name or a table field)"),
            Self::NotAStatement => f.write_str("syntax error: this is a value, not a statement (a call or assignment)"),
            Self::UnexpectedSymbol(near) => write!(f, "unexpected symbol near {near}"),
            Self::UnexpectedCharacter(character) => write!(f, "unexpected character '{character}'"),
            Self::BadNumber(number) => write!(f, "malformed number '{number}' (Lua 5.0 has no hex numbers)"),
            Self::UnfinishedString => f.write_str("unfinished string"),
            Self::UnfinishedLongString => f.write_str("unfinished long string ('[[' without ']]')"),
            Self::UnfinishedLongComment => f.write_str("unfinished long comment ('--[[' without ']]')"),
            Self::NoLengthOperator => f.write_str("'#' isn't Lua 5.0: use table.getn(t) for a table's length"),
            Self::NoModuloOperator => f.write_str("'%' isn't Lua 5.0: use math.mod(a, b)"),
            Self::NoVarargExpression => {
                f.write_str("'...' can only end a parameter list in Lua 5.0: the arguments are in the table 'arg'")
            }
            Self::TooDeep => f.write_str("too many statements or values inside each other"),
        }
    }
}
