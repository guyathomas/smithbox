// stress <template luac> <out dir> <n>: bytecode of extreme shapes
use tools::bytecode::*;
use tools::rng::Rng;

fn abc(op: u32, a: u32, b: u32, c: u32) -> u32 {
    a << 24 | b << 15 | c << 6 | op
}
fn abx(op: u32, a: u32, bx: u32) -> u32 {
    a << 24 | bx << 6 | op
}
fn asbx(op: u32, a: u32, sbx: i32) -> u32 {
    a << 24 | ((sbx + 131071) as u32) << 6 | op
}
fn string(s: &str) -> Vec<u8> {
    let mut c = vec![4];
    c.extend((s.len() as u64 + 1).to_le_bytes());
    c.extend(s.bytes());
    c.push(0);
    c
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let n: usize = a[3].parse().unwrap();
    let (header, _) = read(&std::fs::read(&a[1]).unwrap());
    std::fs::create_dir_all(&a[2]).unwrap();
    let proto = |code: Vec<u32>| Proto {
        source: vec![0; 8],
        nums: [0, 0, 0, 250],
        constants: vec![string("x"), string("y"), string("f")],
        code: code.into_iter().chain([abc(27, 0, 1, 0)]).collect(),
        ..Default::default()
    };
    let save = |name: &str, p: &Proto| std::fs::write(format!("{}/{name}", a[2]), write(&header, p)).unwrap();
    let save_code = |name: &str, code: Vec<u32>| save(name, &proto(code));

    // Functions within functions. The writer is recursive, so build the bytes by hand
    let mut head = Vec::new();
    let mut tail = Vec::new();
    let leaf = proto(vec![]);
    for i in 0..n {
        let mut p = proto(vec![abx(34, 0, 0), abx(7, 0, 0)]);
        let mut bytes = write(&[], &p);
        let code_len = 4 + 4 * p.code.len();
        let code = bytes.split_off(bytes.len() - code_len);
        let at = bytes.len() - 4;
        bytes[at..].copy_from_slice(&1u32.to_le_bytes());
        head.extend(bytes);
        tail.push(code);
        p.code.clear();
        if i == n - 1 {
            head.extend(write(&[], &leaf));
        }
    }
    let mut all = header.clone();
    all.extend(head);
    tail.into_iter().rev().for_each(|t| all.extend(t));
    std::fs::write(format!("{}/functions", a[2]), all).unwrap();

    // a = a + b, over and over
    save_code("sum", [abx(5, 0, 0), abx(5, 1, 1)].into_iter().chain((0..n).map(|_| abc(12, 0, 0, 1))).chain([abx(7, 0, 0)]).collect());
    // a = {a}
    save_code("table", std::iter::once(abx(5, 0, 0)).chain((0..n / 3).flat_map(|_| [abc(10, 1, 1, 0), abc(0, 2, 0, 0), abx(31, 1, 0), abc(0, 0, 1, 0)])).chain([abx(7, 0, 0)]).collect());
    // f(f(f(...)))
    save_code("calls", std::iter::once(abx(5, 0, 0)).chain((0..n / 3).flat_map(|_| [abc(0, 1, 0, 0), abx(5, 0, 2), abc(25, 0, 2, 2)])).chain([abx(7, 0, 0)]).collect());
    // if within if: each jumps to the end
    let ifs = |target: &dyn Fn(usize) -> usize| {
        let mut code = vec![abx(5, 0, 0), abx(5, 1, 1)];
        for i in 0..n {
            code.push(abc(21, 0, 0, 1));
            let at = code.len();
            code.push(asbx(20, 0, target(i) as i32 - at as i32 - 1));
            code.push(abx(7, 0, 0));
        }
        code
    };
    let m = n.min(40000);
    let near = |i: usize, t: usize| t.min(2 + 3 * i + 120000);
    save_code("nested_ifs", ifs(&|i| near(i, 2 + 3 * n)));
    save_code("ifs_in_a_row", ifs(&|i| 2 + 3 * i + 3));
    save_code("to_the_start", ifs(&|i| (2 + 3 * i).saturating_sub(120000)));
    // else if chain
    let mut code = vec![abx(5, 0, 0), abx(5, 1, 1)];
    let end = 2 + 4 * m;
    for i in 0..m {
        let at = 2 + 4 * i;
        code.extend([abc(21, 0, 0, 1), asbx(20, 0, 2), abx(7, 0, 0), asbx(20, 0, end as i32 - (at + 3) as i32 - 1)]);
        let _ = at;
    }
    save_code("else_ifs", code);
    // The same register assigned in each branch, for many registers
    let mut code: Vec<u32> = (0..240).map(|r| abx(5, r, 0)).collect();
    for i in 0..n / 4 {
        code.extend([abc(21, 0, 0, 1), asbx(20, 0, 1), abx(5, (i % 240) as u32, 1)]);
    }
    code.extend((0..240).map(|r| abx(7, r, 0)));
    save_code("phis", code.clone());
    // The same within one loop
    let len = code.len();
    code.push(asbx(20, 0, (240 - len as i32 - 1).max(-131071)));
    save_code("phis_in_a_loop", code);
    // Loops within loops
    let mut code = vec![abx(5, 0, 0), abx(5, 1, 1)];
    let depth = (n / 4).min(16000);
    for _ in 0..depth {
        code.push(abx(7, 0, 0));
    }
    for i in 0..depth {
        code.push(abc(21, 0, 0, 1));
        let at = code.len();
        code.push(asbx(20, 0, (2 + depth - 1 - i) as i32 - at as i32 - 1));
        code.push(abx(7, 1, 1));
    }
    save_code("nested_loops", code);
    // Calls with many arguments
    save_code("arguments", (0..n).map(|_| abc(25, 0, 250, 250)).collect());
    save_code("nils", (0..n).map(|_| abc(3, 0, 249, 0)).collect());
    // Random jumps
    for seed in 0..6 {
        let mut r = Rng::new(seed);
        let count = [n, n / 10, 300, 300, 1000, 1000][seed as usize];
        let mut code = vec![abx(5, 0, 0), abx(5, 1, 1)];
        for _ in 0..count {
            match r.below(3) {
                0 => {
                    code.push(abc(21, 0, 0, 1));
                    let at = code.len() as i32;
                    let to = r.below(3 * count / 2) as i32;
                    code.push(asbx(20, 0, (to - at - 1).clamp(-131071, 131071)));
                }
                1 => code.push(abx(5, r.below(20) as u32, 0)),
                _ => code.push(abx(7, r.below(20) as u32, 0)),
            }
        }
        while code.len() < 3 * count / 2 + 1 {
            code.push(abx(7, 0, 0));
        }
        save_code(&format!("random_{seed}"), code);
    }
}
