// ls <luac>: a listing of the bytecode; ls <luac> -t: the Rust's text; ls <luac> -i <pass>: its IR
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let data = std::fs::read(&a[1]).unwrap();
    match a.get(2).map(String::as_str) {
        Some("-t") => {
            let r = chk::rust(&data, false);
            println!("{} {}", r.kind, r.text);
        }
        Some("-i") => {
            let r = chk::rust(&data, true);
            for (p, i) in r.irs.iter().filter(|(p, _)| a.get(3).is_none_or(|x| x == p)) {
                println!("######## {p}\n{i}");
            }
            println!("{} {}", r.kind, r.text);
        }
        _ => print!("{}", chk::listing(&chk::parse(&data), 0)),
    }
}
