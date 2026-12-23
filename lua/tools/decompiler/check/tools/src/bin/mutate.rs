// mutate <in dir> <out dir> <count> <seed> [max bytes]: bytecode that is still well-formed, but that no compiler makes
use chk::*;

/// Instructions whose next one belongs to them
fn is_pair(i: u32) -> bool {
    matches!(op(i), 21..=24 | 29)
}

/// Moves all jump targets by a map from old to new positions.
fn relink(code: &mut [u32], targets: &[Option<i32>]) {
    for (at, i) in code.iter_mut().enumerate() {
        if let Some(Some(to)) = targets.get(at) {
            *i = asbx(op(*i), a(*i), to - at as i32 - 1);
        }
    }
}

fn targets(code: &[u32]) -> Vec<Option<i32>> {
    code.iter().enumerate().map(|(at, &i)| is_jump(i).then(|| at as i32 + 1 + sbx(i))).collect()
}

/// Inserts instructions. Jumps go to where they went before.
fn insert(code: &mut Vec<u32>, at: usize, new: &[u32], inside: bool) {
    let n = new.len() as i32;
    let mut t = targets(code);
    let at_ = at as i32;
    t.iter_mut().flatten().for_each(|t| if *t > at_ || (*t == at_ && !inside) { *t += n });
    // The new ones' targets are positions after the insertion
    t.splice(at..at, vec![None; new.len()]);
    code.splice(at..at, new.iter().copied());
    relink(code, &t);
}

fn remove(code: &mut Vec<u32>, at: usize) {
    let mut t = targets(code);
    t.iter_mut().flatten().for_each(|t| if *t > at as i32 { *t -= 1 });
    t.remove(at);
    code.remove(at);
    relink(code, &t);
}

fn to(op_: u32, a_: u32, from: usize, to: usize) -> u32 {
    asbx(op_, a_, to as i32 - from as i32 - 1)
}

