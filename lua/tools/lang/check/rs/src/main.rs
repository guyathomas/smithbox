//! What the Rust says, as one text, against the hashes of what the C# says (../cs/Facts.cs).
use sb_lua::lua_lang::*;
use sb_scripts::luainfo::Goal;
use std::collections::{HashMap, HashSet};
use std::fmt::Write;
use std::io::Read;

fn h(s: &str, seed: u32) -> u32 {
    let mut h = 2166136261u32 ^ seed;
    for c in s.encode_utf16() {
        h = (h ^ u32::from(c)).wrapping_mul(16777619);
    }
    h ^ (h >> 15)
}

fn hash(s: &str) -> u64 {
    s.encode_utf16().fold(0xcbf29ce484222325, |h, c| (h ^ u64::from(c)).wrapping_mul(0x100000001b3))
}

fn bits(v: f64) -> String {
    format!("{:x}", v.to_bits())
}

fn problems(o: &mut String, list: &[LuaProblem], texts: &HashMap<String, String>) {
    o.push_str("\nP");
    for p in list {
        let message = match &p.message {
            LuaMessage::UnexpectedCharacter(c) if c.len_utf16() == 2 => "odd".into(),
            m => m.to_string(),
        };
        write!(o, "\n{}:{} {} {message}", p.line, p.column, p.message.key()).unwrap();
        // The localization file's text with the arguments put in is the same
        let mut text = texts[p.message.key()].clone();
        for (i, a) in p.message.arguments().iter().enumerate() {
            let a = match a {
                LuaArgument::Text(t) => t.clone(),
                LuaArgument::Key(k) => texts[*k].clone(),
            };
            // One at a time, from a mark no script has
            text = text.replace(&format!("{{{i}}}"), &format!("\u{10FFFF}{i}"));
            let at = text.find(&format!("\u{10FFFF}{i}")).unwrap();
            text.replace_range(at..at + 5, &a);
        }
        assert_eq!(text, p.message.to_string());
    }
}

fn of(mode: char, src: &str, texts: &HashMap<String, String>) -> String {
    let mut o = String::new();
    match mode {
        'f' => script(&mut o, src, true, texts),
        'l' => script(&mut o, src, false, texts),
        's' => structure(&mut o, src),
        'b' => bytes(&mut o, src),
        _ => panic!(),
    }
    o
}

struct Tree<'a> {
    parse: &'a LuaParseResult,
    tree: &'a LuaTree,
    full: bool,
}

