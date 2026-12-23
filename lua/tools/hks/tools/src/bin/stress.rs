// stress <dir>: decompiles each file and prints the slowest and largest
fn main() {
    let dir = std::env::args().nth(1).unwrap();
    let mut times = Vec::new();
    for f in std::fs::read_dir(dir).unwrap() {
        let path = f.unwrap().path();
        let data = std::fs::read(&path).unwrap();
        let t = std::time::Instant::now();
        let (kind, text, _) = tools::run(&data, false, 'T');
        times.push((t.elapsed().as_secs_f64(), kind, text.len(), data.len(), path, text.lines().last().unwrap_or("").to_string()));
    }
    times.sort_by(|a, b| b.0.total_cmp(&a.0));
    for t in times.iter().take(5) {
        println!("{:.3} s {} {} bytes from {} {:?} {}", t.0, t.1, t.2, t.3, t.4, t.5.chars().take(90).collect::<String>());
    }
    let count = times.iter().filter(|t| t.1 == 'T').count();
    println!("{} files, {count} texts", times.len());
    let s = std::fs::read_to_string("/proc/self/status").unwrap();
    println!("{}", s.lines().find(|l| l.starts_with("VmHWM")).unwrap());
}
