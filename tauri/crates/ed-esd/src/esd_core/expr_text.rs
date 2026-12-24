//! Expressions as text that can be edited, and back: `GetEventFlag(1234) == 1 && f57(0) != 1 || arg0 > 2.5f`.
//!
//! - A function goes by its name in the catalogue when no other has it, else by `f<id>`. In the place of an argument that is
//!   an enum, a value goes by its name.
//! - Whole numbers, also as `0x1F`; `1.5f` is a float and `1.5` a double; `"text"`.
//! - `arg0`, or `arg[...]` for a computed place. `r0` to `r7` are the registers, and `(r0 = ...)` sets one. `CallStatus`,
//!   `CallDone`, `op8D(...)`, `op9A(...)`, and `call[...](...)` for a computed function.
//! - `*` and `/` come first, then `+` and `-`, comparisons, `&&` and `||`, each from left to right.
//!
//! The marks of the bytecode follow no rule in the game's files, so the text is without them. [`recompile`] keeps the old
//! ones on the parts that are the same.

use std::fmt::{self, Display, Formatter};

use sb_params::{format_f32, format_f64};

use super::catalog::{ArgDef, CallDef, KindCatalog};
use super::expr::{
    binary_name, Expr, CALL_STATUS, CALL_STATUS_DONE, END, LOAD, MACHINE_ARG, MAX_DEPTH, SEPARATOR, STOP_IF_FALSE,
    STORE,
};

/// Why a text is no expression.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, ts_rs::TS)]
pub struct ParseError {
    /// A localization key.
    pub key: &'static str,
    /// In UTF-16 units.
    pub position: usize,
}

type Result<T = ()> = std::result::Result<T, ParseError>;

const TOO_DEEP: &str = "ESD_Text_Too_Deep";

/// `arg` is the argument that the expression is given for.
pub fn format(expr: &Expr, catalog: Option<&KindCatalog>, arg: Option<&ArgDef>) -> String {
    Shown { expr, catalog, arg }.to_string()
}

/// `arg` as for [`format`]. The result has no marks, and whole numbers in their shortest form.
pub fn parse(text: &str, catalog: Option<&KindCatalog>, arg: Option<&ArgDef>) -> Result<Expr> {
    let tokens = lex(text)?;
    let end = text.encode_utf16().count();
    let mut parser = Parser { tokens: &tokens, end, catalog, code: Vec::new(), nesting: 0 };
    parser.expression(1, arg)?;
    if !parser.tokens.is_empty() {
        return parser.fail("ESD_Text_Unexpected");
    }
    parser.code.push(END);
    // A long row of operators is nested too, without any brackets
    Expr::decode(&parser.code).ok_or(ParseError { key: TOO_DEEP, position: 0 })
}

/// The code for a text. `arg` as for [`format`].
pub fn compile(text: &str, catalog: Option<&KindCatalog>, arg: Option<&ArgDef>) -> Result<Vec<u8>> {
    parse(text, catalog, arg).map(|expr| expr.encode())
}

/// The code for a new text of an expression. What is the same in both keeps its bytes. `arg` as for [`format`].
pub fn recompile(old: &[u8], text: &str, catalog: Option<&KindCatalog>, arg: Option<&ArgDef>) -> Result<Vec<u8>> {
    let mut expr = parse(text, catalog, arg)?;
    if let Some(old) = Expr::decode(old) {
        expr = merge(&old, expr);
    }
    // The old marks add to the depth
    readable(&expr).ok_or(ParseError { key: TOO_DEEP, position: 0 })
}

