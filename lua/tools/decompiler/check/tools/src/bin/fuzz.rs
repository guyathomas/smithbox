// fuzz <dir with luac> <seconds> <seed>: random and damaged bytes on a thread with 1 MB of stack; panics, slow and large ones
use chk::*;
use std::collections::BTreeMap;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut files: Vec<_> = std::fs::read_dir(&a[1]).unwrap().map(|f| f.unwrap()).filter(|f| f.metadata().unwrap().len() < 6000).map(|f| f.path()).collect();
    files.sort();
    let mut r = Rng::new(a[3].parse().unwrap());
    let end = std::time::Instant::now() + std::time::Duration::from_secs(a[2].parse().unwrap());
    let mut kinds = BTreeMap::<String, usize>::new();
    let mut slowest = 0;
    let mut n = 0;
    while std::time::Instant::now() < end {
        n += 1;
        let mut data = std::fs::read(r.of(&files)).unwrap();
        let what = match r.n(8) {
            0 => { data = (0..r.n(300)).map(|_| r.next() as u8).collect(); "random" }
            1 => { data = HEADER.iter().copied().chain((0..r.n(400)).map(|_| if r.p(60) { 0 } else { r.next() as u8 })).collect(); "header and random" }
            2 => { let at = r.n(data.len()); data.truncate(at); "cut" }
            3 | 4 => {
                // A huge number somewhere
                let at = 14 + r.n(data.len().saturating_sub(22));
                let v: u32 = *r.of(&[u32::MAX, i32::MAX as u32, 1 << 31, 1 << 30, u32::MAX - 1, 0x10000, 0x00FF_FFFF]);
                let n = 4.min(data.len() - at);
                data[at..at + n].copy_from_slice(&v.to_le_bytes()[..n]);
                "huge number"
            }
            5 => { let at = r.n(data.len()); let n = r.n(40).min(data.len() - at); data[at..at + n].iter_mut().for_each(|b| *b = r.next() as u8); "random piece" }
            6 => { for _ in 0..1 + r.n(20) { let at = r.n(data.len()); data[at] ^= 1 << r.n(8); } "bits" }
            _ => {
                // Random instructions in all functions
                let mut f = parse(&data);
                let all = r.p(30);
                f.each(&mut |f| { let n = f.code.len(); for i in 0..n { if all || r.p(15) { f.code[i] = match r.n(3) { 0 => r.next() as u32, 1 => r.n(35) as u32 | (r.next() as u32) << 6, _ => abc(r.n(35) as u32, r.n(8) as u32, r.n(8) as u32, r.n(8) as u32) } } } });
                data = emit(&f);
                "random instructions"
            }
        };
        if r.p(3) && data.len() > 5 { data[4] = 0x51; data[5] = 0x0E }
        let copy = data.clone();
        let start = std::time::Instant::now();
        let result = std::thread::Builder::new().stack_size(1 << 20).spawn(move || {
            let l = sb_lua::luadec_core::LuaFile::read(&data).map_err(|e| format!("read: {e}"))?;
            sb_lua::luadec_passes::decompile(&l).map_err(|e| e.to_string())
        }).unwrap().join();
        let ms = start.elapsed().as_millis();
        let kind = match &result { Err(_) => "PANIC".to_string(), Ok(Err(e)) if e.contains("The decompiler failed") => "PANIC inside".into(), Ok(Ok(_)) => "text".into(), Ok(Err(e)) if e.starts_with("read") => "read error".into(), Ok(Err(_)) => "error".into() };
        if kind.starts_with("PANIC") || ms > 3000 { let f = format!("{}/found_{n}", std::env::temp_dir().display()); std::fs::write(&f, copy).unwrap(); println!("{kind} {what} {ms} ms: {f}"); }
        slowest = slowest.max(ms);
        *kinds.entry(format!("{what}: {kind}")).or_default() += 1;
    }
    let status = std::fs::read_to_string("/proc/self/status").unwrap();
    println!("{n} files, slowest {slowest} ms, {}", status.lines().find(|l| l.starts_with("VmHWM")).unwrap());
    kinds.iter().for_each(|(k, n)| println!("{n:7} {k}"));
}
