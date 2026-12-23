// smallest <pack> <lua dir> <text> [count] [skip]: the shortest sources whose result has a text
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut found = Vec::new();
    for e in tools::read_pack(a[1].as_ref()) {
        if e.kind.to_string() == a[3] || e.text.contains(&a[3]) {
            let source = e.name.trim_start_matches("s_").trim_end_matches(".hks").to_string() + ".lua"; let source = source.to_string();
            if let Ok(s) = std::fs::read(format!("{}/{source}", a[2])) {
                found.push((s.len(), e.name, String::from_utf8_lossy(&s).into_owned(), e.text));
            }
        }
    }
    found.sort();
    let n = a.get(4).map_or(3, |n| n.parse().unwrap());
    let skip = a.get(5).map_or(0, |n| n.parse().unwrap());
    for f in found.iter().skip(skip).take(n) {
        println!("=== {} {}\n{}--- {}\n", f.1, f.0, f.2, f.3);
    }
}
