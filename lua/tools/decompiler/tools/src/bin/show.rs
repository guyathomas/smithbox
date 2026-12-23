// show <pack> [name]: the kinds and errors of a pack, or the text of one entry; --ir <pass> its IR
use std::collections::BTreeMap;
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let entries = tools::read_pack(args[1].as_ref());
    if let Some(name) = args.get(2) {
        for e in entries.iter().filter(|e| e.name.starts_with(name.as_str())) {
            println!("{} {}\n{}", e.name, e.kind, e.text);
            if let Some(pass) = args.get(4) {
                for (p, ir) in &e.irs {
                    if p.starts_with(pass.as_str()) {
                        println!("== {p}\n{ir}");
                    }
                }
            }
        }
        return;
    }
    let mut counts: BTreeMap<String, (usize, String)> = BTreeMap::new();
    let mut irs = 0;
    for e in &entries {
        irs += e.irs.len();
        let key = if e.kind == 'E' {
            let l: Vec<_> = e.text.lines().collect();
            let digits = |s: &str| s.chars().map(|c| if c.is_ascii_digit() { '#' } else { c }).collect::<String>();
            format!("E {} | {}", l.get(1).unwrap_or(&""), digits(l.last().unwrap_or(&"")))
        } else {
            let incomplete = e.kind == 'T' && sb_lua::luadec_passes::is_incomplete(&e.text);
            format!("{}{}", e.kind, if incomplete { " incomplete" } else { "" })
        };
        let c = counts.entry(key).or_insert((0, e.name.clone()));
        c.0 += 1;
    }
    let mut counts: Vec<_> = counts.into_iter().collect();
    counts.sort_by_key(|c| std::cmp::Reverse(c.1 .0));
    for (k, (n, name)) in counts {
        println!("{n:7} {k}   ({name})");
    }
    println!("{} entries, {irs} IR dumps", entries.len());
}