/// `new`, which has no marks, with the marks and the forms of whole numbers that `old` has where the two are the same.
fn merge(old: &Expr, mut new: Expr) -> Expr {
    let mut marks = Vec::new();
    let mut from = old;
    while let Expr::Unary { op: op @ (SEPARATOR | STOP_IF_FALSE), value } = from {
        marks.push(*op);
        from = value;
    }
    let is_same = match (from, &mut new) {
        (Expr::Int { value: old, is_long: was_long }, Expr::Int { value, is_long }) if *old == *value => {
            *is_long = *was_long;
            true
        }
        (Expr::Call(old), Expr::Call(new)) => old.len() == new.len(),
        (Expr::Binary { op: old, .. }, Expr::Binary { op: new, .. })
        | (Expr::Unary { op: old, .. }, Expr::Unary { op: new, .. }) => old == new,
        (old, new) => *old == *new,
    };
    if !is_same {
        return new;
    }
    for (child, old) in new.children_mut().iter_mut().zip(from.children()) {
        *child = merge(old, std::mem::replace(child, Expr::int(0)));
    }
    marks.into_iter().rev().fold(new, |value, mark| Expr::unary(mark, value))
}

/// The code, unless the expression is nested too deep to be read again.
fn readable(expr: &Expr) -> Option<Vec<u8>> {
    Some(expr.encode()).filter(|code| Expr::decode(code).is_some())
}

/// The expression with another node at a path; an empty path is the whole of it, also of damaged code. The rest keeps its
/// bytes. `None` when there is nothing at the path, or the result is nested too deep.
pub fn replace_at(code: &[u8], path: &[usize], node: Expr) -> Option<Vec<u8>> {
    if path.is_empty() {
        return readable(&node);
    }
    let mut root = Expr::decode(code)?;
    *root.at_mut(path)? = node;
    readable(&root)
}

/// The right side that a new operator starts with: one that leaves the left side as it is, where there is one, and 0 for
/// comparisons.
pub fn wrap_default(op: u8) -> i32 {
    match binary_name(op) {
        "&&" | "*" | "/" => 1,
        _ => 0,
    }
}

/// An operator around a value.
pub fn wrap(left: Expr, op: u8) -> Expr {
    Expr::binary(op, left, Expr::int(wrap_default(op)))
}

/// A call of a function, with the default for each argument that it must have.
pub fn new_call(def: &CallDef) -> Expr {
    let args = def.args.iter().filter(|arg| !arg.optional).take(6).map(|arg| Expr::default_of(&arg.value_type));
    Expr::Call([Expr::int(def.id)].into_iter().chain(args).collect())
}

/// Code without marks and with whole numbers in their shortest form: the same for expressions that mean the same.
pub fn canonical(expr: &Expr) -> Vec<u8> {
    fn clean(node: &mut Expr) {
        while let Expr::Unary { op: SEPARATOR | STOP_IF_FALSE, value } = node {
            *node = std::mem::replace(value, Expr::int(0));
        }
        match node {
            Expr::Int { value, .. } => *node = Expr::int(*value),
            _ => node.children_mut().iter_mut().for_each(clean),
        }
    }
    let mut expr = expr.clone();
    clean(&mut expr);
    expr.encode()
}

/// The function that a name stands for. With `f<id>` it can be any number.
pub fn function_id(name: &str, catalog: Option<&KindCatalog>) -> Option<i64> {
    let named = || catalog?.function_names.get(name).copied().flatten();
    numbered(name).or_else(|| named().map(i64::from))
}

/// What a function is called in text.
pub fn function_name(id: i32, catalog: Option<&KindCatalog>) -> String {
    let named = catalog.and_then(|catalog| {
        let name = catalog.function(id)?.name.as_ref()?;
        (catalog.function_names.get(name) == Some(&Some(id))).then(|| name.clone())
    });
    named.unwrap_or_else(|| format!("f{id}"))
}

/// C# reads the text by UTF-16 units, so what takes two of them is no letter. Unlike C#, this also takes a few marks for
/// letters and signs such as `½` for digits. In an expression those are an error either way.
fn is_letter(c: char) -> bool {
    c.len_utf16() == 1 && c.is_alphabetic() && !c.is_numeric()
}

fn is_digit(c: char) -> bool {
    c.len_utf16() == 1 && c.is_numeric() && !c.is_alphabetic()
}

