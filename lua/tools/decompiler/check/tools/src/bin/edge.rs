// edge <list: "name path [lua source file]"> <out.json>: the input of the generator for the edge cases
use std::fmt::Write;
fn base64(data: &[u8]) -> String {
    const C: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for c in data.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 { out.push(if i <= c.len() { C[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' }) }
    }
    out
}
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut out = String::from("[");
    for (i, l) in std::fs::read_to_string(&a[1]).unwrap().lines().enumerate() {
        let p: Vec<&str> = l.split_whitespace().collect();
        let data = std::fs::read(p[1]).unwrap();
        write!(out, "{}\n  {{\n    \"Name\": \"{}\",\n", if i > 0 { "," } else { "" }, p[0]).unwrap();
        if let Some(s) = p.get(2) { writeln!(out, "    \"Source\": \"{}\",", std::fs::read_to_string(s).unwrap().trim_end().replace('"', "\\\"")).unwrap() }
        write!(out, "    \"Bytecode\": \"{}\"\n  }}", base64(&data)).unwrap();
    }
    out.push_str("\n]\n");
    std::fs::write(&a[2], out).unwrap();
}
