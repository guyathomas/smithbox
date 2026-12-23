//! The least stack that parses each way of nesting, found by trying in processes of their own. stack [levels]
use sb_lua::lua_lang::*;
pub const WAYS: &[(&str, &str, &str, &str, &str, usize)] = &[
    ("paren", "x = ", "(", "1", ")", 1),
    ("table", "x = ", "{", "", "}", 1),
    ("table key", "x = ", "{[", "1", "] = 1}", 1),
    ("table name", "x = ", "{a = ", "1", "}", 1),
    ("index", "x = ", "a[", "1", "]", 1),
    ("index of paren", "x = ", "(a)[", "1", "]", 1),
    ("target index", "", "a[", "1", "] = 1", 0),
    ("call", "x = ", "f(", "1", ")", 1),
    ("second argument", "x = ", "f(1, ", "1", ")", 1),
    ("method", "x = ", "a:f(", "1", ")", 1),
    ("call table", "x = ", "f{", "1", "}", 1),
    ("method table", "x = ", "a:f{", "1", "}", 1),
    ("not", "x = ", "not ", "1", "", 1),
    ("minus", "x = ", "- ", "1", "", 1),
    ("concat", "x = ", "1 .. ", "1", "", 1),
    ("power", "x = ", "2 ^ ", "2", "", 1),
    ("function value", "x = ", "function() return ", "1", " end", 2),
    ("callback", "", "a:f(function() ", "", " end) ", 2),
    ("function", "", "function f() ", "", " end ", 1),
    ("method function", "", "function a.b:f() ", "", " end ", 1),
    ("local function", "", "local function f() ", "", " end ", 1),
    ("local value", "", "local f = function() ", "", " end ", 2),
    ("field value", "", "a.b = function() ", "", " end ", 2),
    ("if", "", "if a then ", "", " end ", 1),
    ("elseif", "", "if a then elseif a then ", "", " end ", 1),
    ("else", "", "if a then else ", "", " end ", 1),
    ("do", "", "do ", "", " end ", 1),
    ("while", "", "while a do ", "", " end ", 1),
    ("repeat", "", "repeat ", "", " until a ", 1),
    ("for number", "", "for i = 1, 2 do ", "", " end ", 1),
    ("for in", "", "for i in a do ", "", " end ", 1),
    ("if condition", "", "if f(function() ", "", " end) then end ", 2),
    ("while condition", "", "while f(function() ", "", " end) do end ", 2),
    ("until condition", "", "repeat until f(function() ", "", " end) ", 2),
    ("for limit", "", "for i = 1, f(function() ", "", " end) do end ", 2),
    ("for step", "", "for i = 1, 2, f(function() ", "", " end) do end ", 2),
    ("for list", "", "for i in f(function() ", "", " end) do end ", 2),
    ("return", "", "return function() ", "", " end ", 2),
    ("table function", "", "a = {b = function() ", "", " end} ", 3),
];
fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() == 4 {
        let way = WAYS[args[1].parse::<usize>().unwrap()];
        let levels: usize = args[2].parse().unwrap();
        let size: usize = args[3].parse().unwrap();
        let n = levels / way.5.max(1);
        let text = format!("{}{}{}{}", way.1, way.2.repeat(n), way.3, way.4.repeat(n));
        let ok = std::thread::Builder::new().stack_size(size * 1024).spawn(move || { let p = parse(text); (p.is_valid(), p.problems) }).unwrap().join().unwrap();
        if !ok.0 { println!("{} {:?}", way.0, ok.1); std::process::exit(3); }
        return;
    }
    let levels = &args.get(1).cloned().unwrap_or("48".into());
    let least = |i: usize, levels: &str| {
        let (mut lo, mut hi) = (16, 4096);
        while hi - lo > 2 {
            let mid = (lo + hi) / 2;
            let s = std::process::Command::new(&args[0]).args([&i.to_string(), levels, &mid.to_string()]).stderr(std::process::Stdio::null()).stdout(std::process::Stdio::null()).status().unwrap();
            if s.success() { hi = mid } else { lo = mid }
        }
        hi
    };
    for (i, way) in WAYS.iter().enumerate() {
        let (few, many) = (least(i, "6"), least(i, levels));
        println!("{:16} {many:4} KB for {levels} levels, {:.1} KB a level", way.0, (many - few) as f64 / (levels.parse::<f64>().unwrap() - 6.0));
    }
}
