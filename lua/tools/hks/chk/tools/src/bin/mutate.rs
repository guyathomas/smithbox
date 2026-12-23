// mutate <in dir> <out dir> <count> <seed>: files that stay valid but become odd. Jumps are kept as places, so code can be
// added, moved and taken away without breaking them; functions and constants wander between files.
use tools::bytecode::*;
use tools::rng::Rng;

/// Code with its jumps as (instruction, target)
fn targets(code: &[u32]) -> Vec<Option<usize>> {
    code.iter()
        .enumerate()
        .map(|(i, x)| match x >> 25 {
            28 | 62 | 63 => {
                let t = i as i64 + 1 + i64::from(x >> 8 & 0x1FFFF) - 0xFFFF;
                Some(t.clamp(0, code.len() as i64) as usize)
            }
            _ => None,
        })
        .collect()
}

fn relink(code: &mut [u32], targets: &[Option<usize>]) {
    for (i, t) in targets.iter().enumerate() {
        if let Some(t) = t {
            code[i] = jump(code[i] >> 25, code[i] & 0xFF, i, *t);
        }
    }
}

/// Replaces code[at..at+cut] with other code (without jumps, or with jumps relative to its own start)
fn splice(p: &mut Proto, at: usize, cut: usize, new: &[u32]) {
    let mut t = targets(&p.code);
    let nt = targets(new);
    let (n, grow) = (new.len(), new.len() as i64 - cut as i64);
    for t in t.iter_mut().flatten() {
        if *t > at + cut || *t == at + cut && cut > 0 {
            *t = (*t as i64 + grow) as usize;
        } else if *t > at {
            *t = at;
        }
    }
    p.code.splice(at..at + cut, new.iter().copied());
    t.splice(at..at + cut, nt.iter().map(|t| t.map(|t| t + at)));
    relink(&mut p.code, &t);
    for l in &mut p.locals {
        let e = l.len();
        let s = u32::from_be_bytes(l[e - 8..e - 4].try_into().unwrap()) as usize;
        if s > at { l[e - 8..e - 4].copy_from_slice(&((s + n).saturating_sub(cut) as u32).to_be_bytes()) }
    }
}

