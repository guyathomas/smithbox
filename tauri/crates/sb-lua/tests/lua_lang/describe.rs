//! What the crate says about a script, as the text lines the C# generator writes (parity-app, ScriptLuaLang.Describe).

use sb_lua::lua_lang::{
    compile, decompile, names, parse, shift_jis, structure, tokenize, BlockId, ExprId, LuaExprKind, LuaProblem,
    LuaReference, LuaReferences, LuaSource, LuaStatKind, LuaToken, LuaTokenKind, LuaTree,
};
use sb_scripts::luainfo::Goal;
use serde_json::Value;
use std::collections::HashMap;
use std::fmt::Write;

/// Every line but the ones the C# throws for.
pub fn describe(src: &str) -> Vec<String> {
    let mut lines = Vec::new();
    let source = LuaSource::new(src);
    let mut problems = Vec::new();
    let tokens = tokenize(&source, Some(&mut problems), true);
    lines.push(line(
        "tokens",
        tokens.iter().map(|t| format!("{}{}:{}:{}:{}", letter(t), t.start, t.length, t.line, t.column)),
    ));
    lines.extend(problems.iter().map(|p| problem("lexer", p)));
    let without_comments: Vec<_> = tokens.into_iter().filter(|t| t.kind != LuaTokenKind::Comment).collect();
    assert_eq!(without_comments, tokenize(&source, None, false));

    let parse = parse(src);
    assert_eq!(parse.tokens, without_comments);
    assert_eq!(parse.tree.is_some(), parse.is_valid());
    check_texts(&source, &parse.tokens);
    lines.extend(parse.problems.iter().map(|p| problem("parser", p)));
    lines.push(line("globals", &parse.globals));
    lines.push(line(
        "definitions",
        parse.definitions.iter().map(|d| {
            let kind = if d.is_function { 'f' } else { 'v' };
            let level = if d.is_top_level { 't' } else { 'n' };
            format!("{}:{}:{}:{kind}{level}", d.name.as_deref().unwrap_or("?"), d.line, d.column)
        }),
    ));
    lines.push(line("statements", parse.top_level_statements.iter().map(|&(first, last)| range(first, last))));
    lines.push(line("locals", sorted(&parse.top_level_locals)));
    if let Some(tree) = &parse.tree {
        let mut out = String::from("tree ");
        block(&mut out, tree, tree.main());
        lines.push(out);

        let mut hash = Fnv::new();
        let statements = tree.all_statements(tree.main()).map(|s| {
            hash.add(parse.source_of(&tree[s]));
            let calls = tree.calls(s).map(|c| {
                hash.add(parse.source_of(&tree[c]));
                format!(",{}", range(tree[c].first, tree[c].last))
            });
            format!("{}{}", tree[s].first, calls.collect::<String>())
        });
        lines.push(line("calls", statements));
        lines.push(format!("sources {:x}", hash.0));
        let mut functions: Vec<(&str, ExprId)> = Vec::new();
        for (name, function) in tree.global_functions() {
            if !functions.iter().any(|f| f.0 == name) {
                functions.push((name, function));
            }
        }
        lines.push(line("functions", functions.iter().map(|&(name, f)| format!("{name}:{}", tree[f].first))));
    }

    let registrations = structure::registrations(&parse);
    lines.push(line(
        "registrations",
        registrations.iter().map(|r| format!("{}:{}", r.constant, r.name_token.map_or(-1, |token| token as i64))),
    ));
    lines.push(line(
        "constants",
        structure::list_constants(&parse)
            .iter()
            .map(|c| format!("{}:{:x}:{}:{}", c.name, c.value.to_bits(), c.first_line, c.last_line)),
    ));
    lines.push(line("defined", sorted(structure::defined_functions(&parse))));
    let references = LuaReferences::read(&parse);
    lines.push(line("spEffects", references.sp_effects.iter().map(reference)));
    lines.push(line("animations", references.animations.iter().map(reference)));

    lines.push(text("names", src, &names::apply(src)));
    let renames: HashMap<String, String> = parse
        .tokens
        .iter()
        .filter(|t| t.kind == LuaTokenKind::Name && t.length % 3 == 0)
        .map(|t| (parse.text(t).to_owned(), format!("{}_R", parse.text(t))))
        .collect();
    let rename_string =
        |s: &str| if s.encode_utf16().count().is_multiple_of(2) { format!("<{s}>") } else { s.to_owned() };
    lines.push(text("renamed", src, &structure::rename_script(&parse, rename_string, &renames)));
    let mut edited = Fnv::new();
    edited.add(&structure::insert_lines(src, &[(2, "A"), (0, "B"), (2, "C\r"), (1000000, "D"), (3, "E")]));
    edited.add(&structure::remove_lines(src, &[(2, 3), (5, 5), (1, 1), (3, 4)]));
    lines.push(format!("edited {:x}", edited.0));

    let bad = shift_jis::find_unencodable(src);
    lines.push(line("unencodable", bad.iter().map(|b| format!("{}:{}:{}", b.line, b.column, b.character))));
    lines.push(text("escaped", src, &compile::escape_trail_bytes(src)));
    match compile::compiler_source(src) {
        Ok(bytes) => {
            let mut hash = Fnv::new();
            bytes.iter().for_each(|&b| hash.unit(b.into()));
            lines.push(format!("bytes {:x}", hash.0));
        }
        Err(e) => {
            assert_eq!(Some(e), bad);
            lines.push("bytes".into());
        }
    }
    let incomplete = if decompile::is_incomplete(src) { "True" } else { "False" };
    lines.push(format!("incomplete {incomplete}"));
    lines
}

