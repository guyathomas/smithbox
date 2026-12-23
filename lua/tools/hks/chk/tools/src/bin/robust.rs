// robust <files dir> <seed>: damaged input of many kinds on a thread with 1 MB of stack; reports panics (they end the
// process), the slowest input and the outcomes
use sb_lua::luadec_core::LuaFile;
use sb_lua::luadec_hks::{decompile, decompile_function, is_incomplete};
use std::collections::BTreeMap;
use std::time::Instant;
use tools::bytecode::*;
use tools::rng::Rng;

struct Run { counts: BTreeMap<String, usize>, slowest: (f64, String), only_slow: bool }

impl Run {
    fn go(&mut self, kind: &str, data: Vec<u8>) -> String {
        let start = Instant::now();
        let outcome = std::thread::Builder::new().stack_size(1 << 20).spawn(move || {
            match LuaFile::read(&data) {
                Err(_) => "unreadable".to_string(),
                Ok(file) => {
                    let n = file.functions().len();
                    if n > 1 && n < 50 { let _ = decompile_function(&file, n - 1); }
                    match decompile(&file) {
                        Ok(t) => { let _ = is_incomplete(&t); format!("text{}", if t.is_empty() { " (empty)" } else { "" }) }
                        Err(e) => { let e = e.to_string(); format!("error {}", e.lines().last().unwrap_or("").chars().map(|c| if c.is_ascii_digit() { '#' } else { c }).collect::<String>()) }
                    }
                }
            }
        }).unwrap().join().unwrap_or_else(|_| { println!("PANIC in {kind}"); "PANIC".into() });
        let t = start.elapsed().as_secs_f64();
        if t > self.slowest.0 { self.slowest = (t, kind.to_string()) }
        *self.counts.entry(format!("{kind}: {outcome}")).or_default() += 1;
        outcome
    }
}