fn is_pair(code: &[u32], i: usize) -> bool {
    // The jump or data that belongs to the instruction before it
    i > 0 && (matches!(code[i - 1] >> 25, 1 | 71 | 4 | 56..=59 | 14) || code[i] >> 25 == 76)
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (count, seed): (usize, u64) = (a[3].parse().unwrap(), a[4].parse().unwrap());
    std::fs::create_dir_all(&a[2]).unwrap();
    let mut files: Vec<_> = std::fs::read_dir(&a[1]).unwrap().map(|f| f.unwrap().path()).collect();
    files.retain(|f| f.metadata().unwrap().len() < 12000);
    files.sort();
    for i in 0..count {
        let mut r = Rng::new(seed << 32 | i as u64);
        let (mut h, mut p) = read(&std::fs::read(&files[r.below(files.len())]).unwrap());
        let (h2, mut other) = read(&std::fs::read(&files[r.below(files.len())]).unwrap());
        for _ in 0..1 + r.below(4) {
            let mut all = Vec::new();
            protos(&mut p, &mut all);
            let which = r.below(all.len());
            let q = unsafe { &mut *all[which] };
            let mut others = Vec::new();
            protos(&mut other, &mut others);
            let o = unsafe { &*others[r.below(others.len())] };
            let n = q.code.len();
            if n < 3 { continue }
            let at = r.below(n);
            let op = q.code[at] >> 25;
            let near = |r: &mut Rng, x: u32| (x + r.below(3) as u32).saturating_sub(1);
            match r.below(20) {
                0 | 1 if !is_pair(&q.code, at) => {
                    // The same operands for a relative of the instruction
                    let family: &[u32] = match op {
                        0 | 73 | 10 | 12 | 40..=51 => &[0, 73, 10, 12, 40, 41, 42, 43, 44, 45, 46, 47, 48, 49, 50, 51, 8],
                        15..=17 | 20 | 74 => &[15, 16, 17, 20, 74],
                        6 | 91 | 25 | 27 => &[6, 91, 25, 27],
                        2 | 30 | 69 | 22 | 68 => &[2, 30, 69, 22, 68, 9],
                        4 | 56..=59 => &[4, 56, 57, 58, 59],
                        1 | 71 => &[1, 71],
                        7 | 53..=55 | 38 | 39 | 70 => &[7, 53, 54, 55, 38, 39, 70],
                        13 | 26 | 67 => &[13, 26, 67, 7],
                        _ => &[],
                    };
                    if !family.is_empty() { q.code[at] = q.code[at] & 0x1FF_FFFF | r.pick(family) << 25 }
                }
                2 | 3 if !matches!(op, 28 | 62 | 63 | 6 | 91 | 25 | 27 | 66 | 76) => {
                    let (x, b, c) = (q.code[at], q.code[at] >> 17 & 0xFF, q.code[at] >> 8 & 0x1FF);
                    q.code[at] = match r.below(5) {
                        0 => abc(op, near(&mut r, x & 0xFF), b, c),
                        1 => abc(op, x, near(&mut r, b), c),
                        2 => abc(op, x, b, near(&mut r, c)),
                        3 => abc(op, x, b, c ^ 0x100),
                        _ => abc(op, x, b, r.pick(&[0, 0x100, 1, 0x101])),
                    };
                }
                4 | 5 => {
                    // One statement again, somewhere else
                    let len = 1 + r.below(6).min(n - at - 1);
                    let part = q.code[at..at + len].to_vec();
                    if !part.iter().any(|x| matches!(x >> 25, 66 | 63 | 62)) {
                        let to = r.below(n);
                        if !is_pair(&q.code, to) { splice(q, to, 0, &part) }
                    }
                }
                6 | 7 => {
                    // Statements of another file
                    let m = o.code.len();
                    let from = r.below(m);
                    let len = (1 + r.below(12)).min(m - from);
                    let part = o.code[from..from + len].to_vec();
                    if !part.iter().any(|x| x >> 25 == 66) && !is_pair(&q.code, at) { splice(q, at, 0, &part) }
                }
                8 | 9 => {
                    let len = (1 + r.below(5)).min(n - at - 1);
                    if !q.code[at..(at + len + 4).min(n)].iter().any(|x| x >> 25 == 66 || x >> 25 == 76) { splice(q, at, len, &[]) }
                }
                10 => {
                    // DATA in front of or after anything but a closure's own
                    if op != 76 && op != 66 { let d = vec![abx(76, 1, 2); 1 + r.below(3)]; splice(q, at, 0, &d) }
                }
                11 => {
                    // A function of another file, called with the up-values it has
                    q.children.push(o.clone());
                    let k = q.children.len() as u32 - 1;
                    let mut part = vec![abx(66, r.below(4) as u32, k)];
                    part.extend(o.up_values.iter().map(|_| abx(76, 1, 0)));
                    if !is_pair(&q.code, at) { splice(q, at, 0, &part) }
                }
                12 => { // Two registers change places everywhere
                    let (x, y) = (r.below(5) as u32, r.below(5) as u32);
                    let swap = |z: u32| if z == x { y } else if z == y { x } else { z };
                    for c in q.code.iter_mut().filter(|c| matches!(**c >> 25, 7 | 53..=55 | 0 | 10 | 6 | 25 | 27 | 15 | 40 | 42 | 1)) {
                        *c = *c & !0xFF | swap(*c & 0xFF);
                        if matches!(*c >> 25, 7 | 53..=55 | 0 | 10 | 40 | 42) {
                            *c = *c & !(0xFF << 17) | swap(*c >> 17 & 0xFF) << 17;
                        }
                    }
                }
                13 if !q.constants.is_empty() => {
                    let by = r.below(3).min(q.constants.len());
                    q.constants.rotate_left(by);
                    if h[10] == h2[10] && r.chance(50) { q.constants.extend(o.constants.iter().cloned()); q.constants.rotate_right(1) }
                }
                14 => {
                    // A test turned around, or its jump to where another goes
                    if matches!(op, 4 | 56..=59) { q.code[at] ^= 1 }
                    let t = targets(&q.code);
                    let jumps: Vec<_> = (0..n).filter(|&i| q.code[i] >> 25 == 28).collect();
                    if !jumps.is_empty() {
                        let (x, y) = (r.pick(&jumps), r.pick(&jumps));
                        q.code[x] = jump(28, 0, x, t[y].unwrap());
                    }
                }
                15 => { let v = r.below(7) as u32; q.head[4..8].copy_from_slice(&v.to_be_bytes()) }
                16 => {
                    let mut l = string(["a", "(x", "for", "名前"][r.below(4)])[1..].to_vec();
                    l.extend((r.below(n + 2) as u32).to_be_bytes());
                    l.extend((r.below(n + 2) as u32).to_be_bytes());
                    let to = r.below(q.locals.len() + 1);
                    q.locals.insert(to, l);
                }
                17 => {
                    let x = r.below(4) as u32;
                    let y = r.below(3) as u32;
                    let part = [abc(13, x, 0, 0), abc(26, x + 1, x + 1 + y, 0)];
                    if !is_pair(&q.code, at) { splice(q, at, 0, &part) }
                }
                18 => q.locals.retain(|_| false),
                19 => { let c = r.below(4) as u32; let part = [abc(2, r.below(4) as u32, c, 0), abc(r.pick(&[2, 22, 9, 64]), r.below(3) as u32, 0, r.below(3) as u32)]; if !is_pair(&q.code, at) { splice(q, at, 0, &part) } }
                _ => {}
            }
        }
        h[6] = r.below(2) as u8;
        // The number size of a function from another file may be another; those files can't be read, which is all right
        std::fs::write(format!("{}/m{seed}_{i:05}.hks", a[2]), write(&h, &p)).unwrap();
    }
}
