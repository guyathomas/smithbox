// hksfuzz <seconds> <seed>: damaged Havok Script files through the reader and the core (with the Lua 5.0 passes)
use chk::*;
use sb_lua::luadec_core::{decompile_lua_function, DecompilationOptions, LuaFile};
use sb_lua::luadec_passes::Lua50Decompiler;
use std::collections::BTreeMap;

fn function(r: &mut Rng, out: &mut Vec<u8>, depth: usize) {
    let int = |out: &mut Vec<u8>, v: u32| out.extend(v.to_be_bytes());
    int(out, 0);
    int(out, r.n(5) as u32);
    out.push(0);
    int(out, r.n(50) as u32);
    int(out, 0);
    let n = r.n(12) + 1;
    int(out, n as u32);
    while out.len() % 4 != 0 { out.push(0) }
    for i in 0..n { let w = if i + 1 == n { abc(27, 0, 1, 0) } else { abc(r.n(35) as u32, r.n(8) as u32, r.n(8) as u32, r.n(8) as u32) }; out.extend(w.to_le_bytes()) }
    let k = r.n(6);
    int(out, k as u32);
    for _ in 0..k { match r.n(3) { 0 => out.push(0), 1 => { out.push(3); int(out, 1.5f32.to_bits()) } _ => { out.push(4); out.extend(3u64.to_be_bytes()); out.extend(b"ab\0") } } }
    int(out, 0); int(out, 0);
    let (l, u) = (r.n(4), r.n(3));
    int(out, l as u32); int(out, u as u32); int(out, 0); int(out, 0);
    out.extend([0; 16]);
    for _ in 0..n { int(out, 1) }
    for i in 0..l { out.extend(2u64.to_be_bytes()); out.extend(b"x\0"); int(out, i as u32); int(out, 9) }
    for _ in 0..u { out.extend(2u64.to_be_bytes()); out.extend(b"u\0") }
    let c = if depth < 3 { r.n(3) } else { 0 };
    int(out, c as u32);
    for _ in 0..c { function(r, out, depth + 1) }
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut r = Rng::new(a[2].parse().unwrap());
    let end = std::time::Instant::now() + std::time::Duration::from_secs(a[1].parse().unwrap());
    let mut kinds = BTreeMap::<String, usize>::new();
    let (mut n, mut slowest) = (0, 0);
    while std::time::Instant::now() < end {
        n += 1;
        let mut data = b"\x1BLua\x51\x0E\x00\x04\x08\x04\x04\x00".to_vec();
        data.resize(0xEE, 0);
        function(&mut r, &mut data, 0);
        let whole = r.p(20);
        if !whole {
            for _ in 0..1 + r.n(3) {
                let at = 0xEE + r.n(data.len() - 0xEE);
                match r.n(4) {
                    0 => { let v = *r.of(&[u32::MAX, i32::MAX as u32, 1 << 31, 1 << 30, 257, 0x10000]); let m = 4.min(data.len() - at); data[at..at + m].copy_from_slice(&v.to_be_bytes()[..m]) }
                    1 => data[at] = r.next() as u8,
                    2 => data[at] ^= 1 << r.n(8),
                    _ => if r.p(20) { data.truncate(at.max(0xEF)) },
                }
            }
        }
        // The count of parameters of the main function
        if r.p(20) && data.len() > 0xF6 { let v: u32 = *r.of(&[u32::MAX, i32::MAX as u32, 1 << 31, 257, 256, 255, 0x10000]); data[0xF2..0xF6].copy_from_slice(&v.to_be_bytes()) }
        let copy = data.clone();
        let start = std::time::Instant::now();
        let result = std::thread::Builder::new().stack_size(1 << 20).spawn(move || {
            let l = LuaFile::read(&data).map_err(|_| "read error")?;
            match decompile_lua_function(DecompilationOptions { dump_ir_passes: true }, &Lua50Decompiler, &l) {
                Ok(d) if d.source.is_ok() => Ok("text"),
                Ok(d) => Err(if d.source.unwrap_err().contains("The decompiler failed") { "PANIC inside" } else { "error" }),
                Err(e) => Err(if e.to_string().contains("The decompiler failed") { "PANIC inside" } else { "print error" }),
            }
        }).unwrap().join();
        let ms = start.elapsed().as_millis();
        slowest = slowest.max(ms);
        let kind = match result { Err(_) => "PANIC", Ok(Ok(k)) | Ok(Err(k)) => k };
        if kind.starts_with("PANIC") || ms > 3000 { let f = format!("{}/hks_{n}", std::env::temp_dir().display()); std::fs::write(&f, copy).unwrap(); println!("{kind} {ms} ms: {f}") }
        *kinds.entry(format!("{}{kind}", if whole { "whole: " } else { "damaged: " })).or_default() += 1;
    }
    let status = std::fs::read_to_string("/proc/self/status").unwrap();
    println!("{n} files, slowest {slowest} ms, {}", status.lines().find(|l| l.starts_with("VmHWM")).unwrap());
    kinds.iter().for_each(|(k, n)| println!("{n:7} {k}"));
}