pub(crate) fn is_word(c: char) -> bool {
    is_letter(c) || is_digit(c) || c == '_'
}

/// Whether text can have this as a name.
pub(crate) fn is_identifier(name: &str) -> bool {
    name.starts_with(|c| is_letter(c) || c == '_') && name.chars().all(is_word)
}

fn numbered(name: &str) -> Option<i64> {
    name.strip_prefix('f')?.parse().ok()
}

fn arg_index(name: &str) -> Option<i32> {
    name.strip_prefix("arg")?.parse().ok()
}

fn register(name: &str) -> Option<u8> {
    match name.as_bytes() {
        [b'r', digit @ b'0'..=b'7'] => Some(digit - b'0'),
        _ => None,
    }
}

/// The name of an enum's value, unless another value has it too or it means something else in text.
fn enum_name<'a>(value: i32, catalog: Option<&'a KindCatalog>, arg: Option<&ArgDef>) -> Option<&'a str> {
    let values = &catalog?.enum_of(arg?)?.values;
    let name = values.get(&i64::from(value))?;
    let is_reserved = matches!(&**name, "CallStatus" | "CallDone" | "op8D" | "op9A" | "call")
        || arg_index(name).is_some()
        || register(name).is_some()
        || numbered(name).is_some();
    let is_clear = is_identifier(name) && !is_reserved && values.values().filter(|other| *other == name).count() == 1;
    is_clear.then_some(name)
}

/// How tight an operator binds.
fn precedence(op: u8) -> u8 {
    match binary_name(op) {
        "*" | "/" => 5,
        "+" | "-" => 4,
        "&&" => 2,
        "||" => 1,
        _ => 3,
    }
}

struct Shown<'a> {
    expr: &'a Expr,
    catalog: Option<&'a KindCatalog>,
    arg: Option<&'a ArgDef>,
}

impl Display for Shown<'_> {
    fn fmt(&self, f: &mut Formatter) -> fmt::Result {
        let as_arg = |expr, arg| Shown { expr, catalog: self.catalog, arg };
        let shown = |expr| as_arg(expr, None);
        match self.expr.strip() {
            Expr::Int { value, .. } => match enum_name(*value, self.catalog, self.arg) {
                Some(name) => f.write_str(name),
                None => write!(f, "{value}"),
            },
            Expr::Float(value) => write!(f, "{}f", with_point(format_f32(*value))),
            Expr::Double(value) => f.write_str(&with_point(format_f64(*value))),
            Expr::Text(text) => {
                let text = text.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n").replace('\r', "\\r");
                write!(f, "\"{}\"", text.replace('\t', "\\t"))
            }
            Expr::Leaf(CALL_STATUS) => f.write_str("CallStatus"),
            Expr::Leaf(CALL_STATUS_DONE) => f.write_str("CallDone"),
            Expr::Leaf(op) => write!(f, "r{}", op.wrapping_sub(LOAD)),
            call @ Expr::Call(parts) => {
                let id = call.function_id();
                match (id, parts.first()) {
                    (Some(id), _) => f.write_str(&function_name(id, self.catalog))?,
                    (None, Some(function)) => write!(f, "call[{}]", shown(function))?,
                    (None, None) => {}
                }
                let def = id.and_then(|id| self.catalog?.function(id));
                f.write_str("(")?;
                for (index, arg) in parts.iter().skip(1).enumerate() {
                    let before = if index > 0 { ", " } else { "" };
                    write!(f, "{before}{}", as_arg(arg, def.and_then(|def| def.args.get(index))))?;
                }
                f.write_str(")")
            }
            Expr::Binary { op, sides } => {
                for (index, side) in sides.iter().enumerate() {
                    if index == 1 {
                        write!(f, " {} ", binary_name(*op))?;
                    }
                    // Those that bind as tight go from left to right, so only the right side needs brackets for them
                    match side.strip() {
                        Expr::Binary { op: inner, .. } if precedence(*inner) < precedence(*op) + index as u8 => {
                            write!(f, "({})", shown(side))?;
                        }
                        _ => write!(f, "{}", shown(side))?,
                    }
                }
                Ok(())
            }
            Expr::Unary { op: op @ STORE..LOAD, value } => write!(f, "(r{} = {})", op - STORE, shown(value)),
            Expr::Unary { op: MACHINE_ARG, value } => match value.strip() {
                Expr::Int { value: index @ 0.., .. } => write!(f, "arg{index}"),
                _ => write!(f, "arg[{}]", shown(value)),
            },
            Expr::Unary { op, value } => write!(f, "op{op:02X}({})", shown(value)),
        }
    }
}

