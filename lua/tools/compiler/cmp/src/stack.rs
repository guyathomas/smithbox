//! The least stack each kind of nesting needs
pub const FORMS: &[(&str, &str, &str, usize)] = &[
    ("x=", "(", "1", 0), ("x=", "{", "", 0), ("", "do ", "", 0), ("", "if a then ", "", 0), ("", "while a do ", "", 0), ("", "repeat ", "", 0),
    ("", "for i=1,2 do ", "", 0), ("", "for i in f do ", "", 0), ("", "function f() ", "", 0), ("", "local function f() ", "", 0),
    ("return ", "function() return ", "1", 0), ("x=", "f(", "a", 0), ("x=", "f{", "a", 0), ("x=", "a[", "b", 0), ("x=", "a:b(", "b", 0), ("x=", "a..", "a", 0), ("x=", "a^", "a", 0),
    ("x=", "not ", "a", 0), ("x=", "-", " a", 0), ("x=", "{[", "a", 0), ("x=", "{a=", "a", 0), ("x=", "{b,", "a", 0), ("", "a[function() ", "", 0), ("", "f(function() ", "", 0), ("", "a[function() x=", "", 0),
    ("", "a,b[function() ", "", 0), ("", "if function() ", "", 0), ("", "while function() ", "", 0), ("", "for i=function() ", "", 0), ("x=", "{function() return ", "1", 0), ("", "local a=function() ", "", 0), ("", "repeat until function() ", "", 0),
    ("x=", "{[function() return ", "1", 0), ("", "if a then else ", "", 0), ("", "if a then elseif function() ", "", 0), ("x=", "a+a*a^-", "a", 0), ("x=", "a and a==a..a+a*a^-(", "a", 0),
];
fn source(form: usize) -> Vec<u8> {
    let (a, b, c, _) = FORMS[form];
    format!("{a}{}{c}", b.repeat(230)).into_bytes()
}
fn close(form: usize) -> Option<Vec<u8>> {
    // the same, complete, so that what is above also unwinds and dumps
    let (a, b, c, _) = FORMS[form];
    let end = match b { "(" => ")", "{" | "f{" | "{b," | "{a=" => "}", "do " | "if a then " | "while a do " | "for i=1,2 do " | "for i in f do " | "function f() " | "local function f() " | "function() return " | "local a=function() " => " end ", "f(" | "a:b(" => ")", "a[" => "]", "f(function() " => " end)", "a[function() " => " end]=1 ", "a[function() x=" => "1 end]=1 ", _ => return None };
    let n = (1..=200).rev().find(|n| sb_lua::lua50_compiler::compile(format!("{a}{}{c}{}", b.repeat(*n), end.repeat(*n)).as_bytes(), b"@x").is_ok())?;
    Some(format!("{a}{}{c}{}", b.repeat(n), end.repeat(n)).into_bytes())
}
pub fn child(form: usize, kb: usize) {
    let s = source(form);
    let c = std::thread::Builder::new().stack_size(64 << 20).spawn(move || close(form)).unwrap().join().unwrap();
    std::thread::Builder::new().stack_size(kb * 1024).spawn(move || {
        let _ = sb_lua::lua50_compiler::compile(&s, b"@x");
        if let Some(c) = c { sb_lua::lua50_compiler::compile(&c, b"@x").unwrap(); }
    }).unwrap().join().unwrap();
}
pub fn main() {
    let exe = std::env::current_exe().unwrap();
    for f in 0..FORMS.len() {
        let ok = |kb: usize| std::process::Command::new(&exe).args(["child", &f.to_string(), &kb.to_string()]).stderr(std::process::Stdio::null()).status().unwrap().success();
        let (mut lo, mut hi) = (16, 16384);
        while hi - lo > 16 { let m = (lo + hi) / 2; if ok(m) { hi = m } else { lo = m } }
        println!("{hi:6} KB  {}{}", FORMS[f].1, if std::thread::Builder::new().stack_size(64 << 20).spawn(move || close(f).is_some()).unwrap().join().unwrap() { "  (+complete)" } else { "" });
    }
}