fn script(o: &mut String, src: &str, full: bool, texts: &HashMap<String, String>) {
    let source = LuaSource::new(src);
    let mut found = Vec::new();
    let all = tokenize(&source, Some(&mut found), true);
    o.push('T');
    for t in &all {
        write!(o, " {},{},{},{},{}", t.kind as i32, t.start, t.length, t.line, t.column).unwrap();
        if full && t.kind != LuaTokenKind::Error {
            write!(o, ",{}", source.slice(t.start, t.length)).unwrap();
        }
        let is_word = matches!(t.kind, LuaTokenKind::Symbol | LuaTokenKind::Keyword);
        assert_eq!(t.word, if is_word { source.slice(t.start, t.length) } else { "" });
        assert!(!t.is(""));
    }
    problems(o, &found, texts);

    let parse = parse(src);
    assert_eq!(parse.source, source);
    let tk = &parse.tokens;
    let same = tk.iter().eq(all.iter().filter(|t| t.kind != LuaTokenKind::Comment));
    write!(o, "\nT2 {} {}", tk.len(), if same { "True" } else { "False" }).unwrap();
    problems(o, &parse.problems, texts);
    write!(o, "\nG {}\nD", parse.globals.join(" ")).unwrap();
    for d in &parse.definitions {
        let name = d.name.as_deref().unwrap_or("?");
        let (f, t) = (if d.is_function { 'f' } else { 'v' }, if d.is_top_level { 't' } else { 'n' });
        write!(o, " {name}:{}:{}{f}{t}", d.line, d.column).unwrap();
    }
    o.push_str("\nS");
    parse.top_level_statements.iter().for_each(|(a, b)| write!(o, " {a}-{b}").unwrap());
    write!(o, "\nL {}", sorted(parse.top_level_locals.iter().map(String::as_str)).join(" ")).unwrap();
    if let Some(tree) = &parse.tree {
        o.push_str("\nX ");
        Tree { parse: &parse, tree, full }.block(o, tree.main());
    }
    let names = names::apply(src);
    write!(o, "\nN {}", if names == src { "=" } else { &names }).unwrap();
    if !full {
        return;
    }

    write!(o, "\nN2 {}", names::apply(&names)).unwrap();
    if let Some(tree) = &parse.tree {
        o.push_str("\nF");
        let mut seen = HashSet::new();
        for (n, f) in tree.global_functions() {
            if seen.insert(n) {
                write!(o, " {n}:{}", tree[f].first).unwrap();
            }
        }
    }
    o.push_str("\nR");
    for r in structure::registrations(&parse) {
        write!(o, " {}:{}", r.constant, r.name_token.map_or(-1, |t| t as i64)).unwrap();
    }
    o.push_str("\nC");
    for c in structure::list_constants(&parse) {
        write!(o, " {}:{}:{}:{}", c.name, bits(c.value), c.first_line, c.last_line).unwrap();
    }
    let mut some: Vec<&str> = Vec::new();
    let mut seen = HashSet::new();
    some.extend(tk.iter().filter(|t| t.kind == LuaTokenKind::Name).map(|t| parse.text(t)).filter(|t| seen.insert(*t)));
    o.push_str("\nO ");
    let defined = structure::defined_functions(&parse);
    if parse.definitions.iter().any(|d| d.is_function && d.name.is_none()) {
        o.push_str("throws");
    } else {
        write!(o, "{} ", sorted(defined.iter().copied()).join(" ")).unwrap();
        for &n in some.iter().take(40) {
            let shorter = n.strip_suffix("_Activate").unwrap_or("-");
            let goal = |name: &str, interrupt: Option<&str>| Goal {
                name: name.into(),
                logic_interrupt_name: interrupt.map(String::from),
                ..Default::default()
            };
            for g in [goal(n, None), goal(shorter, None), goal("-", Some(n))] {
                o.push(if structure::owns_goal(&g, &defined) { '1' } else { '0' });
            }
        }
    }
    let refs = LuaReferences::read(&parse);
    for list in [&refs.sp_effects, &refs.animations] {
        o.push_str("\nU");
        for r in list {
            write!(o, " {}", r.id).unwrap();
            r.uses.iter().for_each(|u| write!(o, ",{}@{}", u.call, u.line).unwrap());
        }
    }
    let mut renames = HashMap::new();
    for &n in &some {
        match h(n, 0) {
            v if v % 5 == 0 => renames.insert(n.to_owned(), format!("{n}_{}", v % 100)),
            v if v % 25 == 1 => renames.insert(n.to_owned(), String::new()),
            v if v % 5 == 1 => renames.insert(n.to_owned(), format!("Ｘ{n}")),
            _ => None,
        };
    }
    let rename = |s: &str| match h(s, 0) % 4 {
        0 => s.to_owned(),
        1 => s.repeat(2),
        2 => "\"".into(),
        _ => String::new(),
    };
    write!(o, "\nM {}", structure::rename_script(&parse, rename, &renames)).unwrap();
    lines(o, src);

    o.push_str("\nE ");
    let bad = shift_jis::find_unencodable(src);
    if let Some(b) = &bad {
        let c = if b.character.len_utf16() == 2 { "odd".into() } else { b.character.to_string() };
        write!(o, "{}:{}:{c}", b.line, b.column).unwrap();
    }
    // The C# throws at a character of a quoted string it can't store
    let throws = tk.iter().any(|t| {
        let text = parse.text(t);
        t.kind == LuaTokenKind::String && !text.starts_with('[') && shift_jis::find_unencodable(text).is_some()
    });
    let escaped = compile::escape_trail_bytes(src);
    let compiled = compile::compiler_source(src);
    assert_eq!(compiled.as_ref().err(), bad.as_ref());
    if throws {
        o.push_str("\nB throws");
    } else {
        write!(o, "\nB {escaped}").unwrap();
        if let Ok(bytes) = compiled {
            assert_eq!(shift_jis::encode(&escaped).unwrap(), bytes);
            write!(o, "\n{}", hex(&bytes)).unwrap();
        }
    }
    write!(o, "\nJ {}\nI ", shift_jis::decode(src.as_bytes())).unwrap();
    let flag = |o: &mut String, b: bool| o.push(if b { '1' } else { '0' });
    flag(o, decompile::is_incomplete(src));
    flag(o, decompile::is_bytecode(src.as_bytes()));
    for t in tk.iter().take(60).filter(|t| t.kind != LuaTokenKind::Error) {
        flag(o, structure::is_identifier(parse.text(t)));
        flag(o, structure::is_identifier(&format!("{}\n", parse.text(t))));
    }
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02X}")).collect()
}

