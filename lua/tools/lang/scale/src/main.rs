#[path = "/home/user/wt/lua-lang/tauri/crates/sb-lua/tests/lua_lang/describe.rs"]
mod describe;
use sb_lua::lua_lang::*;
use std::io::BufRead;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    match args[1].as_str() {
        "sjis" => sjis(&args[2]),
        "scripts" => scripts(&args[2]),
        "time" => time(),
        "structure" => { let mut n = 0; for l in std::io::BufReader::new(std::fs::File::open(&args[2]).unwrap()).lines() { describe::check_names(&serde_json::from_str(&l.unwrap()).unwrap()); n += 1; } println!("{n} names, all equal"); }
        _ => panic!(),
    }
}

fn sjis(path: &str) {
    let mut bad = 0;
    for l in std::fs::read_to_string(path).unwrap().lines() {
        let p: Vec<&str> = l.split(' ').collect();
        let n: u32 = p[1].parse().unwrap();
        let (want, got) = match p[0] {
            "e" => {
                let Some(c) = char::from_u32(n) else { continue };
                (p[2].to_string(), match shift_jis::encode(&c.to_string()) { Ok(b) => b.iter().map(|b| format!("{b:02X}")).collect(), Err(_) => "-".to_string() })
            }
            k => {
                let bytes = if k == "1" { vec![n as u8] } else { vec![(n >> 8) as u8, n as u8] };
                (p[2..].join(" "), shift_jis::decode(&bytes).encode_utf16().map(|u| u.to_string()).collect::<Vec<_>>().join(" "))
            }
        };
        if want != got { bad += 1; if bad < 40 { println!("{l}: got {got}"); } }
    }
    println!("{bad} differ");
}

fn scripts(path: &str) {
    let file = std::io::BufReader::new(std::fs::File::open(path).unwrap());
    let (mut n, mut throws, mut valid, mut defined, mut escaped, mut failed) = (0u64, 0, 0, 0, 0, 0);
    for line in file.lines() {
        let v: serde_json::Value = serde_json::from_str(&line.unwrap()).unwrap();
        let src = v["Source"].as_str().unwrap();
        let expected: Vec<String> = serde_json::from_value(v["Expected"].clone()).unwrap();
        n += 1;
        if expected == ["throws"] { throws += 1; }
        if expected.iter().any(|l| l.starts_with("tree ")) { valid += 1; }
        if expected.iter().any(|l| l == "defined throws") { defined += 1; }
        if expected.iter().any(|l| l == "escaped throws") { escaped += 1; }
        let differences = describe::differences(src, &expected);
        if !differences.is_empty() {
            failed += 1;
            if failed <= 5 { println!("{} {src:?}", v["Name"]); for (e, a) in differences { println!("  C#   {e}\n  Rust {a}"); } }
        }
    }
    println!("{n} scripts, {valid} valid, {throws} the C# throws at, {defined} DefinedFunctions throws at, {escaped} EscapeTrailBytes throws at: {failed} differ");
}

fn time() {
    let part = "-- 攻撃\nfunction Goal430000_Act01(ai, goal)\n    local dist = ai:GetDist(TARGET_ENE_0)\n    if dist < 5 and ai:HasSpecialEffectId(TARGET_SELF, 5020) then\n        goal:AddSubGoal(GOAL_COMMON_Attack, 10, 3000, TARGET_ENE_0, DIST_Middle, 0) -- 近接\n    end\nend\n";
    let text = part.repeat(4_000_000 / part.encode_utf16().count());
    let t = std::time::Instant::now();
    let source = LuaSource::new(text.as_str());
    let tokens = tokenize(&source, None, false).len();
    println!("{} MB, {tokens} tokens in {:?}", text.len() / 1_000_000, t.elapsed());
    let t = std::time::Instant::now();
    let p = parse(text.as_str());
    println!("parse {:?} {}", t.elapsed(), p.is_valid());
    let t = std::time::Instant::now();
    let r = LuaReferences::read(&p);
    println!("references {:?} {}", t.elapsed(), r.animations.len());
    let t = std::time::Instant::now();
    names::apply(&text);
    println!("names {:?}", t.elapsed());
}
