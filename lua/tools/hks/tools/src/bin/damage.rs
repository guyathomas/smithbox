// damage <in dir> <out dir> <count> <seed> [max size]: damaged copies of bytecode files
use tools::bytecode::{protos, read, write};
use tools::rng::Rng;

/// The instructions that the C# knows
const KNOWN: [u32; 58] = [
    0, 1, 2, 4, 6, 7, 8, 9, 10, 12, 13, 14, 15, 16, 17, 20, 22, 25, 26, 27, 28, 30, 38, 39, 40, 41, 42, 43, 44, 45, 46, 47,
    48, 49, 50, 51, 52, 53, 54, 55, 56, 57, 58, 59, 60, 62, 63, 64, 66, 67, 68, 69, 70, 71, 73, 74, 76, 91,
];

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let count: usize = args[3].parse().unwrap();
    let seed: u64 = args[4].parse().unwrap();
    let max: u64 = args.get(5).map_or(6000, |n| n.parse().unwrap());
    std::fs::create_dir_all(&args[2]).unwrap();
    let mut files: Vec<_> = std::fs::read_dir(&args[1]).unwrap().map(|f| f.unwrap().path()).collect();
    files.retain(|f| f.metadata().unwrap().len() <= max);
    files.sort();
    let mut r = Rng::new(seed);
    for i in 0..count {
        let mut data = std::fs::read(&files[r.below(files.len())]).unwrap();
        let what = r.below(10);
        match what {
            0 => {
                for _ in 0..1 + r.below(4) {
                    // Nothing reads most of the header
                    let at = if r.chance(5) { r.below(12) } else { 0xEE + r.below(data.len() - 0xEE) };
                    data[at] = if r.chance(50) { r.next() as u8 } else { data[at] ^ 1 << r.below(8) };
                }
            }
            1 => {
                if r.chance(70) {
                    data.truncate(r.below(data.len()));
                } else {
                    let n = 1 + r.below(8);
                    let at = 0xEE + r.below(data.len() - 0xEE);
                    if r.chance(50) {
                        data.splice(at..at, (0..n).map(|_| r.next() as u8).collect::<Vec<_>>());
                    } else {
                        data.drain(at..(at + n).min(data.len()));
                    }
                }
            }
            _ => {
                let (header, mut p) = read(&data);
                for _ in 0..1 + r.below(3) {
                    let mut all = Vec::new();
                    protos(&mut p, &mut all);
                    let which = r.below(all.len());
                    let q = unsafe { &mut *all[which] };
                    let n = q.code.len();
                    let at = r.below(n);
                    match r.below(16) {
                        _ if n == 0 => {}
                        0..=2 => q.code[at] = q.code[at] & !0xFF | r.below(8) as u32,
                        3 => {
                            let v = if r.chance(70) { r.below(12) } else { 254 + r.below(6) };
                            q.code[at] = q.code[at] & !(0x1FF << 8) | (v as u32) << 8;
                        }
                        4 => q.code[at] = q.code[at] & !(0xFF << 17) | (r.below(8) as u32) << 17,
                        5 | 6 => {
                            // A jump somewhere else
                            let jumps: Vec<_> =
                                (0..n).filter(|&i| matches!(q.code[i] >> 25, 28 | 62 | 63)).collect();
                            if !jumps.is_empty() {
                                let at = r.pick(&jumps);
                                let to = r.below(n + 1) as i32 - at as i32 - 1 + 0xFFFF;
                                q.code[at] = q.code[at] & 0xFE0000FF | (to as u32) << 8;
                            }
                        }
                        7 => {
                            let op = if r.chance(95) { r.pick(&KNOWN) } else { r.below(128) as u32 };
                            q.code[at] = q.code[at] & 0x1FFFFFF | op << 25;
                        }
                        8 => {
                            q.code.remove(at);
                        }
                        9 => {
                            let x = q.code[r.below(n)];
                            q.code.insert(at, x);
                        }
                        10 => {
                            let b = r.below(n);
                            q.code.swap(at, b);
                        }
                        11 => q.code[at] = 28 << 25 | (0xFFFF + r.below(6) as u32) << 8,
                        12 if !q.constants.is_empty() => {
                            let c = r.below(q.constants.len());
                            q.constants[c] = if r.chance(50) { vec![0] } else { vec![1, r.below(3) as u8] };
                        }
                        13 => {
                            let v = if r.chance(80) { r.below(8) as u32 } else { r.next() as u32 };
                            q.head[4..8].copy_from_slice(&v.to_be_bytes());
                        }
                        14 => q.code.insert(at, 76 << 25 | r.below(3) as u32),
                        _ if !q.locals.is_empty() => {
                            let l = r.below(q.locals.len());
                            let len = q.locals[l].len();
                            let at = len - 4 * (1 + r.below(2));
                            q.locals[l][at..at + 4].copy_from_slice(&(r.below(n + 2) as u32).to_be_bytes());
                        }
                        _ => {
                            // Up-values can only be added, or the closure instruction has too much data
                            if r.chance(50) {
                                q.up_values.push(vec![0; 8]);
                            } else {
                                q.up_values.pop();
                            }
                        }
                    }
                }
                data = write(&header, &p);
            }
        }
        std::fs::write(format!("{}/d{seed}_{i:05}_{what}.hks", args[2]), data).unwrap();
    }
}
