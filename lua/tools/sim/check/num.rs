use std::io::BufRead;
fn main() {
    let (mut n, mut bad) = (0, 0);
    for line in std::io::stdin().lock().lines() {
        let line = line.unwrap();
        let p: Vec<&str> = line.split(' ').collect();
        let v = f64::from_bits(u64::from_str_radix(p[0], 16).unwrap());
        n += 1;
        if ed_lua::sim::format_number(v) != p[1] || ed_lua::sim::format_input(v) != p[2] {
            bad += 1;
            if bad < 6 { println!("{line} : {} {}", ed_lua::sim::format_number(v), ed_lua::sim::format_input(v)); }
        }
    }
    println!("{n} numbers, {bad} differ");
}