fn mutate(f: &mut Func, r: &mut Rng, flow: bool) -> &'static str {
    let n = f.code.len();
    let at = r.n(n);
    let stack = f.stack.max(2) as usize;
    let reg = |r: &mut Rng| if r.p(70) { r.n(stack.min(6)) } else { r.n(stack) } as u32;
    let rk = |r: &mut Rng, k: usize| if r.p(65) || k == 0 { r.n(stack.min(8)) } else { 250 + r.n(k.min(20)) } as u32;
    let k = f.constants.len();
    let jumps: Vec<usize> = (0..n).filter(|&i| is_jump(f.code[i])).collect();
    match if flow { *r.of(&[4, 5, 6, 7, 12, 14, 16, 17, 18, 19, 21]) } else { r.n(27) } {
        // Operands
        0 | 1 => { let v = reg(r); f.code[at] = f.code[at] & 0xFFFFFF | v << 24; "a" }
        2 | 3 => {
            let i = f.code[at];
            f.code[at] = match op(i) {
                0 | 17 | 18 | 11 => abc(op(i), a(i), reg(r), c(i)),
                1 | 5 | 7 if k > 0 => abx(op(i), a(i), r.n(k) as u32),
                2 => abc(2, a(i), r.n(2) as u32, r.n(2) as u32),
                3 => abc(3, a(i), a(i) + r.n(4) as u32, 0),
                4 | 8 => abc(op(i), a(i), r.n(f.ups.max(1) as usize) as u32, 0),
                12..=16 | 9 => abc(op(i), a(i), rk(r, k), rk(r, k)),
                6 => abc(6, a(i), reg(r), rk(r, k)),
                19 => { let b_ = reg(r); abc(19, a(i), b_, b_ + 1 + r.n(3) as u32) }
                21..=23 => abc(op(i), r.n(2) as u32, rk(r, k), rk(r, k)),
                24 => abc(24, a(i), if r.p(50) { a(i) } else { reg(r) }, r.n(2) as u32),
                25 | 26 => abc(op(i), a(i), r.n(5) as u32, r.n(5) as u32),
                27 => abc(27, a(i), r.n(5) as u32, 0),
                29 => abc(29, a(i), 0, r.n(4) as u32),
                31 | 32 => abx(op(i), a(i), r.n(40) as u32),
                34 => abx(34, a(i), r.n(f.children.len().max(1)) as u32),
                _ => i,
            };
            "operand"
        }
        // Jump targets
        4..=6 if !jumps.is_empty() => {
            let j = *r.of(&jumps);
            let t = match r.n(4) { 0 => r.n(n), 1 => (j + 1 + r.n(6)).min(n - 1), 2 => j.saturating_sub(r.n(8)), _ => (j as i32 + 1 + sbx(f.code[j]) + r.n(5) as i32 - 2).clamp(0, n as i32 - 1) as usize };
            f.code[j] = to(op(f.code[j]), a(f.code[j]), j, t);
            "target"
        }
        // Two jumps exchange their targets
        7 if jumps.len() > 1 => {
            let (x, y) = (*r.of(&jumps), *r.of(&jumps));
            let t = targets(&f.code);
            f.code[x] = to(op(f.code[x]), a(f.code[x]), x, t[y].unwrap().max(0) as usize);
            f.code[y] = to(op(f.code[y]), a(f.code[y]), y, t[x].unwrap().max(0) as usize);
            "exchange"
        }
        8 | 9 if at + 1 < n => { f.code.swap(at, at + 1); "swap" }
        10 => { let y = r.n(n); f.code.swap(at, y); "swapfar" }
        // Without returns, or with more of them
        11 => {
            let returns: Vec<usize> = (0..n).filter(|&i| op(f.code[i]) == 27).collect();
            if let Some(&i) = returns.get(r.n(returns.len())) {
                if r.p(50) && n > 1 { remove(&mut f.code, i) } else { f.code[i] = abc(0, reg(r), reg(r), 0) }
            }
            "noreturn"
        }
        12 => { let i = abc(27, reg(r), r.n(3) as u32, 0); insert(&mut f.code, at, &[i], r.p(50)); "return" }
        13 => { if n > 1 { remove(&mut f.code, at) } "remove" }
        // Something that can't be reached, or is jumped over
        14 | 15 => {
            let len = 1 + r.n(6).min(n - at);
            let from = r.n(n);
            let mut new = vec![asbx(20, 0, len as i32)];
            new.extend(f.code[from..].iter().take(len).filter(|&&i| !is_jump(i) && !is_pair(i)));
            new[0] = asbx(20, 0, new.len() as i32 - 1);
            insert(&mut f.code, at, &new, r.p(50));
            "unreachable"
        }
        // Another way into (or out of) a loop or branch
        16..=18 => {
            let t = r.n(n);
            let (x, y) = (rk(r, k), reg(r));
            let test = if r.p(60) { abc(*r.of(&[21, 22, 23]), r.n(2) as u32, x, y) } else { abc(24, y, y, r.n(2) as u32) };
            let t = if t >= at { t + 2 } else { t };
            let new = [test, to(20, 0, at + 1, t)];
            insert(&mut f.code, at, &new, r.p(50));
            "entry"
        }
        19 => { let t = r.n(n); let t = if t >= at { t + 1 } else { t }; insert(&mut f.code, at, &[to(20, 0, at, t)], r.p(50)); "goto" }
        // Another operation with the same operands
        20 => {
            let i = f.code[at];
            let same: &[u32] = match op(i) { 12..=16 => &[12, 13, 14, 15, 16], 21..=23 => &[21, 22, 23], 1 | 5 | 7 => &[1, 5, 7], 0 | 17 | 18 => &[0, 17, 18], 25 | 26 => &[25, 26], 6 | 11 => &[6, 11], 31 | 32 => &[31, 32], 20 | 28 | 30 => &[20, 20, 28, 30], 4 | 8 => &[4, 8], _ => return "none" };
            f.code[at] = i & !63 | *r.of(same);
            "opcode"
        }
        // A piece of the code again, or somewhere else
        21 | 22 => {
            let len = 1 + r.n(8).min(n - at - 1);
            let piece = f.code[at..at + len].to_vec();
            if r.p(50) && len < n {
                (0..len).for_each(|_| remove(&mut f.code, at));
            }
            let t = r.n(f.code.len() + 1);
            insert(&mut f.code, t, &piece, r.p(50));
            "piece"
        }
        // Debug information
        23 => {
            if f.locals.is_empty() || r.p(20) {
                let s = r.n(n) as u32;
                f.locals.push((b"extra\0".to_vec(), s, s + r.n(9) as u32));
            } else {
                let l = r.n(f.locals.len());
                let l = &mut f.locals[l];
                match r.n(4) {
                    0 => l.1 = r.n(n + 1) as u32,
                    1 => l.2 = r.n(n + 1) as u32,
                    2 => l.0 = r.of(&[&b"\0"[..], b"", b"(x\0", b"x y\0", b"\x83\x5C\0", b"\xFF\x80\0", b"end\0", b"f0_local0\0"]).to_vec(),
                    _ => { f.locals.pop(); }
                }
            }
            "debug"
        }
        24 if k > 0 => {
            let i = r.n(k);
            f.constants[i] = match r.n(6) {
                0 => K::Nil,
                1 => K::Num(r.next()),
                2 => K::Num((r.next() as i32 as f64 * 0.0625).to_bits()),
                3 => K::Str(r.of(&[&b"\0"[..], b"", b"a\0b\0", b"\x83\x5C\0", b"\xFF\x80\0", b"end\0", b"\r\n\"\\\0", b"\x81\0"]).to_vec()),
                4 => f.constants[r.n(k)].clone(),
                _ => K::Raw(r.of(&[&[1, 1][..], &[1, 0], &[0x13, 1, 2, 3, 4, 5, 6, 7, 8], &[7], &[3, 0, 0, 0, 0, 0, 0, 0xF8, 0x7F], &[3, 0, 0, 0, 0, 0, 0, 0xF0, 0xFF], &[3, 0, 0, 0, 0, 0, 0, 0, 0x80]]).to_vec()),
            };
            "constant"
        }
        25 => {
            match r.n(4) { 0 => f.params = r.n(6) as u8, 1 => f.vararg = r.n(4) as u8, 2 => f.ups = r.n(4) as u8, _ => f.stack = r.n(250) as u8 };
            "numbers"
        }
        _ if !f.children.is_empty() => {
            let c = r.n(f.children.len());
            let child = f.children[c].clone();
            match r.n(3) { 0 => f.children.push(child), 1 => { let mut child = child; child.children.clear(); f.children[c] = child } _ => f.children.swap(0, c) }
            "children"
        }
        _ => "none",
    }
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (count, seed): (u64, u64) = (a[3].parse().unwrap(), a[4].parse().unwrap());
    let max: u64 = a.get(5).map_or(2500, |n| n.parse().unwrap());
    std::fs::create_dir_all(&a[2]).unwrap();
    let mut files: Vec<_> = std::fs::read_dir(&a[1]).unwrap().map(|f| f.unwrap()).filter(|f| f.metadata().unwrap().len() < max).map(|f| f.path()).collect();
    files.sort();
    let mut kinds = std::collections::BTreeMap::<&str, usize>::new();
    for i in 0..count {
        let mut r = Rng::new(seed << 24 | i | 1 << 60);
        let mut f = parse(&std::fs::read(r.of(&files)).unwrap());
        for _ in 0..a.get(6).map_or(*r.of(&[1, 1, 1, 2, 2, 3, 5]), |n| n.parse().unwrap()) {
            let mut which = r.n(f.count());
            *kinds.entry(mutate(f.nth(&mut which).unwrap(), &mut r, a.get(7).is_some())).or_default() += 1;
        }
        std::fs::write(format!("{}/m{seed}_{i:05}", a[2]), emit(&f)).unwrap();
    }
    println!("{kinds:?}");
}
