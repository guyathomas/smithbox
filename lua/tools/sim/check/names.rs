use std::io::BufRead;
fn main() {
    let (mut n, mut bad, mut yes) = (0, 0, 0);
    for line in std::io::stdin().lock().lines() {
        let line = line.unwrap();
        let (c, expected) = line.split_once(' ').unwrap();
        let c = char::from_u32(u32::from_str_radix(c, 16).unwrap()).unwrap();
        let mut all = Vec::new();
        for before in ["", "A", "A_", "AB"] { for after in ["", "A", "_A", "a_B"] {
            all.push(if ed_lua::sim::looks_like_constant(&format!("{before}{c}{after}")) { "1" } else { "0" });
        } }
        n += all.len();
        yes += all.iter().filter(|a| **a == "1").count();
        if all.join(" ") != expected { bad += 1; if bad < 6 { println!("{line} : {}", all.join(" ")); } }
    }
    println!("{n} names, {yes} constants, {bad} characters differ");
}
