// ops <out dir> <count> <seed>: functions of random instructions, of every kind that the C# knows, with jumps
use tools::bytecode::*;
use tools::rng::Rng;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let count: usize = a[2].parse().unwrap();
    let seed: u64 = a[3].parse().unwrap();
    let odd = a.len() > 4;
    std::fs::create_dir_all(&a[1]).unwrap();
    for i in 0..count {
        let mut r = Rng::new(seed << 32 | i as u64);
        let parameters = r.below(3) as u32;
        let up_values = r.below(4);
        let tame = i % 4 != 0;
        let up_values = if tame { 0 } else { up_values };
        let mut main = function(&mut r, parameters, up_values, i % 3 != 0, tame, odd);
        for _ in 0..3 {
            let up_values = r.below(3);
            let child = function(&mut r, 1, up_values, true, tame, odd);
            main.children.push(child);
        }
        // Each closure needs its data, which moves the jumps after it by a few instructions. That is all right here.
        let mut code = Vec::new();
        for &x in &main.code {
            code.push(x);
            if x >> 25 == 66 {
                let n = main.children[(x >> 8 & 0x1FFFF) as usize].up_values.len();
                code.extend((0..n).map(|_| abc(76, 1, 0, r.below(6) as u32)));
            }
        }
        main.code = code;
        main.child_check();
        std::fs::write(format!("{}/o{seed}_{i:05}.hks", a[1]), write(&header(), &main)).unwrap();
    }
}

trait Check {
    fn child_check(&mut self);
}

impl Check for Proto {
    /// Closures only in the main function
    fn child_check(&mut self) {
        for c in &mut self.children {
            c.code.iter_mut().filter(|x| **x >> 25 == 66).for_each(|x| *x = abc(7, 0, 1, 0));
        }
    }
}

