use sb_lua::lua_lang::{compile, decompile, shift_jis};
use std::io::Write;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut out = std::io::BufWriter::new(std::fs::File::create(&a[2]).unwrap());
    let mut files: Vec<_> = std::fs::read_dir(&a[1]).unwrap().map(|e| e.unwrap().path()).collect();
    files.sort();
    let step: usize = a.get(3).map_or(1, |s| s.parse().unwrap());
    let (mut n, mut circle) = (0, 0);
    for f in files.into_iter().step_by(step) {
        let name = f.file_name().unwrap().to_str().unwrap().to_owned();
        let data = std::fs::read(&f).unwrap();
        let text = |r| match decompile::to_text(&data, r) { Ok(t) => t, Err(e) => { let e = e.to_string(); if e.contains(" in a circle") || e.contains("leads back to itself") { "HANG".into() } else { "ERROR".into() } } };
        let (raw, readable) = (text(false), text(true));
        if raw == "HANG" { circle += 1; continue; }
        let globals = decompile::bytecode_globals(&data).map_or("ERROR".into(), |g| g.join("\n"));
        let reopen = compile::can_reopen(&data);
        for part in [&name, &raw, &readable, &globals, &reopen.to_string()] { out.write_all(&(part.len() as u32).to_le_bytes()).unwrap(); out.write_all(part.as_bytes()).unwrap(); }
        n += 1;
    }
    println!("{n} files, {circle} left out");
    let _ = shift_jis::decode(b"");
}