fn simple(code: Vec<u32>) -> Vec<u8> {
    write(&header(), &proto(0, code, vec![string("x"), string("y"), string("f")], 0))
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut r = Rng::new(a[2].parse().unwrap());
    let mut run = Run { counts: BTreeMap::new(), slowest: (0.0, String::new()), only_slow: false };
    let _ = run.only_slow;
    let mut files: Vec<_> = std::fs::read_dir(&a[1]).unwrap().map(|f| f.unwrap().path()).collect();
    files.sort();

    // Random bytes: alone, behind a header, and as the bytecode of a function
    for i in 0..4000 {
        let n = r.below([20, 300, 3000][i % 3]);
        run.go("random bytes", (0..n).map(|_| r.next() as u8).collect());
        let mut data = header();
        data.extend((0..n).map(|_| if r.chance(60) { 0 } else { r.next() as u8 }));
        run.go("random after header", data);
        let n = 1 + r.below(60);
        run.go("random code", simple((0..n).map(|_| r.next() as u32).collect()));
        // Only opcodes that exist, registers near each other
        let ops = [0, 1, 2, 4, 6, 7, 8, 9, 10, 13, 14, 15, 16, 17, 20, 22, 25, 26, 27, 28, 30, 39, 40, 41, 52, 53, 56, 57, 60, 62, 63, 64, 66, 67, 76];
        run.go("random known code", simple((0..n).map(|i| match r.pick(&ops) {
            op @ (28 | 62 | 63) => jump(op, r.below(5) as u32, i, r.below(n + 1)),
            op @ (6 | 25 | 27) => abx(op, r.below(5) as u32, r.below(3) as u32),
            op => abc(op, r.below(5) as u32, r.below(5) as u32, r.pick(&[0, 1, 2, 3, 0x100, 0x101, 0x102])),
        }).collect()));
    }
    // Every cut of three files, and big counts at every position
    for _ in 0..3 {
        let data = loop { let d = std::fs::read(&files[r.below(files.len())]).unwrap(); if d.len() < 1500 { break d } };
        for n in 0..data.len() { run.go("cut", data[..n].to_vec()); }
        for at in 0xEE..data.len() - 4 {
            for v in [u32::MAX, 1 << 31, i32::MAX as u32, 1 << 30, 0x4000_0001, 0x0100_0000] {
                let mut d = data.clone();
                d[at..at + 4].copy_from_slice(&v.to_be_bytes());
                run.go("count", d);
            }
        }
    }
    // Deep nesting
    for n in [500usize, 3000, 9000, 30000] {
        let mut t = |run: &mut Run, name: &str, data: Vec<u8>| {
            let s = Instant::now();
            let o = run.go(&format!("{name} {n}"), data);
            println!("{name} {n}: {o} {:.2}s", s.elapsed().as_secs_f64());
        };
        // x = {x = {x = ...}} from the inside, in two registers in turn
        let mut code = vec![abc(52, 0, 0, 0)];
        for i in 0..n { let (x, y) = ((i % 2) as u32, 1 - (i % 2) as u32); code.extend([abc(52, y, 0, 0), abc(15, y, 0, x)]) }
        code.extend([abx(27, (n % 2) as u32, 0), abc(9, 0, 1, 0)]);
        t(&mut run, "tables", simple(code));
        // f(f(f(...)))
        let mut code = vec![abx(25, 1, 1)];
        for _ in 0..n { code.extend([abx(6, 0, 2), abc(2, 0, 2, 2), abc(7, 1, 0, 0)]) }
        code.extend([abx(27, 1, 0), abc(9, 0, 1, 0)]);
        t(&mut run, "calls", simple(code));
        // x.y.y.y
        let mut code = vec![abx(6, 0, 0)];
        code.extend((0..n).map(|_| abc(0, 0, 0, 1)));
        code.extend([abx(27, 0, 0), abc(9, 0, 1, 0)]);
        t(&mut run, "fields", simple(code));
        // not not not
        let mut code = vec![abx(6, 0, 0)];
        code.extend((0..n).map(|_| abc(54, 0, 0, 0)));
        code.extend([abx(27, 0, 0), abc(9, 0, 1, 0)]);
        t(&mut run, "nots", simple(code));
        // a and b and c ... as a value
        let mut code = vec![];
        for i in 0..n { code.extend([abx(6, 0, 0), abc(1, 0, 0, 0), jump(28, 0, 3 * i + 2, 3 * n + 1)]) }
        code.extend([abx(6, 0, 1), abx(27, 0, 0), abc(9, 0, 1, 0)]);
        t(&mut run, "ands", simple(code));
        // if a and b and c ... then
        let mut code = vec![abx(6, 0, 0)];
        for i in 0..n { code.extend([abc(4, 0, 0, 0x100), jump(28, 0, 2 * i + 2, 2 * n + 2)]) }
        code.extend([abx(27, 0, 0), abc(9, 0, 1, 0)]);
        t(&mut run, "conditions", simple(code));
        // for loops in for loops
        let mut code = vec![abx(25, 0, 0), abx(25, 1, 0), abx(25, 2, 0)];
        let m = n.min(16000);
        for i in 0..m { code.push(jump(62, 0, 3 + i, 3 + 2 * m - 1 - i)) }
        for i in 0..m { code.push(jump(63, 0, 3 + m + i, 3 + m - i)) }
        code.push(abc(9, 0, 1, 0));
        t(&mut run, "for loops", simple(code));
        // while loops in while loops
        let mut code = vec![abx(6, 0, 0)];
        for i in 0..m { code.extend([abc(1, 0, 0, 0), jump(28, 0, 2 + 2 * i, 1 + 3 * m - i)]) }
        for i in 0..m { let at = code.len(); code.push(jump(28, 0, at, 1 + 2 * (m - 1 - i))) }
        code.push(abc(9, 0, 1, 0));
        t(&mut run, "while loops", simple(code));
        // for k in f() in each other
        let mut code = vec![abx(6, 0, 0), abx(6, 1, 0), abx(6, 2, 0)];
        for i in 0..m { code.push(jump(28, 0, 3 + i, 3 + m + 2 * (m - 1 - i))) }
        for i in 0..m { code.extend([abc(14, 0, 0, 1), jump(28, 0, 3 + m + 2 * i + 1, 3 + m - i)]) }
        code.push(abc(9, 0, 1, 0));
        t(&mut run, "for-in loops", simple(code));
        // elseif
        let mut code = vec![abx(6, 0, 0)];
        for i in 0..m { code.extend([abc(4, 0, 0, 0x100), jump(28, 0, 1 + 4 * i + 1, 1 + 4 * (i + 1)), abx(27, 0, 1), jump(28, 0, 1 + 4 * i + 3, 1 + 4 * m)]) }
        code.push(abc(9, 0, 1, 0));
        t(&mut run, "elseif", simple(code));
        // closures that share up-values, within each other
        let mut p = proto(0, vec![abc(38, 0, 0, 0), abx(27, 0, 0), abc(9, 0, 1, 0)], vec![string("x")], 200);
        for _ in 0..n.min(9000) {
            let mut code = vec![abx(66, 0, 0)];
            code.extend((0..p.up_values.len()).map(|i| abx(76, 1, i as u32 % 3)));
            code.extend([abx(27, 0, 0), abc(9, 0, 1, 0)]);
            let mut q = proto(3, code, vec![string("x")], 3);
            q.children.push(p);
            p = q;
        }
        // Writing and dropping nested functions needs a stack of its own here
        let data = std::thread::Builder::new().stack_size(1 << 30).spawn(move || write(&header(), &p)).unwrap().join().unwrap();
        t(&mut run, "closures", data);
        // DATA between all, and many functions side by side
        let mut code = vec![];
        for _ in 0..n { code.extend([abx(6, 0, 0), abx(76, 0, 0), abx(76, 0, 0), abx(27, 0, 1), abx(76, 0, 0)]) }
        code.push(abc(9, 0, 1, 0));
        t(&mut run, "data", simple(code));
        // false, nil, false, nil
        let mut code = vec![];
        for _ in 0..n { code.extend([abc(13, 0, 0, 0), abc(26, 1, 3, 0)]) }
        code.push(abc(9, 0, 1, 0));
        t(&mut run, "bools", simple(code));
    }
    for (k, n) in &run.counts { if !k.starts_with("count") || *n > 50 || k.contains("PANIC") { println!("{n:7} {k}") } }
    println!("slowest: {:?}", run.slowest);
}
