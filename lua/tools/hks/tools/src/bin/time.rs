// time <file> [repeat]: how long a file takes to decompile
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let data = std::fs::read(&a[1]).unwrap();
    for _ in 0..a.get(2).map_or(3, |n| n.parse().unwrap()) {
        let t = std::time::Instant::now();
        let (kind, text, _) = tools::run(&data, false, 'T');
        println!("{kind} {} bytes in {:.1} ms", text.len(), t.elapsed().as_secs_f64() * 1000.0);
        if kind != 'T' { println!("{}", text.replace("\n", " | ")); }
    }
    let s = std::fs::read_to_string("/proc/self/status").unwrap();
    println!("{}", s.lines().find(|l| l.starts_with("VmHWM")).unwrap());
}
