// endless <programs.json> <count>: which of the generator's damaged files the C# doesn't end for
#[path = "/home/user/wt/lua-decompiler/tauri/crates/sb-lua/tests/luadec_common/mod.rs"]
mod luadec_common;

struct Lcg(u32);

impl Lcg {
    fn below(&mut self, count: usize) -> usize {
        self.0 = self.0.wrapping_mul(1664525).wrapping_add(1013904223);
        ((u64::from(self.0) * count as u64) >> 32) as usize
    }
}

fn main() {
    let count: usize = std::env::args().nth(1).unwrap().parse().unwrap();
    let out = std::env::args().nth(2);
    let json: serde_json::Value = serde_json::from_str(&std::fs::read_to_string("/home/user/wt/lua-decompiler/tauri/crates/sb-lua/tests/fixtures/luadec_passes/programs.json").unwrap()).unwrap();
    let all: Vec<_> = json.as_array().unwrap().iter().map(|p| (p["Name"].as_str().unwrap().to_string(), luadec_common::base64(p["Bytecode"].as_str().unwrap()))).collect();
    let endless = |data: &[u8]| {
        let r = tools::run(data, false);
        r.0 == 'E' && (r.1.contains("circle") || r.1.contains("back to itself") || r.1.contains("too ") || r.1.contains("don't come"))
    };
    for (n, d) in &all {
        if endless(d) { println!("{n}"); }
    }
    let programs: Vec<_> = all.iter().filter(|p| p.1.len() < 3000).collect();
    let mut random = Lcg(1);
    let mut list = vec![];
    for i in 0..count {
        let mut data = programs[random.below(programs.len())].1.clone();
        if random.below(40) == 0 {
            data.truncate(random.below(data.len()));
        }
        for _ in 0..random.below(3) + 1 {
            if data.is_empty() {
                break;
            }
            let at = random.below(data.len());
            data[at] = if random.below(3) == 0 { random.below(256) as u8 } else { data[at] ^ 1 << random.below(8) as u8 };
        }
        if endless(&data) { list.push(i); }
        if let Some(out) = &out { std::fs::write(format!("{out}/f{i:05}"), &data).unwrap(); }
    }
    println!("{list:?}");
}
