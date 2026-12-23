//! Scripts made to be hard on the parser: deep nesting on a small stack, and sizes that would take minutes if anything went
//! through the script again for each part of it.

use sb_lua::lua_lang::{
    compile, names, parse, shift_jis, structure, tokenize, LuaExprKind, LuaMessage, LuaParseResult, LuaReferences,
    LuaSource,
};
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// Half of what the main thread has on Windows, for a debug build that needs several times what a release build does
const SMALL_STACK: usize = 512 * 1024;

fn on_small_stack(run: impl FnOnce() + Send + 'static) {
    std::thread::Builder::new().stack_size(SMALL_STACK).spawn(run).unwrap().join().unwrap();
}

/// Everything that reads a script or its tree.
fn use_everything(text: &str) -> LuaParseResult {
    let parse = parse(text);
    if let Some(tree) = &parse.tree {
        for stat in tree.all_statements(tree.main()) {
            assert!(!parse.source_of(&tree[stat]).is_empty());
            tree.calls(stat).for_each(|call| assert!(!parse.source_of(&tree[call]).is_empty()));
        }
        tree.global_functions().for_each(|(_, function)| assert!(tree.function(function).is_some()));
    }
    LuaReferences::read(&parse);
    structure::list_constants(&parse);
    structure::rename_script(&parse, str::to_owned, &HashMap::from([("a".into(), "b".into())]));
    names::apply(text);
    let _ = compile::compiler_source(text);
    parse
}

/// Ways to put things inside each other: what comes before, in the middle and after, repeated for each level, and how many of
/// the parser's levels one is.
const NESTINGS: [(&str, &str, &str, &str, usize); 38] = [
    ("x = ", "(", "1", ")", 1),
    ("x = ", "{", "", "}", 1),
    ("x = ", "{a = ", "1", "}", 1),
    ("x = ", "{[", "1", "] = 1}", 1),
    ("x = ", "a[", "1", "]", 1),
    ("x = ", "(a)[", "1", "]", 1),
    ("x = ", "f(", "1", ")", 1),
    ("x = ", "f(1, ", "1", ")", 1),
    ("x = ", "a:f(", "1", ")", 1),
    ("x = ", "f{", "1", "}", 1),
    ("x = ", "a:f{", "1", "}", 1),
    ("", "a:f(function() ", "", " end) ", 2),
    ("x = ", "not ", "1", "", 1),
    ("x = ", "- ", "1", "", 1),
    ("x = ", "1 .. ", "1", "", 1),
    ("x = ", "2 ^ ", "2", "", 1),
    ("x = ", "function() return ", "1", " end", 2),
    ("", "function f() ", "", " end ", 1),
    ("", "function a.b:f() ", "", " end ", 1),
    ("", "local function f() ", "", " end ", 1),
    ("", "local f = function() ", "", " end ", 2),
    ("", "a.b = function() ", "", " end ", 2),
    ("", "if a then ", "", " end ", 1),
    ("", "if a then elseif a then ", "", " end ", 1),
    ("", "if a then else ", "", " end ", 1),
    ("", "do ", "", " end ", 1),
    ("", "while a do ", "", " end ", 1),
    ("", "repeat ", "", " until a ", 1),
    ("", "for i = 1, 2 do ", "", " end ", 1),
    ("", "for i in a do ", "", " end ", 1),
    ("", "if f(function() ", "", " end) then end ", 3),
    ("", "while f(function() ", "", " end) do end ", 3),
    ("", "repeat until f(function() ", "", " end) ", 3),
    ("", "for i = 1, f(function() ", "", " end) do end ", 3),
    ("", "for i = 1, 2, f(function() ", "", " end) do end ", 3),
    ("", "for i in f(function() ", "", " end) do end ", 3),
    ("", "return function() ", "", " end ", 2),
    ("", "while a do repeat for i = 1, 2 do local function f() ", "", " end end until a end ", 4),
];

fn nested((start, open, middle, close, _): (&str, &str, &str, &str, usize), depth: usize) -> String {
    format!("{start}{}{middle}{}", open.repeat(depth), close.repeat(depth))
}

#[test]
fn deep_nesting_is_parsed_or_refused() {
    on_small_stack(|| {
        for nesting in NESTINGS {
            let levels = nesting.4;
            // The C# overflows its stack at 500 to 5000 of these; Lua's own compiler refuses more than 200
            for depth in [10, 48 / levels, 60, 200] {
                let parse = use_everything(&nested(nesting, depth));
                assert!(parse.is_valid(), "{nesting:?} {depth}: {:?}", parse.problems);
            }
            assert!(parse(nested(nesting, 9_990 / levels)).is_valid(), "{nesting:?}");
            let refused = parse(nested(nesting, 10_010 / levels));
            assert!(refused.tree.is_none());
            let [problem] = &refused.problems[..] else { panic!("{} problems", refused.problems.len()) };
            assert_eq!(problem.message, LuaMessage::TooDeep, "{nesting:?}");
            assert_eq!(problem.line, 1);
            assert!(problem.column > 10_000);
            // An error deep inside is still the C#'s
            let broken = nested((nesting.0, nesting.1, "= =", nesting.3, levels), 100);
            assert_eq!(parse(broken).problems[0].message.key(), "LUA_Syntax_Unexpected_Symbol", "{nesting:?}");
        }
    });
}