/// So that it can't be read as a whole number.
fn with_point(number: String) -> String {
    if number.bytes().all(|b| b.is_ascii_digit() || b == b'-') {
        number + ".0"
    } else {
        number
    }
}

#[derive(Debug, PartialEq)]
enum Token<'a> {
    Int(i64),
    Float(f64),
    Double(f64),
    Text(String),
    Name(&'a str),
    Sign(&'static str),
}

/// The longer ones first.
const SIGNS: [&str; 18] =
    ["&&", "||", "<=", ">=", "==", "!=", "<", ">", "+", "-", "*", "/", "=", "(", ")", "[", "]", ","];

struct Lexer<'a> {
    rest: &'a str,
    /// In UTF-16 units.
    position: usize,
}

/// The tokens with their positions.
fn lex(text: &str) -> Result<Vec<(Token<'_>, usize)>> {
    if let Some(index) = text.find('\0') {
        // It would end a text in the code
        return Err(ParseError { key: "ESD_Text_Bad_Char", position: text[..index].encode_utf16().count() });
    }
    let mut lexer = Lexer { rest: text, position: 0 };
    let mut tokens = Vec::new();
    loop {
        lexer.take_while(char::is_whitespace);
        let position = lexer.position;
        let mut next = lexer.rest.chars();
        let (token, key) = match (next.next(), next.next()) {
            (None, _) => return Ok(tokens),
            (Some(c), _) | (Some('.'), Some(c)) if is_digit(c) => (lexer.number(), "ESD_Text_Bad_Number"),
            (Some(c), _) if is_letter(c) || c == '_' => (Some(Token::Name(lexer.take_while(is_word))), ""),
            (Some('"'), _) => (lexer.text(), "ESD_Text_Unclosed_String"),
            _ => (lexer.sign(), "ESD_Text_Bad_Char"),
        };
        tokens.push((token.ok_or(ParseError { key, position })?, position));
    }
}

impl<'a> Lexer<'a> {
    fn take(&mut self, bytes: usize) -> &'a str {
        let (taken, rest) = self.rest.split_at(bytes);
        self.position += taken.encode_utf16().count();
        self.rest = rest;
        taken
    }

    fn take_while(&mut self, is_part: impl Fn(char) -> bool) -> &'a str {
        self.take(self.rest.find(|c| !is_part(c)).unwrap_or(self.rest.len()))
    }

    fn number(&mut self) -> Option<Token<'a>> {
        let from = self.rest;
        if from.starts_with("0x") || from.starts_with("0X") {
            self.take(2);
            let value = u64::from_str_radix(self.take_while(|c| c.is_ascii_hexdigit()), 16).ok()? as i64;
            // What fits 32 bits is meant as the bits of a number with a sign: 0xFFFFFFFF is -1
            return Some(Token::Int(u32::try_from(value).map_or(value, |bits| (bits as i32).into())));
        }
        let mut is_real = self.take_while(|c| is_digit(c) || c == '.').contains('.');
        if self.rest.starts_with(['e', 'E']) {
            is_real = true;
            self.take(1);
            if self.rest.starts_with(['+', '-']) {
                self.take(1);
            }
            self.take_while(is_digit);
        }
        let digits = &from[..from.len() - self.rest.len()];
        if self.rest.starts_with(['f', 'F']) {
            self.take(1);
            return digits.parse().ok().map(Token::Float);
        }
        if is_real {
            digits.parse().ok().map(Token::Double)
        } else {
            digits.parse().ok().map(Token::Int)
        }
    }

    fn text(&mut self) -> Option<Token<'a>> {
        let mut text = String::new();
        let mut chars = self.rest.char_indices().skip(1);
        loop {
            text.push(match chars.next()? {
                (index, '"') => {
                    self.take(index + 1);
                    return Some(Token::Text(text));
                }
                (_, '\\') => match chars.next()?.1 {
                    'n' => '\n',
                    'r' => '\r',
                    't' => '\t',
                    c => c,
                },
                (_, c) => c,
            });
        }
    }

    fn sign(&mut self) -> Option<Token<'a>> {
        let sign = SIGNS.into_iter().find(|sign| self.rest.starts_with(sign))?;
        self.take(sign.len());
        Some(Token::Sign(sign))
    }
}

