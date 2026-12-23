// damage <in dir> <out dir> <count> <seed> [max size]: damaged copies of bytecode files
use tools::bytecode::{protos, read, write};
use tools::rng::Rng;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let count: usize = args[3].parse().unwrap();
    let seed: u64 = args[4].parse().unwrap();
    let max: u64 = args.get(5).map_or(6000, |n| n.parse().unwrap());
    std::fs::create_dir_all(&args[2]).unwrap();
    let mut files: Vec<_> = std::fs::read_dir(&args[1]).unwrap().map(|f| f.unwrap().path()).collect();
    files.retain(|f| f.extension().is_some_and(|e| e == "luac") && f.metadata().unwrap().len() <= max);
    files.sort();
    let mut r = Rng::new(seed);
    for i in 0..count {
        let mut data = std::fs::read(&files[r.below(files.len())]).unwrap();
        let what = r.below(10);
        match what {
            0 => {
                for _ in 0..1 + r.below(4) {
                    let at = r.below(data.len());
                    data[at] = if r.chance(50) { r.next() as u8 } else { data[at] ^ 1 << r.below(8) };
                }
            }
            1 => {
                if r.chance(70) {
                    data.truncate(r.below(data.len()));
                } else {
                    let n = 1 + r.below(8);
                    let at = r.below(data.len());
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
                    match r.below(14) {
                        _ if n == 0 => {}
                        0..=2 => q.code[at] = q.code[at] & 0x00FFFFFF | (r.below(8) as u32) << 24,
                        3 => {
                            let shift = r.pick(&[6, 15]);
                            let v = if r.chance(70) { r.below(12) } else { 250 + r.below(12) };
                            q.code[at] = q.code[at] & !(0x1FF << shift) | (v as u32) << shift;
                        }
                        4 | 5 => {
                            // A jump somewhere else
                            let jumps: Vec<_> = (0..n).filter(|&i| matches!(q.code[i] & 0x3F, 20 | 28 | 30)).collect();
                            if !jumps.is_empty() {
                                let at = r.pick(&jumps);
                                let to = r.below(n + 1) as i32 - at as i32 - 1 + 131071;
                                q.code[at] = q.code[at] & 0xFF00003F | (to as u32) << 6;
                            }
                        }
                        6 => q.code[at] = q.code[at] & !0x3F | r.below(35) as u32,
                        7 => {
                            q.code.remove(at);
                        }
                        8 => {
                            let x = q.code[r.below(n)];
                            q.code.insert(at, x);
                        }
                        9 => {
                            let b = r.below(n);
                            q.code.swap(at, b);
                        }
                        10 => q.code[at] = 20 | (131071 + r.below(6) as u32) << 6,
                        11 if !q.constants.is_empty() => {
                            let c = r.below(q.constants.len());
                            q.constants[c] = if r.chance(50) { vec![0] } else { vec![1, 0] };
                            if r.chance(50) {
                                q.constants[c] = vec![0];
                            }
                        }
                        12 => {
                            let i = r.below(4);
                            q.nums[i] = r.below(8) as u8;
                        }
                        _ if !q.locals.is_empty() => {
                            let l = r.below(q.locals.len());
                            let len = q.locals[l].len();
                            let at = len - 4 * (1 + r.below(2));
                            q.locals[l][at..at + 4].copy_from_slice(&(r.below(n + 2) as u32).to_le_bytes());
                        }
                        _ => {}
                    }
                }
                data = write(&header, &p);
            }
        }
        std::fs::write(format!("{}/d{seed}_{i:05}_{what}.luac", args[2]), data).unwrap();
    }
}
