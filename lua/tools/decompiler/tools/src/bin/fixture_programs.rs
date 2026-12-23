// fixture_programs <own dir (lua, luac)> <random set dir> <programs.json>: the bytecode for ScriptLuadecPasses
use std::collections::BTreeMap;
use std::fmt::Write;

fn base64(data: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    data.chunks(3)
        .flat_map(|c| {
            let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
            (0..4).map(move |i| if i <= c.len() { A[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' })
        })
        .collect()
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut out = Vec::new();
    let mut names: Vec<_> = std::fs::read_dir(format!("{}/lua", a[1])).unwrap().map(|f| f.unwrap().file_name().into_string().unwrap()).collect();
    names.sort();
    for n in names {
        let source = String::from_utf8(std::fs::read(format!("{}/lua/{n}", a[1])).unwrap()).unwrap();
        let code = std::fs::read(format!("{}/luac/{n}.luac", a[1])).unwrap();
        out.push((n.trim_end_matches(".lua").to_string(), Some(source), code));
    }
    let mut classes: BTreeMap<String, usize> = BTreeMap::new();
    let mut total = 0;
    let mut entries = tools::read_pack(format!("{}/cs.pack", a[2]).as_ref());
    entries.sort_by_key(|e| (e.name.trim_start_matches("s_").to_string(), e.name.len()));
    let is_error = |e: &tools::Entry| e.kind != 'T' || e.text.contains("-- Warning");
    let entries: Vec<_> = entries.iter().filter(|e| is_error(e)).chain(entries.iter().filter(|e| !is_error(e))).collect();
    for e in entries {
        let code = std::fs::read(format!("{}/luac/{}", a[2], e.name)).unwrap();
        let class = match e.kind {
            'E' => {
                let l: Vec<_> = e.text.lines().collect();
                l[1].to_string() + l.last().unwrap().split('\'').next().unwrap()
            }
            'T' if sb_lua::luadec_passes::is_incomplete(&e.text) => "incomplete".into(),
            'T' if e.text.contains("-- Warning") => "warning".into(),
            'T' => "T".into(),
            _ => continue,
        };
        let limit = match class.as_str() { "T" => 60, "incomplete" => 7, "warning" => 4, _ => 2 };
        let n = classes.entry(class).or_default();
        if *n >= limit || code.len() > 1800 || code.len() < 300 || total > 105_000 {
            continue;
        }
        *n += 1;
        total += code.len();
        let name = e.name.trim_end_matches(".lua.luac").to_string();
        out.push((name.replace("s_r", "stripped_").replace('r', if name.starts_with("s_") { "r" } else { "random_" }), None, code));
    }
    println!("{classes:?} {total} {}", out.len());
    let mut s = String::from("[\n");
    for (i, (name, source, code)) in out.iter().enumerate() {
        let quote = |t: &str| {
            let mut q = String::from("\"");
            for c in t.chars() {
                match c {
                    '"' | '\\' => { q.push('\\'); q.push(c) }
                    '\n' => q.push_str("\\n"),
                    '\t' => q.push_str("\\t"),
                    c if (c as u32) < 32 => { let _ = write!(q, "\\u{:04x}", c as u32); }
                    c => q.push(c),
                }
            }
            q + "\""
        };
        let _ = write!(s, "  {{\n    \"Name\": {},\n", quote(name));
        if let Some(source) = source {
            let _ = write!(s, "    \"Source\": {},\n", quote(source));
        }
        let _ = write!(s, "    \"Bytecode\": \"{}\"\n  }}{}\n", base64(code), if i + 1 < out.len() { "," } else { "" });
    }
    std::fs::write(&a[3], s + "]\n").unwrap();
}
