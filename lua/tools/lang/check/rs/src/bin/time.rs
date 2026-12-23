//! Scripts of some MB of each kind, at a size and at four times it: the time should be four times as well.
use sb_lua::lua_lang::*;
use std::collections::HashMap;
use std::time::Instant;
fn all(text: &str) -> [f64; 7] {
    let mut out = [0.0; 7];
    let mut t = Instant::now();
    let mut lap = |i: usize| { out[i] = t.elapsed().as_secs_f64(); t = Instant::now(); };
    let source = LuaSource::new(text);
    let tokens = tokenize(&source, Some(&mut Vec::new()), true);
    lap(0);
    let p = parse(text);
    lap(1);
    let r = LuaReferences::read(&p);
    lap(2);
    let n = names::apply(text);
    lap(3);
    let renames: HashMap<_, _> = p.tokens.iter().filter(|t| t.kind == LuaTokenKind::Name).take(1000).map(|t| (p.text(t).to_owned(), "x".to_owned())).collect();
    let s = structure::rename_script(&p, |s| structure::rename_ids(s, &[(1, 2), (0, 5)]), &renames);
    structure::list_constants(&p); structure::registrations(&p); structure::defined_functions(&p);
    lap(4);
    if let Some(tree) = &p.tree {
        let mut c = 0;
        for s in tree.all_statements(tree.main()) { c += tree.calls(s).count() + tree.child_blocks(s).len(); }
        for f in 0..1 { c += f; }
        std::hint::black_box(c);
    }
    lap(5);
    let b = compile::compiler_source(text);
    let d = shift_jis::decode(text.as_bytes());
    let l = structure::insert_lines(text, &[(5, "x")]);
    lap(6);
    std::hint::black_box((tokens, r, n, s, b, d, l));
    out
}
fn main() {
    let many = |n: usize, f: &dyn Fn(usize) -> String| (0..n).map(f).collect::<String>();
    let kinds: Vec<(&str, Box<dyn Fn(usize) -> String>)> = vec![
        ("fields of a table", Box::new(move |n| format!("x = {{{}}}", many(n, &|i| format!("[{i}] = {i}, a{i} = {{}}, "))))),
        ("one string, not ASCII", Box::new(move |n| format!("x = \"{}\"", "表ソ\\n".repeat(n)))),
        ("one long string", Box::new(move |n| format!("x = [[{}]]", "表ソ\n]a".repeat(n)))),
        ("comments", Box::new(move |n| "--[[表\n]]--ソ\n".repeat(n))),
        ("one name", Box::new(move |n| format!("{} = 1", "表a".repeat(n)))),
        ("locals", Box::new(move |n| many(n, &|i| format!("local a{i} = {i}\n")))),
        ("one local many times", Box::new(move |n| "local a = 1 a = 2 ".repeat(n))),
        ("globals", Box::new(move |n| many(n, &|i| format!("a{i} = {i} ")))),
        ("elseif", Box::new(move |n| format!("if a then {} end", many(n, &|i| format!("elseif a == {i} then b({i}) "))))),
        ("60 levels, many", Box::new(move |n| many(n / 20, &|_| format!("x = {}1{} ", "(".repeat(60), ")".repeat(60))))),
        ("9000 levels, some", Box::new(move |n| many(n / 9000, &|_| format!("x = {}1{} ", "f{".repeat(9000), "}".repeat(9000))))),
        ("battle activate", Box::new(move |n| many(n, &|i| format!("local f1_local{i} = {{}} Common_Battle_Activate(a, b, f1_local{i}, f1_local{i}, f1_local1, f1_local2) ")))),
        ("battle activate in functions", Box::new(move |n| many(n, &|i| format!("function f() local f{i}_local1 = {{}} Common_Battle_Activate(a, b, f{i}_local1, f{i}_local1, f{i}_local1) end ")))),
        ("reserved names", Box::new(move |n| format!("{}{}", many(n, &|i| format!("dist{i} = 1 ")), many(n, &|i| format!("function f() local f{i}_local0 = a:GetDist() local f{i}_local1 = a:GetDist() end "))))),
        ("reserved names, main chunk", Box::new(move |n| format!("{}{}", many(n, &|i| format!("dist{i} = 1 ")), many(n, &|i| format!("local f{i}_local0 = a:GetDist() "))))),
        ("uses of one name", Box::new(move |n| format!("local f1_local0 = a:GetDist() {}", "b(f1_local0) ".repeat(n)))),
        ("uses in functions", Box::new(move |n| "function f(f1_arg0) f1_arg0:AddSubGoal(G, 1, 3000) end ".repeat(n))),
        ("callbacks", Box::new(move |n| "each(function() a:HasSpecialEffectId(b, 5) end) ".repeat(n))),
        ("nested callbacks", Box::new(move |n| ("each(function() a:HasSpecialEffectId(b, 5) ".repeat(4000) + &"end) ".repeat(4000)).repeat(n / 4000))),
        ("ids", Box::new(move |n| many(n, &|i| format!("a:AddSubGoal(G, 1, {}) ", 100 + i % 900000)))),
        ("calls of calls", Box::new(move |n| format!("a{}", "(1)".repeat(n)))),
        ("sum", Box::new(move |n| format!("x = 1{}", " + f(1)".repeat(n)))),
        ("registrations", Box::new(move |n| many(n, &|i| format!("REGISTER_LOGIC_FUNC(L{i}, \"a_{i}_0001\", '01_1_1')\n")))),
        ("one registration", Box::new(move |n| format!("REGISTER_LOGIC_FUNC(L{})", ", \"a_1\"".repeat(n)))),
        ("digits", Box::new(move |n| format!("REGISTER_GOAL(A, \"{}\") x = {}", "0_1_10".repeat(n), "1".repeat(n * 3)))),
        ("no string end", Box::new(move |n| "'表\n".repeat(n))),
        ("odd characters", Box::new(move |n| "😀#%~!\u{0}é".repeat(n))),
        ("open brackets", Box::new(move |n| "[[".repeat(n) + "\n")),
        ("open parentheses", Box::new(move |n| format!("x = {}", "(".repeat(n)))),
        ("open functions", Box::new(move |n| "function f() ".repeat(n))),
        ("camel", Box::new(move |n| format!("local f1_local0 = {}(1)", "Ab_".repeat(n)))),
        ("parameters", Box::new(move |n| format!("function f({}) end", many(n, &|i| format!("f1_arg{i}, ")) + "x"))),
        ("line ends", Box::new(move |n| "\r\n\r\r\n".repeat(n))),
    ];
    let n: usize = std::env::args().nth(1).unwrap().parse().unwrap();
    let only = std::env::args().nth(2);
    println!("{:28} {:>7}  tokens parse refs names rename walk bytes (ms), then for four times the size", "", "MB");
    for (name, make) in kinds {
        if only.as_ref().is_some_and(|o| !name.contains(o.as_str())) { continue; }
        let (small, large) = (make(n), make(n * 4));
        all(&small);
        let (a, b) = (all(&small), all(&large));
        let show = |t: [f64; 7]| t.map(|t| format!("{:.0}", t * 1000.0)).join(" ");
        let worst = (0..7).filter(|&i| b[i] > 0.03).map(|i| b[i] / a[i]).fold(0.0, f64::max);
        println!("{name:28} {:7.1}  {} | {}   worst x{worst:.1}{}", large.len() as f64 / 1e6, show(a), show(b), if worst > 7.0 { "  <<<<" } else { "" });
    }
}