fn function(r: &mut Rng, parameters: u32, up_values: usize, has_jumps: bool, tame: bool, odd: bool) -> Proto {
    let registers = 3 + r.below(5);
    let n = std::env::var("SIZE").map_or([4, 8, 14, 30, 60][r.below(5)], |n| n.parse().unwrap());
    let mut constants: Vec<Vec<u8>> = ["x", "name", "f", "日本"].iter().map(|s| string(s)).collect();
    constants.extend([vec![0], vec![1, 0], vec![1, 1]]);
    for n in [0f32, 1.5, -3.0] {
        constants.push([vec![3], n.to_be_bytes().to_vec()].concat());
    }
    if odd {
        for _ in 0..6 {
            let at = r.below(constants.len());
            constants[at] = match r.below(12) {
                0 => [vec![4], vec![0; 8]].concat(),
                1 => string(""),
                2 => string("a\"b\n\\"),
                3 => [vec![4], 4u64.to_be_bytes().to_vec(), vec![0x82, 0xB7, 0xFF, 0]].concat(),
                4 => [vec![4], 4u64.to_be_bytes().to_vec(), vec![b'a', 0, b'b', 0]].concat(),
                5 => vec![1, r.below(2) as u8],
                6 => [vec![3], (r.next() as u32).to_be_bytes().to_vec()].concat(),
                7 => [vec![3], (r.pick(&[f32::NAN, f32::INFINITY, -f32::INFINITY, -0.0, 1e-45, 3.4028235e38, 16777217.0, 1e15, 1e16, 123456.79])).to_be_bytes().to_vec()].concat(),
                9 => string("end"),
                _ => vec![0],
            };
        }
    }
    let k = constants.len();
    let first = if tame { registers + 6 } else { registers } as u32;
    let mut code: Vec<u32> = (0..first).map(|x| abx(if x % 2 == 0 { 25 } else { 6 }, x, x % 3)).collect();
    if !tame && r.chance(20) {
        code.truncate(r.below(code.len()));
    }
    let start = code.len();
    let end = start + n;
    while code.len() < end {
        let reg = |r: &mut Rng| r.below(registers) as u32;
        let rk = |r: &mut Rng| if r.chance(50) { r.below(registers) as u32 } else { 0x100 | r.below(k) as u32 };
        let at = code.len();
        let to = |r: &mut Rng, at: usize| {
            if r.chance(15) { r.below(end + 1) } else { (at + r.below(12)).saturating_sub(3).min(end) }
        };
        let (x, y, z) = (reg(r), reg(r), rk(r));
        let constant = r.below(k) as u32;
        let flag = r.below(2) as u32;
        let small = r.below(4) as u32;
        match r.below(40) {
            0..=2 if has_jumps => {
                let op = r.pick(&[4, 4, 56, 57, 58, 59]);
                let (b, c) = if op == 57 || op == 59 { (constant, y) } else { (x, z) };
                code.push(abc(op, flag, b, c));
                code.push(jump(28, 0, at + 1, to(r, at + 1)));
            }
            3 | 4 if has_jumps => {
                code.push(abc(r.pick(&[1, 71]), x, 0, flag));
                code.push(jump(28, 0, at + 1, to(r, at + 1)));
            }
            5 if has_jumps => code.push(jump(28, 0, at, to(r, at))),
            6 if has_jumps && r.chance(40) => code.push(jump(62, x, at, to(r, at))),
            7 if has_jumps && r.chance(40) => code.push(jump(63, x, at, to(r, at))),
            8 if has_jumps && r.chance(40) => {
                code.push(abc(14, x, 0, small));
                code.push(jump(28, 0, at + 1, to(r, at + 1)));
            }
            9 => code.push(abc(7, x, y, 0)),
            10..=12 if tame && r.chance(15) => {
                // f(g()) or return g()
                code.push(abc(r.pick(&[2, 30, 69]), x + 1, 1 + small.min(2), 0));
                if r.chance(80) {
                    code.push(abc(r.pick(&[2, 30, 69]), x, 0, 1 + small.min(2)));
                } else {
                    code.push(abc(9, x + 1, 0, 0));
                }
            }
            10..=12 => {
                let least = tame as usize;
                let (b, c) = (least + r.below(4 - least), least + r.below(4 - least));
                code.push(abc(r.pick(&[2, 30, 69]), x, b as u32, c as u32));
            }
            13 => code.push(abc(8, x, y, z)),
            14 if r.chance(20) => code.push(abc(9, x, small.max(tame as u32), 0)),
            15 => code.push(abc(r.pick(&[10, 12]), x, y, z)),
            16 | 17 => code.push(abc(r.pick(&[0, 73]), x, y, r.below(k) as u32)),
            18 => code.push(abc(13, x, flag, if has_jumps { r.below(4) as u32 / 3 } else { 0 })),
            19 | 20 => code.push(abc(r.pick(&[15, 74]), x, constant, z)),
            21 => code.push(abc(r.pick(&[16, 20]), x, y, z)),
            22 => code.push(abc(17, x, constant, z)),
            23 if r.chance(20) => {
                code.push(abc(r.pick(&[22, 68]), x, small.max(tame as u32), 0));
                code.push(abc(9, x, 0, 0));
            }
            24 => code.push(abx(25, x, constant)),
            25 => code.push(abc(26, x, x + small.min(2), 0)),
            26 => code.push(abx(27, x, constant)),
            27 if up_values > 0 => code.push(abc(38, x, r.below(up_values) as u32, 0)),
            28 if up_values > 0 => code.push(abc(r.pick(&[39, 70]), x, r.below(up_values) as u32, 0)),
            29 | 30 => code.push(abc(40 + 2 * r.below(6) as u32, x, y, z)),
            31 => code.push(abc(41 + 2 * r.below(6) as u32, x, constant, y)),
            32 => {
                code.push(abc(52, x, 0, 0));
                if r.chance(60) {
                    let b = r.below(4) as u32;
                    if b == 0 && r.chance(70) {
                        code.push(abc(67, x + 1, 0, 0));
                    } else {
                        (1..=b).for_each(|n| code.push(abx(25, x + n, constant)));
                    }
                    code.push(abc(64, x, b, 1 + r.below(10) as u32 / 9));
                }
            }
            33 => code.push(abc(53 + r.below(3) as u32, x, y, 0)),
            34 => code.push(abc(60, x, x, x + 1 + small.min(2))),
            35 => code.push(abx(66, x, r.below(3) as u32)),
            36 if r.chance(50) => code.push(abc(67, x, small.max(tame as u32), 0)),
            37 => code.push(abc(76, 0, 0, 0)),
            38 => {
                code.push(abx(91, x, constant));
                code.push(abc(76, 0, 0, 0));
            }
            39 if r.chance(10) => code.push(abc(64, x, 0, small)),
            _ => code.push(abx(27, x, constant)),
        }
    }
    for x in 0..registers as u32 {
        if r.chance(50) {
            code.push(abx(27, x, x % 3));
        }
    }
    code.push(abc(9, 0, 1, 0));
    let mut p = proto(parameters, code, constants, up_values);
    if r.chance(40) {
        let n = p.code.len();
        for x in 0..r.below(6) {
            let name = if odd { ["(for index)", "", "a b", "日本", "end", "local1"][r.below(6)].to_string() } else { format!("local{x}") };
            let mut local = string(&name)[1..].to_vec();
            if odd && r.chance(20) {
                local = vec![0; 8];
            }
            local.extend((r.below(n) as u32).to_be_bytes());
            local.extend((n as u32).to_be_bytes());
            p.locals.push(local);
        }
    }
    p
}
