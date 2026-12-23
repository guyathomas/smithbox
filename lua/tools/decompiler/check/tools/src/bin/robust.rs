// robust [case]: extreme files, each in its own process, on a thread with 1 MB of stack: result, time and peak memory
use chk::*;

fn f(code: Vec<u32>, children: Vec<Func>) -> Func {
    let s = |t: &str| K::Str([t.as_bytes(), b"\0"].concat());
    Func { stack: 250, constants: vec![s("x"), s("y"), s("f")], code, children, ..Default::default() }
}

/// The function nested in n others, without recursion
fn nest(n: usize, inner: Func) -> Func {
    let mut g = inner;
    for _ in 0..n {
        g = f(vec![abx(34, 0, 0), abx(7, 0, 0), abc(27, 0, 1, 0)], vec![g]);
    }
    g
}

const RET: u32 = 27 | 1 << 15;

fn cases() -> Vec<(&'static str, Box<dyn Fn() -> Vec<u8>>)> {
    fn e(g: Func) -> Vec<u8> {
        let mut out = HEADER.to_vec();
        // The nesting can be deep, so not with recursion
        let mut chain = vec![];
        let mut g = Some(g);
        while let Some(mut x) = g.take() {
            g = if x.children.len() == 1 { x.children.pop() } else { None };
            chain.push((x, g.is_some()));
        }
        let part = |x: &Func, has: bool| {
            let mut y = x.clone();
            if has { y.children = vec![]; }
            let all = emit(&y)[22..].to_vec();
            all
        };
        let mut tails = vec![];
        for (x, has) in chain {
            let p = part(&x, has);
            if has {
                let tail = 4 + 4 * x.code.len();
                let at = p.len() - tail - 4;
                out.extend(&p[..at]);
                out.extend(1u32.to_le_bytes());
                tails.push(p[at + 4..].to_vec());
            } else {
                out.extend(p);
            }
        }
        tails.into_iter().rev().for_each(|t| out.extend(t));
        out
    }
    vec![
        ("returns 300k in 3000 functions", Box::new(|| e(nest(3000, f(vec![RET; 300_000], vec![]))))),
        ("breaks/ifs with returns, deep", Box::new(|| e(nest(3000, f((0..100_000).flat_map(|_| [abc(21, 0, 250, 251), asbx(20, 0, 1), RET]).chain([RET]).collect(), vec![]))))),
        ("overlapping live names", Box::new(|| {
            // Two names of a register are live at once: x = R0 with moves across
            let mut code = vec![abx(5, 0, 0)];
            for i in 0..20_000 { code.extend([abc(21, 0, 250, 251), asbx(20, 0, 1), abx(5, i % 200, 1)]); }
            code.push(abc(25, 0, 200, 1));
            code.push(RET);
            e(nest(3000, f(code, vec![])))
        })),
        ("2 million returns", Box::new(|| e(f(vec![RET; 2_000_000], vec![])))),
        ("many closures of one function", Box::new(|| {
            let mut g = f(vec![abx(5, 0, 0), abx(7, 0, 0), RET], vec![]);
            for _ in 0..40 { g = f(vec![abx(34, 0, 0), abx(7, 0, 0), abx(34, 0, 0), abx(7, 0, 1), RET], vec![g]); }
            e(g)
        })),
        ("closure list", Box::new(|| {
            let mut g = f(vec![abx(5, 0, 0), abx(7, 0, 0), RET], vec![]);
            for _ in 0..4 { let mut c = vec![]; for _ in 0..3000 { c.extend([abx(34, 0, 0), abx(7, 0, 0)]); } c.push(RET); g = f(c, vec![g]); }
            e(g)
        })),
        ("concat chain", Box::new(|| { let mut c = vec![abx(5, 0, 0)]; for _ in 0..9000 { c.extend([abx(5, 1, 1), abc(19, 0, 0, 1)]); } c.extend([abx(7, 0, 0), RET]); e(f(c, vec![])) })),
        ("concats of 200", Box::new(|| { let mut c = vec![]; for _ in 0..9000 { c.push(abc(19, 0, 0, 200)); } c.extend([abx(7, 0, 0), RET]); e(f(c, vec![])) })),
        ("not chain", Box::new(|| { let mut c = vec![abx(5, 0, 0)]; c.extend(vec![abc(18, 0, 0, 0); 9990]); c.extend([abx(7, 0, 0), RET]); e(f(c, vec![])) })),
        ("table in table", Box::new(|| { let mut c = vec![abc(10, 0, 0, 0)]; for _ in 0..9000 { c.extend([abc(10, 1, 0, 0), abc(9, 1, 250, 0), abc(0, 0, 1, 0)]); } c.extend([abx(7, 0, 0), RET]); e(f(c, vec![])) })),
        ("while in while", Box::new(|| { let n = 5000; let mut c = vec![]; for i in 0..n { c.extend([abc(21, 0, 250, 251), to(2 * i + 1, 2 * n + 1 + (n - i - 1) + 1)]); } c.push(abx(5, 0, 0)); for i in 0..n { let at = c.len(); c.push(to(at, 2 * (n - 1 - i))); } c.push(RET); e(f(c, vec![])) })),
        ("jump table", Box::new(|| { let n = 30_000; let mut c = vec![]; for i in 0..n { let at = 3 * i + 1; c.extend([abc(21, 0, 250, 251), to(at, (i * 7919 % n) * 3), abx(5, (i % 200) as u32, 0)]); } c.push(RET); e(f(c, vec![])) })),
        ("jump table small", Box::new(|| { let n = 3000; let mut c = vec![]; for i in 0..n { let at = 3 * i + 1; c.extend([abc(21, 0, 250, 251), to(at, (i * 7919 % n) * 3), abx(5, (i % 200) as u32, 0)]); } c.push(RET); e(f(c, vec![])) })),
        ("irreducible ladder", Box::new(|| { let n = 4000; let mut c = vec![]; for i in 0..n { let at = 3 * i + 1; c.extend([abc(21, 0, 250, 251), to(at, (n - 1 - i) * 3), abx(5, 0, 0)]); } c.push(RET); e(f(c, vec![])) })),
        ("backward ladder", Box::new(|| { let n = 20_000; let mut c = vec![]; for i in 0..n { let at = 3 * i + 1; c.extend([abc(21, 0, 250, 251), to(at, i * 3 / 2), abx(5, 0, 0)]); } c.push(RET); e(f(c, vec![])) })),
        ("for in for", Box::new(|| { let n = 80; let mut c = vec![]; for i in 0..n { let r = 3 * i as u32; c.extend([abx(5, r, 0), abx(5, r + 1, 0), abx(5, r + 2, 0), abc(13, r, r, r + 2), 0]); } let body = c.len(); c.push(abx(5, 249, 0)); for i in (0..n).rev() { let at = c.len(); c[5 * i + 4] = to(5 * i + 4, at); c.push(asbx(28, 3 * i as u32, (5 * i + 5) as i32 - at as i32 - 1)); } let _ = body; c.push(RET); e(f(c, vec![])) })),
        ("500k globals", Box::new(|| { let mut c = vec![]; for _ in 0..500_000 { c.extend([abx(5, 0, 0), abx(7, 0, 1)]); } c.push(RET); e(f(c, vec![])) })),
        ("text of 10 MB used 200k times", Box::new(|| { let mut g = f((0..200_000).flat_map(|_| [abx(1, 0, 0), abx(7, 0, 1)]).chain([RET]).collect(), vec![]); g.constants[0] = K::Str([vec![b'a'; 10 << 20], vec![0]].concat()); e(g) })),
        ("long name in warnings", Box::new(|| { let mut g = f((0..100_000).flat_map(|i| [abx(5, i % 2, 0), abx(7, 0, 0)]).chain([RET]).collect(), vec![]); g.constants[0] = K::Str([vec![b'a'; 1 << 20], vec![0]].concat()); e(g) })),
        ("60000 children", Box::new(|| { let k: Vec<_> = (0..60_000).map(|_| f(vec![RET], vec![])).collect(); e(f((0..60_000).flat_map(|i| [abx(34, 0, i), abx(7, 0, 0)]).chain([RET]).collect(), k)) })),
        ("closures with 255 up-values", Box::new(|| { let mut g = f(vec![RET], vec![]); g.ups = 255; let mut c = vec![]; for _ in 0..8000 { c.push(abx(34, 0, 0)); c.extend(vec![abc(0, 0, 1, 0); 255]); } c.push(RET); e(f(c, vec![g])) })),
        ("many locals", Box::new(|| { let mut g = f((0..100_000).map(|i| abx(5, i % 200, 0)).chain([RET]).collect(), vec![]); g.locals = (0..300_000u32).map(|i| (b"v\0".to_vec(), i % 100_000, 100_000)).collect(); e(g) })),
        ("a million jumps", Box::new(|| { let n = 1_000_000; e(f((0..n).map(|i| to(i, i + 1)).chain([RET]).collect(), vec![])) })),
        ("600k conditions to the next", Box::new(|| { let n = 600_000; e(f((0..n).flat_map(|i| [abc(21, 0, 250, 251), to(2 * i + 1, 2 * i + 2)]).chain([RET]).collect(), vec![])) })),
        ("300k conditions to the end", Box::new(|| { let n = 300_000; e(f((0..n).flat_map(|i| [abc(21, 0, 250, 251), to(2 * i + 1, 2 * n)]).chain([RET]).collect(), vec![])) })),
        ("9000 conditions to the end", Box::new(|| { let n = 9000; e(f((0..n).flat_map(|i| [abc(21, 0, 250, 251), to(2 * i + 1, 2 * n)]).chain([RET]).collect(), vec![])) })),
        ("9000 conditions alternating", Box::new(|| { let n = 9000; e(f((0..n).flat_map(|i| [abc(21, (i % 2) as u32, 250, 251), to(2 * i + 1, 2 * n + (i % 2))]).chain([abx(5, 0, 0), RET]).collect(), vec![])) })),
        ("bool values", Box::new(|| { let n = 60_000; e(f((0..n).flat_map(|i| [abc(21, 0, 250, 251), to(5 * i + 1, 5 * i + 3), abc(2, 0, 0, 1), abc(2, 0, 1, 0), abx(7, 0, 0)]).chain([RET]).collect(), vec![])) })),
        ("a value from 20000 branches", Box::new(|| { let n = 20_000; e(f((0..n).flat_map(|i| [abc(21, 0, 250, 251), to(4 * i + 1, 4 * i + 4), abx(5, 0, 1), to(4 * i + 3, 4 * n)]).chain([abx(7, 0, 0), RET]).collect(), vec![])) })),
        ("200 registers over 3000 branches", Box::new(|| { let n = 3000; e(f((0..200).map(|r| abx(5, r, 0)).chain((0..n).flat_map(|i| [abc(21, 0, 250, 251), to(203 * i + 201, 203 * i + 403)].into_iter().chain((0..200).map(|r| abc(12, r, r, r))).chain([abx(5, 0, 1)]))).chain((0..200).map(|r| abx(7, r, 0))).chain([RET]).collect(), vec![])) })),
        ("locals all at 0", Box::new(|| { let mut g = f((0..1000).map(|i| abx(5, i % 200, 0)).chain([RET]).collect(), vec![]); g.locals = (0..1_000_000u32).map(|_| (b"v\0".to_vec(), 0, 9)).collect(); e(g) })),
    ]
}