fn sorted<'a>(names: impl Iterator<Item = &'a str>) -> Vec<&'a str> {
    let mut names: Vec<_> = names.collect();
    names.sort_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
    names
}

fn lines(o: &mut String, src: &str) {
    let v = h(src, 77);
    let texts = ["L", "", "a\nb", "c\r", "表"];
    let added: Vec<(usize, &str)> = (0..v % 5)
        .map(|i| {
            let after = if h(src, 100 + i) % 9 == 8 { i32::MAX as usize } else { h(src, 200 + i) as usize % 12 };
            (after, texts[h(src, 300 + i) as usize % 5])
        })
        .collect();
    let removed: Vec<(usize, usize)> =
        (0..v / 5 % 5).map(|i| (h(src, 400 + i) as usize % 10, h(src, 500 + i) as usize % 12)).collect();
    write!(o, "\nI+ {}\nI- {}", structure::insert_lines(src, &added), structure::remove_lines(src, &removed)).unwrap();
}

impl Tree<'_> {
    fn node(&self, o: &mut String, n: &impl LuaNode) {
        write!(o, "{}-{} ", n.first(), n.last()).unwrap();
        if self.full {
            write!(o, "<{}>", self.parse.source_of(n)).unwrap();
        }
    }

    fn calls(&self, o: &mut String, calls: Calls) {
        calls.for_each(|c| write!(o, "{}.{} ", self.tree[c].first, self.tree[c].last).unwrap());
    }

    fn many(&self, o: &mut String, what: &str, list: &[ExprId]) {
        write!(o, "{what}[").unwrap();
        list.iter().for_each(|&e| self.expr(o, e));
        o.push(']');
    }

    fn block(&self, o: &mut String, id: BlockId) {
        let t = self.tree;
        o.push('{');
        self.node(o, &t[id]);
        if self.full {
            t.all_statements(id).for_each(|s| write!(o, "{}.{} ", t[s].first, t[s].last).unwrap());
        }
        assert!(t.stats_of(id).eq(t[id].stats.iter().map(|&s| &t[s])));
        for &s in &t[id].stats {
            o.push(';');
            self.node(o, &t[s]);
            if self.full {
                self.calls(o, t.calls(s));
                t.child_blocks(s).iter().for_each(|&b| write!(o, "/{}.{}", t[b].first, t[b].last).unwrap());
            }
            match &t[s].kind {
                LuaStatKind::If { clauses, else_body } => {
                    o.push_str("if");
                    for c in clauses {
                        self.expr(o, c.condition);
                        self.block(o, c.body);
                    }
                    if let Some(b) = else_body {
                        o.push_str("else");
                        self.block(o, *b);
                    }
                }
                LuaStatKind::Assign { targets, values } => {
                    self.many(o, "to", targets);
                    self.many(o, "is", values);
                }
                LuaStatKind::Local { names, values } => {
                    write!(o, "local {}", names.join(",")).unwrap();
                    self.many(o, "is", values);
                }
                LuaStatKind::Call { call } => {
                    assert!(t.call(*call).is_some());
                    o.push_str("call");
                    self.expr(o, *call);
                }
                LuaStatKind::Function { name, is_local, function } => {
                    assert!(t.function(*function).is_some());
                    write!(o, "{}function {name}", if *is_local { "local " } else { "" }).unwrap();
                    self.expr(o, *function);
                }
                LuaStatKind::Return { values } => self.many(o, "return", values),
                LuaStatKind::Loop { keyword, body } => {
                    o.push_str(keyword);
                    self.block(o, *body);
                }
                LuaStatKind::Break => o.push_str("break"),
            }
        }
        o.push('}');
    }

    fn expr(&self, o: &mut String, id: ExprId) {
        let t = self.tree;
        o.push('(');
        self.node(o, &t[id]);
        if self.full {
            self.calls(o, t.calls_in(id));
            if let Some(v) = t.as_number(id) {
                write!(o, "#{}", bits(v)).unwrap();
            }
        }
        match &t[id].kind {
            LuaExprKind::Number(v) => write!(o, "n{}", bits(*v)).unwrap(),
            LuaExprKind::String => o.push('s'),
            LuaExprKind::Constant(k) => o.push_str(k),
            LuaExprKind::Name(n) => {
                assert_eq!(t.name(id), Some(n.as_str()));
                write!(o, "${n}").unwrap()
            }
            LuaExprKind::Field { object, name } => {
                self.expr(o, *object);
                write!(o, ".{name}").unwrap();
            }
            LuaExprKind::Index { object, key } => {
                self.expr(o, *object);
                o.push_str("[]");
                self.expr(o, *key);
            }
            LuaExprKind::Call(c) => {
                self.expr(o, c.callee);
                if let Some(m) = &c.method {
                    write!(o, ":{m}").unwrap();
                }
                o.push('!');
                c.arguments.iter().for_each(|&a| self.expr(o, a));
            }
            LuaExprKind::Function(f) => {
                write!(o, "fn{}{}", f.parameters.join(","), if f.is_vararg { "..." } else { "." }).unwrap();
                self.block(o, f.body);
            }
            LuaExprKind::Binary { operator, left, right } => {
                self.expr(o, *left);
                o.push_str(operator);
                self.expr(o, *right);
            }
            LuaExprKind::Unary { operator, operand } => {
                write!(o, "u{operator}").unwrap();
                self.expr(o, *operand);
            }
            LuaExprKind::Paren(inner) => {
                o.push('p');
                self.expr(o, *inner);
            }
            LuaExprKind::Table(fields) => {
                o.push('t');
                for f in fields {
                    if let Some(k) = f.key {
                        o.push('k');
                        self.expr(o, k);
                    }
                    if let Some(n) = &f.name {
                        write!(o, "m{n}").unwrap();
                    }
                    o.push('=');
                    self.expr(o, f.value);
                }
            }
        }
        o.push(')');
    }
}

