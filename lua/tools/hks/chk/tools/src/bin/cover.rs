// cover <dir or fixture.json>...: which cases of GenerateIr files reach, by opcode and kind of operands
use std::collections::BTreeMap;
use sb_lua::luadec_core::LuaFile;
fn class(op: u32, a: u32, b: u32, c: u32) -> String {
    let rk = |c: u32| match c { 0..=0xFF => "reg", 0x100 => "k0", _ => "kn" };
    let n = |c: u32| match c { 0 => "0", 1 => "1", 2..=0xFF => "n", 0x100 => "-0", _ => "-n" };
    match op {
        1 | 71 => n(c).into(),
        4 | 56..=59 => format!("a{} {}", n(a), rk(c)),
        2 | 30 | 69 => format!("b{} c{}", n(b), n(c)),
        8 | 10 | 12 | 15..=17 | 20 | 40..=51 | 74 | 0 | 73 => rk(c).into(),
        9 | 22 | 67 | 68 => format!("b{}", n(b)),
        13 => format!("b{} c{}", n(b), n(c)),
        14 => n(c).into(),
        26 => if b < a { "none" } else if a == b { "one" } else { "many" }.into(),
        60 => if (c as i32) < b as i32 { "none".into() } else { rk(c).to_string() },
        64 => format!("b{} c{}", n(b), n(c)),
        _ => String::new(),
    }
}
fn main() {
    let mut all: Vec<BTreeMap<(u32, String), usize>> = vec![];
    let args: Vec<String> = std::env::args().skip(1).collect();
    for arg in &args {
        let mut m = BTreeMap::new();
        let mut add = |data: &[u8]| {
            let Ok(f) = LuaFile::read(data) else { return };
            for f in f.functions() {
                for w in f.bytecode.chunks_exact(4) {
                    let i = u32::from_be_bytes(w.try_into().unwrap());
                    let op = i >> 25;
                    if op < 92 { *m.entry((op, class(op, i & 0xFF, i >> 17 & 0xFF, i >> 8 & 0x1FF))).or_insert(0) += 1; }
                }
            }
        };
        if arg.ends_with(".hex") {
            for l in std::fs::read_to_string(arg).unwrap().lines() {
                let d: Vec<u8> = (0..l.len() / 2).map(|i| u8::from_str_radix(&l[2 * i..2 * i + 2], 16).unwrap()).collect();
                add(&d);
            }
        } else {
            for f in std::fs::read_dir(arg).unwrap() { add(&std::fs::read(f.unwrap().path()).unwrap()) }
        }
        all.push(m);
    }
    let mut keys: Vec<_> = all.iter().flat_map(|m| m.keys().cloned()).collect();
    keys.sort();
    keys.dedup();
    for m in &all { println!("{} classes, {} opcodes", m.len(), m.keys().map(|k| k.0).collect::<std::collections::BTreeSet<_>>().len()) }
    for k in keys { println!("{:3} {:12} {}", k.0, k.1, all.iter().map(|m| format!("{:8}", m.get(&k).copied().unwrap_or(0))).collect::<String>()) }
}
