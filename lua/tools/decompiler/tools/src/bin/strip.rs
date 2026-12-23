// strip <in dir> <out dir> [every nth]: removes the debug information
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let nth: usize = args.get(3).map_or(1, |n| n.parse().unwrap());
    std::fs::create_dir_all(&args[2]).unwrap();
    let mut files: Vec<_> = std::fs::read_dir(&args[1]).unwrap().map(|f| f.unwrap().path()).collect();
    files.sort();
    for f in files.iter().filter(|f| f.extension().is_some_and(|e| e == "luac")).step_by(nth) {
        let (header, mut p) = tools::bytecode::read(&std::fs::read(f).unwrap());
        tools::bytecode::strip(&mut p);
        let name = format!("s_{}", f.file_name().unwrap().to_str().unwrap());
        std::fs::write(std::path::Path::new(&args[2]).join(name), tools::bytecode::write(&header, &p)).unwrap();
    }
}