fn structure(o: &mut String, src: &str) {
    let f: Vec<&str> = src.split('\u{1}').collect();
    let name = f[0];
    let ids: Vec<(i32, i32)> = f[1]
        .split(',')
        .map(|p| p.split_once(':').unwrap())
        .map(|(a, b)| (a.parse().unwrap(), b.parse().unwrap()))
        .collect();
    let value = f64::from_bits(u64::from_str_radix(f[2], 16).unwrap());
    let constants: Vec<(String, String)> = f[3]
        .split('\u{3}')
        .filter(|p| !p.is_empty())
        .map(|p| p.split_once('\u{2}').unwrap())
        .map(|(a, b)| (a.into(), b.into()))
        .collect();
    let functions: HashSet<&str> = f[4].split('\u{2}').collect();
    let flag = |b: bool| if b { '1' } else { '0' };
    for &(a, b) in &ids {
        write!(o, "\n{}{}", structure::rename_id(name, a, b), flag(structure::contains_id(name, a))).unwrap();
    }
    write!(o, "\n{}", structure::rename_ids(name, &ids)).unwrap();
    write!(o, "\n{}", structure::copy_constant_name(name, &ids, value)).unwrap();
    write!(o, "\n{}", structure::copy_registration_name(name, &ids, &constants)).unwrap();
    let interrupt = (f[5] != "\u{4}").then(|| f[5].to_owned());
    let goal = Goal { name: name.into(), logic_interrupt_name: interrupt, ..Default::default() };
    write!(o, "\n{}{}", flag(structure::owns_goal(&goal, &functions)), flag(structure::is_identifier(name))).unwrap();
    if !name.contains("\r\n") {
    for i in 0..4 {
        write!(o, "\n{}", structure::battle_template(name, i % 2 == 1, i / 2 == 1)).unwrap();
    }
    write!(o, "\n{}\n{}", structure::logic_template(name, false), structure::logic_template(name, true)).unwrap();
    }
    lines(o, src);
}