/// Writes the code while it reads: in both, the parts of an expression have the same order.
struct Parser<'a> {
    tokens: &'a [(Token<'a>, usize)],
    /// The position behind the last token.
    end: usize,
    catalog: Option<&'a KindCatalog>,
    code: Vec<u8>,
    /// How many brackets are open.
    nesting: usize,
}

impl<'a> Parser<'a> {
    /// The position of the next token.
    fn position(&self) -> usize {
        self.tokens.first().map_or(self.end, |(_, position)| *position)
    }

    fn fail<T>(&self, key: &'static str) -> Result<T> {
        Err(ParseError { key, position: self.position() })
    }

    fn next(&mut self) -> Option<&'a Token<'a>> {
        let ((token, _), rest) = self.tokens.split_first()?;
        self.tokens = rest;
        Some(token)
    }

    /// Whether this is next.
    fn is_at(&self, sign: &str) -> bool {
        matches!(self.tokens.first(), Some((Token::Sign(next), _)) if *next == sign)
    }

    fn skip(&mut self, sign: &str) -> bool {
        let is_next = self.is_at(sign);
        if is_next {
            self.next();
        }
        is_next
    }

    fn expect(&mut self, sign: &str) -> Result {
        if self.skip(sign) {
            return Ok(());
        }
        self.fail(match sign {
            "(" => "ESD_Text_Expected_Open",
            ")" => "ESD_Text_Expected_Close",
            _ => "ESD_Text_Expected_Bracket",
        })
    }

    /// With all operators that bind at least as tight as `lowest`.
    fn expression(&mut self, lowest: u8, arg: Option<&ArgDef>) -> Result {
        self.value(arg)?;
        while let Some((Token::Sign(sign), _)) = self.tokens.first() {
            let op = (0x8C..=0x99).find(|op| binary_name(*op) == *sign);
            let Some(op) = op.filter(|op| precedence(*op) >= lowest) else { break };
            self.next();
            self.expression(precedence(op) + 1, None)?;
            self.code.push(op);
        }
        Ok(())
    }

    /// An expression in brackets of any kind. C# takes any depth, until it runs out of stack.
    fn inner(&mut self, arg: Option<&ArgDef>) -> Result {
        if self.nesting == MAX_DEPTH {
            return self.fail(TOO_DEEP);
        }
        self.nesting += 1;
        self.expression(1, arg)?;
        self.nesting -= 1;
        Ok(())
    }