/// These make deep trees without nesting in the text, and the C# parses them.
#[test]
fn long_chains_are_parsed() {
    on_small_stack(|| {
        for (start, link) in
            [("x = 1", " + f(1)"), ("x = a", ".b"), ("x = a", "[1]"), ("a", ":b(1)"), ("x = f()", "()()")]
        {
            let parse = use_everything(&format!("{start}{}", link.repeat(100_000)));
            assert!(parse.is_valid(), "{link:?}: {:?}", parse.problems);
        }

        let parse = parse(format!("x = 1{}", " + 1".repeat(100_000)));
        let tree = parse.tree.as_ref().unwrap();
        let mut depth = 0;
        let mut expr = match &tree.top_level().next().unwrap().kind {
            sb_lua::lua_lang::LuaStatKind::Assign { values, .. } => values[0],
            kind => panic!("{kind:?}"),
        };
        while let LuaExprKind::Binary { left, .. } = tree[expr].kind {
            expr = left;
            depth += 1;
        }
        assert_eq!(depth, 100_000);
        // Copying and dropping don't follow the tree either
        drop(parse.clone());
    });
}

/// Each of these is some hundred kilobytes, and would take minutes if the work grew with the square of that.
#[test]
fn large_scripts_take_no_longer_than_their_size() {
    let many = |part: &dyn Fn(usize) -> String| (0..10_000).map(part).collect::<String>();
    let scripts = [
        ("japanese strings", many(&|_| "x = \"表示する😀文字列\" -- ソース\n".into())),
        ("one name", many(&|i| format!("local f1_local{i} = goal:GetParam(1) "))),
        (
            "one name in a function",
            format!("function f() {} end", many(&|i| format!("local f1_local{i} = goal:GetParam(1) "))),
        ),
        ("arguments far from a parenthesis", many(&|i| format!("x = f1_arg{i} "))),
        (
            "many scopes",
            format!(
                "function f() {} end",
                "do local a = 1 ".repeat(4_000) + &many(&|_| "a = b ".into()) + &"end ".repeat(4_000)
            ),
        ),
        ("many functions", many(&|i| format!("function f{i}() a:AddSubGoal(1, 2, 3000) end "))),
        (
            "names that are taken",
            "dist = 1 ".to_owned()
                + &many(&|i| {
                    format!("dist{i}, dist1{i:04}, dist2{i:04} = 1 function f{i}() local f{i}_local0 = GetDist(1) end ")
                }),
        ),
        ("a name with many parts", format!("a{} = function() end", ".b".repeat(100_000))),
        ("one line with many uses", many(&|_| "a:AddSubGoal(G, 1, 3000) ".into())),
        ("long comment", format!("--[[{}", "[[ ".repeat(100_000))),
        ("open strings", many(&|_| "\"a\n".into())),
        ("zeros", format!("REGISTER_GOAL(A, \"{}\")", "0".repeat(300_000))),
        ("odd characters", "😀".repeat(100_000)),
        ("battle activate", format!("Common_Battle_Activate({}a)", "f1_local0, ".repeat(100_000))),
    ];
    for (what, script) in scripts {
        let start = Instant::now();
        let parse = use_everything(&script);
        // None of it is nested deeper than 4000 levels
        assert!(parse.problems.iter().all(|problem| problem.message != LuaMessage::TooDeep), "{what}");
        structure::rename_id(&script, 0, 1);
        let time = start.elapsed();
        println!("{what}: {} KB in {time:?}", script.len() / 1024);
        assert!(time < Duration::from_secs(20), "{what} took {time:?}");
    }
}

/// Text cut off or made of odd bytes at any place never panics, and every range of a source is some text.
#[test]
fn odd_text_is_no_problem() {
    let script = "a = \"表\\n😀\" b = [[ｶﾅ\n]] --[[ 𠮷 ]] c:d('\\\n') e = 1.5e+3 .. 2 -- ソ\r\nf = { [1] = - 2 }\\";
    for (at, _) in script.char_indices() {
        use_everything(&script[..at]);
        use_everything(&script[at..]);
        use_everything(&format!("{}\\", &script[..at]));
    }
    let bytes: Vec<u8> = (0..=u8::MAX).chain((0..=u8::MAX).rev()).collect();
    for at in 0..bytes.len() {
        use_everything(&shift_jis::decode(&bytes[at..]));
    }

    let source = LuaSource::new(script.repeat(3));
    let units: Vec<u16> = source.as_str().encode_utf16().collect();
    assert_eq!(source.len(), units.len());
    for start in 0..units.len() + 2 {
        for length in [0, 1, 2, 33, 70, usize::MAX] {
            let text = source.slice(start, length);
            let expected =
                String::from_utf16_lossy(&units[start.min(units.len())..start.saturating_add(length).min(units.len())]);
            if !expected.contains('\u{FFFD}') {
                assert_eq!(text, expected, "{start} {length}");
            } else if length == 1 {
                assert_eq!(text.chars().count(), 1);
            }
        }
    }
    assert!(tokenize(&source, None, true).iter().all(|token| token.end() <= source.len()));
}