fn to(from: usize, target: usize) -> u32 {
    asbx(20, 0, target as i32 - from as i32 - 1)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let all = cases();
    if let Some(i) = args.get(1).and_then(|a| a.parse::<usize>().ok()) {
        let (name, make) = &all[i];
        let data = make();
        if let Some(out) = args.get(2) { std::fs::write(out, &data).unwrap(); return }
        let size = data.len();
        let start = std::time::Instant::now();
        let r = std::thread::Builder::new().stack_size(1 << 20).spawn(move || match sb_lua::luadec_core::LuaFile::read(&data) {
            Ok(l) => sb_lua::luadec_passes::decompile(&l).map_err(|e| e.to_string()),
            Err(e) => Err(format!("read: {e}")),
        }).unwrap().join();
        let time = start.elapsed().as_secs_f64();
        let status = std::fs::read_to_string("/proc/self/status").unwrap();
        let peak: usize = status.lines().find(|l| l.starts_with("VmHWM")).unwrap().split_whitespace().nth(1).unwrap().parse().unwrap();
        let r = match r { Err(_) => "PANIC".into(), Ok(Ok(t)) => format!("text of {} bytes, {} warnings", t.len(), t.matches("-- Warning").count()), Ok(Err(e)) => format!("error {}", e.replace('\n', " ").chars().take(150).collect::<String>()) };
        println!("{i:2} {name}: file {} KB, {time:.2} s, peak {} MB, {r}", size >> 10, peak >> 10);
        return;
    }
    for i in 0..all.len() {
        let me = std::env::current_exe().unwrap();
        let mut child = std::process::Command::new("sh").arg("-c").arg(format!("ulimit -v 14000000; exec timeout 60 {} {i}", me.display())).spawn().unwrap();
        let s = child.wait().unwrap();
        if !s.success() { println!("{i:2} {}: {s}", all[i].0) }
    }
}
