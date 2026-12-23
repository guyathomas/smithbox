// cfg <out dir> <count> <seed> <instructions>: functions of conditions, jumps, loops and simple statements
use tools::bytecode::*;
use tools::rng::Rng;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (count, seed, n): (usize, u64, usize) = (a[2].parse().unwrap(), a[3].parse().unwrap(), a[4].parse().unwrap());
    std::fs::create_dir_all(&a[1]).unwrap();
    for i in 0..count {
        let mut r = Rng::new(seed << 32 | i as u64);
        let registers = 3 + r.below(6) as u32;
        let near = [4, 12, 60, n][r.below(4)];
        let back = [0, 0, 10, 40][r.below(4)];
        // The kinds of the statements first, so that jumps only go to their starts
        let kinds: Vec<usize> = (0..n).map(|_| r.below(12)).collect();
        let size = |k: usize| match k { 0..=4 => 2, 5 => 3, _ => 1 };
        let mut starts = vec![registers as usize];
        kinds.iter().for_each(|&k| starts.push(starts.last().unwrap() + size(k)));
        let mut code: Vec<u32> = (0..registers).map(|x| abx(6, x, x % 3)).collect();
        for (s, &k) in kinds.iter().enumerate() {
            let x = r.below(registers as usize) as u32;
            let y = r.below(registers as usize) as u32;
            let target = if r.chance(back) { s.saturating_sub(r.below(near)) } else { (s + 1 + r.below(near)).min(n) };
            let at = code.len();
            match k {
                0..=4 => {
                    code.push(match k {
                        0 | 1 => abc(4, r.below(2) as u32, x, 0x100 | r.below(3) as u32),
                        2 => abc(57, 0, 1, y),
                        _ => abc(1, x, 0, r.below(2) as u32),
                    });
                    code.push(jump(28, 0, at + 1, starts[target]));
                }
                5 => code.extend([abx(6, x, 2), abx(25, x + 1, 1), abc(2, x, 2, 1 + r.below(2) as u32)]),
                6 => code.push(abx(25, x, r.below(3) as u32)),
                7 => code.push(abc(7, x, y, 0)),
                8 => code.push(jump(28, 0, at, starts[target])),
                9 => code.push(abc(40, x, y, x)),
                _ => code.push(abx(27, x, r.below(3) as u32)),
            }
        }
        (0..registers).for_each(|x| code.push(abx(27, x, x % 3)));
        code.push(abc(9, 0, 1, 0));
        let p = proto(0, code, vec![string("x"), string("y"), string("f")], 0);
        std::fs::write(format!("{}/g{seed}_{i:05}.hks", a[1]), write(&header(), &p)).unwrap();
    }
}
