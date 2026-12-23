// randomcfg <template luac> <out dir> <count> <seed>: functions of random instructions and jumps
use tools::bytecode::*;
use tools::rng::Rng;

fn abc(op: u32, a: u32, b: u32, c: u32) -> u32 {
    a << 24 | b << 15 | c << 6 | op
}
fn abx(op: u32, a: u32, bx: u32) -> u32 {
    a << 24 | bx << 6 | op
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
    let count: usize = a[3].parse().unwrap();
    let seed: u64 = a[4].parse().unwrap();
    let (header, _) = read(&std::fs::read(&a[1]).unwrap());
    std::fs::create_dir_all(&a[2]).unwrap();
    for i in 0..count {
        let mut r = Rng::new(seed << 32 | i as u64);
        let n = [6, 12, 25, 60][r.below(4)];
        let registers = 2 + r.below(6);
        let far = r.chance(30);
        let mut code: Vec<u32> = (0..registers as u32).map(|x| abx(5, x, x % 3)).collect();
        let start = code.len();
        let end = start + n;
        // A jump may only go to where an instruction begins
        while code.len() < end {
            let reg = |r: &mut Rng| r.below(registers) as u32;
            let at = code.len() as i32;
            let jump = |r: &mut Rng, at: i32| {
                let to = if far || r.chance(20) { r.below(end + 1) as i32 } else { (at + r.below(12) as i32 - 3).clamp(0, end as i32) };
                ((to - at - 1 + 131071) as u32) << 6
            };
            let x = reg(&mut r);
            match r.below(16) {
                0..=3 => {
                    code.push(abc(21 + r.below(3) as u32, r.below(2) as u32, x, [250, 251, reg(&mut r)][r.below(3)]));
                    let j = jump(&mut r, at + 1);
                    code.push(20 | j);
                }
                4 => {
                    let b = if r.chance(70) { x } else { reg(&mut r) };
                    code.push(abc(24, x, b, r.below(2) as u32));
                    let j = jump(&mut r, at + 1);
                    code.push(20 | j);
                }
                5 => {
                    let j = jump(&mut r, at);
                    code.push(20 | j);
                }
                6 if r.chance(40) => {
                    let j = jump(&mut r, at);
                    code.push(28 | j | x << 24);
                }
                7 if r.chance(40) => {
                    code.push(abc(29, x, 0, r.below(2) as u32));
                    let j = jump(&mut r, at + 1);
                    code.push(20 | j);
                }
                8 => code.push(abc(0, x, reg(&mut r), 0)),
                9 => code.push(abc(12 + r.below(5) as u32, x, reg(&mut r), reg(&mut r))),
                10 => code.push(abx(1, x, r.below(3) as u32)),
                11 => code.push(abc(25, x, 1 + r.below(2) as u32, 1 + r.below(3) as u32)),
                12 => code.push(abc(2, x, r.below(2) as u32, 0)),
                13 if r.chance(20) => code.push(abc(27, x, 1 + r.below(2) as u32, 0)),
                _ => code.push(abx(7, x, r.below(3) as u32)),
            }
        }
        for x in 0..registers as u32 {
            if r.chance(50) {
                code.push(abx(7, x, x % 3));
            }
        }
        code.push(abc(27, 0, 1, 0));
        let p = Proto {
            source: vec![0; 8],
            nums: [0, 0, 0, 20],
            constants: vec![string("x"), string("y"), string("f")],
            code,
            ..Default::default()
        };
        std::fs::write(format!("{}/c{seed}_{i:05}", a[2]), write(&header, &p)).unwrap();
    }
}
