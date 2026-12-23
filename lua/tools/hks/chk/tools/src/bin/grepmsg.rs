// grepmsg <dir> <text>: files whose result has a text in its error message
fn main() {
    let a: Vec<String> = std::env::args().collect();
    for f in std::fs::read_dir(&a[1]).unwrap() {
        let f = f.unwrap();
        let (k, t, _) = tools::run(&std::fs::read(f.path()).unwrap(), false, 'T');
        if k != 'T' && t.contains(&a[2]) { println!("{} {} {}", f.file_name().to_string_lossy(), f.metadata().unwrap().len(), t.replace('\n', " | ")); }
    }
}
