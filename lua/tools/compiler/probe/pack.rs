// pack <dir-less list on stdin, one program per line with \xNN and \n escapes> -> in.pack ; unpack prints results
use std::io::{Read, Write};
fn unescape(s: &str) -> Vec<u8> {
    let b = s.as_bytes();
    let mut out = vec![];
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'\\' && i + 1 < b.len() {
            match b[i + 1] {
                b'n' => { out.push(b'\n'); i += 2; }
                b'r' => { out.push(b'\r'); i += 2; }
                b'0' => { out.push(0); i += 2; }
                b'\\' => { out.push(b'\\'); i += 2; }
                b'x' => { out.push(u8::from_str_radix(&s[i + 2..i + 4], 16).unwrap()); i += 4; }
                _ => { out.push(b[i]); i += 1; }
            }
        } else { out.push(b[i]); i += 1; }
    }
    out
}
fn show(b: &[u8]) -> String {
    b.iter().map(|&c| if (32..127).contains(&c) { (c as char).to_string() } else { format!("\\x{c:02x}") }).collect()
}
fn main() {
    let a: Vec<String> = std::env::args().collect();
    if a[1] == "pack" {
        let mut t = String::new();
        std::io::stdin().read_to_string(&mut t).unwrap();
        let mut f = std::fs::File::create(&a[2]).unwrap();
        for l in t.lines() {
            let s = unescape(l);
            f.write_all(&(s.len() as u32).to_le_bytes()).unwrap();
            f.write_all(&s).unwrap();
            let n = b"@p.lua";
            f.write_all(&(n.len() as u32).to_le_bytes()).unwrap();
            f.write_all(n).unwrap();
        }
    } else {
        let mut t = String::new();
        std::io::stdin().read_to_string(&mut t).unwrap();
        let d = std::fs::read(&a[2]).unwrap();
        let mut p = 0;
        for l in t.lines() {
            let ok = d[p];
            let n = u32::from_le_bytes(<[u8; 4]>::try_from(&d[p + 1..p + 5]).unwrap()) as usize;
            let r = &d[p + 5..p + 5 + n];
            p += 5 + n;
            let l = if l.len() > 60 { format!("{}...", &l[..60]) } else { l.to_string() };
            if ok == 1 {
                // numbers of the constant table: find 03 + 8 bytes after the header is hard; show the tail
                println!("OK  {l}  => {}", r.iter().skip(14 + 8).map(|b| format!("{b:02x}")).collect::<String>());
            } else { println!("ERR {l}  => {}", show(r)); }
        }
    }
}