/// The lines that differ: what the C# says and what the crate says. Where the C# throws, only that nothing panics counts.
pub fn differences(src: &str, expected: &[String]) -> Vec<(String, String)> {
    let mut actual = describe(src);
    if expected == ["throws"] {
        return Vec::new();
    }
    let mut expected = expected.to_vec();
    if let Some(i) = expected.iter().position(|line| line == "escaped throws") {
        expected.insert(i + 1, "bytes".into());
        let actual_line = actual.iter().position(|line| line.starts_with("escaped")).unwrap();
        actual[actual_line] = "escaped throws".into();
    }
    if expected.iter().any(|line| line == "defined throws") {
        let actual_line = actual.iter().position(|line| line.starts_with("defined")).unwrap();
        actual[actual_line] = "defined throws".into();
    }
    let count = expected.len().max(actual.len());
    expected.resize(count, String::new());
    actual.resize(count, String::new());
    expected.into_iter().zip(actual).filter(|(e, a)| e != a).collect()
}

/// The functions that take a name or string rather than a script, on a case of the generator (StructureCases).
pub fn check_names(case: &Value) {
    let text = |key: &str| case[key].as_str().unwrap_or_else(|| panic!("no {key} in {case}"));
    let name = text("Name");
    let ids: Vec<(i32, i32)> = serde_json::from_value(case["Ids"].clone()).unwrap();
    let constants: Vec<(String, String)> = serde_json::from_value(case["Constants"].clone()).unwrap();
    let value = f64::from_bits(u64::from_str_radix(text("Value"), 16).unwrap());
    let (from, to) = ids[0];

    assert_eq!(structure::rename_id(name, from, to), text("RenameId"), "{case}");
    assert_eq!(structure::contains_id(name, from), case["ContainsId"], "{case}");
    assert_eq!(structure::rename_ids(name, &ids), text("RenameIds"), "{case}");
    assert_eq!(structure::copy_constant_name(name, &ids, value), text("CopyConstantName"), "{case}");
    let registration = structure::copy_registration_name(name, &ids, &constants);
    assert_eq!(registration, text("CopyRegistrationName"), "{case}");
    assert_eq!(structure::is_identifier(name), case["IsIdentifier"], "{case}");

    let goal = Goal {
        name: name.into(),
        logic_interrupt_name: case["Interrupt"].as_str().map(String::from),
        ..Default::default()
    };
    let functions = serde_json::from_value::<Vec<String>>(case["Functions"].clone()).unwrap();
    let functions = functions.iter().map(String::as_str).collect();
    assert_eq!(structure::owns_goal(&goal, &functions), case["OwnsGoal"], "{case}");
}

/// A token's text has the units of its place.
fn check_texts(source: &LuaSource, tokens: &[LuaToken]) {
    let units: Vec<u16> = source.as_str().encode_utf16().collect();
    assert_eq!(units.len(), source.len());
    for token in tokens.iter().filter(|t| t.kind != LuaTokenKind::Error) {
        let text: Vec<u16> = source.slice(token.start, token.length).encode_utf16().collect();
        assert_eq!(text, units[token.start..token.end()], "{token:?}");
    }
}

fn line(what: &str, items: impl IntoIterator<Item = impl AsRef<str>>) -> String {
    let items: Vec<_> = items.into_iter().collect();
    let joined = items.iter().map(AsRef::as_ref).collect::<Vec<&str>>().join(" ");
    // The C# always writes the space, but for the last line kinds that have nothing after them
    if joined.is_empty() && what == "unencodable" {
        what.into()
    } else {
        format!("{what} {joined}")
    }
}

fn text(what: &str, src: &str, text: &str) -> String {
    if text == src {
        what.into()
    } else {
        format!("{what} {text}")
    }
}

fn sorted(names: impl IntoIterator<Item = impl AsRef<str>>) -> Vec<String> {
    let mut names: Vec<String> = names.into_iter().map(|name| name.as_ref().to_owned()).collect();
    names.sort_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
    names
}

fn problem(what: &str, p: &LuaProblem) -> String {
    format!("{what} {}:{} {} {}", p.line, p.column, p.message.key(), p.message)
}

fn reference(r: &LuaReference) -> String {
    let uses: Vec<_> = r.uses.iter().map(|usage| format!("{}@{}", usage.call, usage.line)).collect();
    format!("{}:{}", r.id, uses.join(","))
}

