// split <file> <dir>: each function as a file of its own, without those in it if possible
use chk::*;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    std::fs::create_dir_all(&a[2]).unwrap();
    let mut f = parse(&std::fs::read(&a[1]).unwrap());
    if a.get(3).is_some() { f.strip() }
    let mut n = 0;
    let mut stack = vec![f];
    while let Some(f) = stack.pop() {
        std::fs::write(format!("{}/{n:03}", a[2]), emit(&f)).unwrap();
        println!("{n} {} instructions, {} functions", f.code.len(), f.children.len());
        n += 1;
        stack.extend(f.children.iter().cloned());
    }
}