fn bytes(o: &mut String, src: &str) {
    let data: Vec<u8> = (0..src.len()).step_by(2).map(|i| u8::from_str_radix(&src[i..i + 2], 16).unwrap()).collect();
    let text = shift_jis::decode(&data);
    let all = shift_jis::find_unencodable(&text).is_none();
    write!(o, "{text}\n{}\n{}", if all { "True" } else { "False" }, hex(&shift_jis::encode(&text).unwrap())).unwrap();
}

fn main() {
    std::thread::Builder::new().stack_size(1 << 30).spawn(run).unwrap().join().unwrap();
}

fn run() {
    let args: Vec<String> = std::env::args().collect();
    let file = "/home/user/wt/lua-lang/src/Smithbox.Data/Assets/Localization/English/Lua-Editor.json";
    let file: serde_json::Value = serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
    let text = |v: &serde_json::Value| v.as_str().unwrap().to_owned();
    let texts: HashMap<_, _> =
        file["Entries"].as_array().unwrap().iter().map(|e| (text(&e["Key"]), text(&e["Text"]))).collect();
    if args[1] == "show" {
        let mode = args[2].chars().next().unwrap();
        print!("{}", of(mode, &std::fs::read_to_string(&args[3]).unwrap(), &texts));
        return;
    }
    for path in &args[1..] {
        let mut data = std::io::BufReader::new(std::fs::File::open(path).unwrap());
        let (mut n, mut failed, mut throws) = (0, 0, 0);
        let mut mode = [0; 1];
        while data.read_exact(&mut mode).is_ok() {
            let mut length = [0; 4];
            data.read_exact(&mut length).unwrap();
            let mut src = vec![0; u32::from_le_bytes(length) as usize];
            data.read_exact(&mut src).unwrap();
            let src = String::from_utf8(src).unwrap();
            let mut expected = [0; 8];
            data.read_exact(&mut expected).unwrap();
            let expected = u64::from_le_bytes(expected);
            n += 1;
            let mode = char::from(mode[0]);
            let facts = of(mode, &src, &texts);
            if expected == hash("THROWS") {
                throws += 1;
            } else if hash(&facts) != expected {
                failed += 1;
                if std::env::var("ALL").is_ok() { println!("ALL {mode} {}", src.chars().take(60).collect::<String>().replace("\n", " ")); } else if failed <= 8 {
                    std::fs::write(format!("/home/user/lua-ref/lang/check/out/fail{failed}.{mode}"), &src).unwrap();
                    println!("  differs, mode {mode}: {:?}", src.chars().take(300).collect::<String>());
                }
            }
        }
        println!("{path}: {n} compared, {failed} differ, {throws} the C# throws at");
    }
}