fn letter(t: &LuaToken) -> char {
    match t.kind {
        LuaTokenKind::Name => 'n',
        LuaTokenKind::Keyword => 'k',
        LuaTokenKind::Number => 'd',
        LuaTokenKind::String => 's',
        LuaTokenKind::Comment => 'c',
        LuaTokenKind::Symbol => 'o',
        LuaTokenKind::EndOfFile => 'e',
        LuaTokenKind::Error => 'x',
    }
}

fn range(first: usize, last: usize) -> String {
    if first == last {
        first.to_string()
    } else {
        format!("{first}-{last}")
    }
}

fn block(o: &mut String, tree: &LuaTree, id: BlockId) {
    let node = &tree[id];
    write!(o, "{{{}", range(node.first, node.last)).unwrap();
    for stat in tree.stats_of(id) {
        write!(o, " ({} ", range(stat.first, stat.last)).unwrap();
        let list = |o: &mut String, exprs: &[ExprId]| exprs.iter().for_each(|&e| expr(o, tree, e));
        match &stat.kind {
            LuaStatKind::If { clauses, else_body } => {
                o.push_str("if");
                for clause in clauses {
                    expr(o, tree, clause.condition);
                    block(o, tree, clause.body);
                }
                if let Some(body) = else_body {
                    o.push_str("else");
                    block(o, tree, *body);
                }
            }
            LuaStatKind::Assign { targets, values } => {
                o.push_str("set");
                list(o, targets);
                o.push_str(" =");
                list(o, values);
            }
            LuaStatKind::Local { names, values } => {
                write!(o, "local {} =", names.join(",")).unwrap();
                list(o, values);
            }
            LuaStatKind::Call { call } => {
                o.push_str("do");
                expr(o, tree, *call);
            }
            LuaStatKind::Function { name, is_local, function } => {
                write!(o, "{}function {name}", if *is_local { "local " } else { "" }).unwrap();
                expr(o, tree, *function);
            }
            LuaStatKind::Return { values } => {
                o.push_str("return");
                list(o, values);
            }
            LuaStatKind::Loop { keyword, body } => {
                o.push_str(keyword);
                block(o, tree, *body);
            }
            LuaStatKind::Break => o.push_str("break"),
        }
        o.push(')');
    }
    o.push('}');
}

fn expr(o: &mut String, tree: &LuaTree, id: ExprId) {
    let node = &tree[id];
    write!(o, " ({} ", range(node.first, node.last)).unwrap();
    match &node.kind {
        LuaExprKind::Number(value) => write!(o, "#{:x}", value.to_bits()).unwrap(),
        LuaExprKind::String => o.push('"'),
        LuaExprKind::Constant(keyword) => o.push_str(keyword),
        LuaExprKind::Name(name) => write!(o, ":{name}").unwrap(),
        LuaExprKind::Field { object, name } => {
            write!(o, ".{name}").unwrap();
            expr(o, tree, *object);
        }
        LuaExprKind::Index { object, key } => {
            o.push_str("[]");
            expr(o, tree, *object);
            expr(o, tree, *key);
        }
        LuaExprKind::Call(call) => {
            write!(o, "call {}", call.method.as_deref().unwrap_or("-")).unwrap();
            expr(o, tree, call.callee);
            call.arguments.iter().for_each(|&a| expr(o, tree, a));
        }
        LuaExprKind::Function(f) => {
            write!(o, "fn {}{}", f.parameters.join(","), if f.is_vararg { "..." } else { "" }).unwrap();
            block(o, tree, f.body);
        }
        LuaExprKind::Binary { operator, left, right } => {
            o.push_str(operator);
            expr(o, tree, *left);
            expr(o, tree, *right);
        }
        LuaExprKind::Unary { operator, operand } => {
            write!(o, "u{operator}").unwrap();
            expr(o, tree, *operand);
        }
        LuaExprKind::Paren(inner) => {
            o.push_str("()");
            expr(o, tree, *inner);
        }
        LuaExprKind::Table(fields) => {
            o.push_str("{}");
            for field in fields {
                if let Some(key) = field.key {
                    o.push_str(" [");
                    expr(o, tree, key);
                    o.push_str("]=");
                } else if let Some(name) = &field.name {
                    write!(o, " {name}=").unwrap();
                }
                expr(o, tree, field.value);
            }
        }
    }
    o.push(')');
}

/// FNV-1a over UTF-16 units or bytes, each text followed by a separator
pub struct Fnv(pub u64);

impl Fnv {
    pub fn new() -> Self {
        Self(0xcbf29ce484222325)
    }

    pub fn unit(&mut self, unit: u32) {
        self.0 = (self.0 ^ u64::from(unit)).wrapping_mul(0x100000001b3);
    }

    pub fn add(&mut self, text: &str) {
        text.encode_utf16().for_each(|unit| self.unit(unit.into()));
        self.unit(0x10000);
    }
}