    fn value(&mut self, arg: Option<&ArgDef>) -> Result {
        let start = self.position();
        let is_negative = self.skip("-");
        let sign = if is_negative { -1 } else { 1 };
        let position = self.position();
        match self.next() {
            Some(Token::Int(value)) => return self.int(value.wrapping_mul(sign), position).map(drop),
            Some(Token::Float(value)) => Expr::Float((value * sign as f64) as f32).write(&mut self.code),
            Some(Token::Double(value)) => Expr::Double(value * sign as f64).write(&mut self.code),
            // There is no code for the negation of anything else
            _ if is_negative => return Err(ParseError { key: "ESD_Text_No_Negation", position: start }),
            Some(Token::Text(text)) => Expr::Text(text.clone()).write(&mut self.code),
            Some(Token::Name(name)) => return self.name(name, position, arg),
            Some(Token::Sign("(")) => {
                let store = match self.tokens {
                    [(Token::Name(name), _), (Token::Sign("="), _), rest @ ..] => register(name).zip(Some(rest)),
                    _ => None,
                };
                if let Some((register, rest)) = store {
                    self.tokens = rest;
                    self.inner(None)?;
                    self.code.push(STORE + register);
                } else {
                    self.inner(arg)?;
                }
                return self.expect(")");
            }
            Some(Token::Sign(_)) => return Err(ParseError { key: "ESD_Text_Unexpected", position }),
            None => return Err(ParseError { key: "ESD_Text_Unexpected_End", position }),
        }
        Ok(())
    }

    fn int(&mut self, value: i64, position: usize) -> Result<i32> {
        let value = i32::try_from(value).map_err(|_| ParseError { key: "ESD_Text_Int_Range", position })?;
        Expr::int(value).write(&mut self.code);
        Ok(value)
    }

    fn name(&mut self, name: &str, position: usize, arg: Option<&ArgDef>) -> Result {
        if self.is_at("(") || name == "call" && self.is_at("[") {
            return self.call(name, position);
        }
        if name == "CallStatus" {
            self.code.push(CALL_STATUS);
        } else if name == "CallDone" {
            self.code.push(CALL_STATUS_DONE);
        } else if let Some(register) = register(name) {
            self.code.push(LOAD + register);
        } else if name == "arg" && self.skip("[") {
            self.inner(None)?;
            self.expect("]")?;
            self.code.push(MACHINE_ARG);
        } else if let Some(index) = arg_index(name) {
            self.int(index.into(), position)?;
            self.code.push(MACHINE_ARG);
        } else {
            let values = arg.and_then(|arg| self.catalog?.enum_of(arg)).map(|of| &of.values);
            let mut named = values.into_iter().flatten().filter(|(_, other)| *other == name);
            match (named.next(), named.next()) {
                (Some((value, _)), None) => self.int(*value, position)?,
                _ => return Err(ParseError { key: "ESD_Text_Unknown_Name", position }),
            };
        }
        Ok(())
    }

    fn call(&mut self, name: &str, position: usize) -> Result {
        let mut def = None;
        if let "op8D" | "op9A" = name {
            self.expect("(")?;
            self.inner(None)?;
            self.expect(")")?;
            self.code.push(if name == "op8D" { 0x8D } else { 0x9A });
            return Ok(());
        } else if name == "call" {
            self.expect("[")?;
            self.inner(None)?;
            self.expect("]")?;
        } else if let Some(id) = function_id(name, self.catalog) {
            let id = self.int(id, position)?;
            def = self.catalog.and_then(|catalog| catalog.function(id));
        } else {
            let is_ambiguous = self.catalog.is_some_and(|catalog| catalog.function_names.contains_key(name));
            let key = if is_ambiguous { "ESD_Text_Ambiguous_Name" } else { "ESD_Text_Unknown_Function" };
            return Err(ParseError { key, position });
        }
        self.expect("(")?;
        let mut count = 0;
        if !self.is_at(")") {
            loop {
                self.inner(def.and_then(|def| def.args.get(count)))?;
                count += 1;
                if !self.skip(",") {
                    break;
                }
            }
        }
        self.expect(")")?;
        if count > 6 {
            return Err(ParseError { key: "ESD_Text_Too_Many_Args", position });
        }
        self.code.push(0x84 + count as u8);
        Ok(())
    }
}
