// strip_some <dir> <n>: removes the debug information from every n-th file
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut files: Vec<_> = std::fs::read_dir(&a[1]).unwrap().map(|f| f.unwrap().path()).collect();
    files.sort();
    for f in files.iter().step_by(a[2].parse().unwrap()) {
        let mut p = chk::parse(&std::fs::read(f).unwrap());
        p.strip();
        std::fs::write(f, chk::emit(&p)).unwrap();
    }
}
