// why <pack>: how often each error and warning is in the C#'s results
use std::collections::BTreeMap;
fn main() {
    let mut n = BTreeMap::<String, usize>::new();
    for (_, o) in chk::pack(&std::env::args().nth(1).unwrap()) {
        let strip = |l: &str| l.chars().map(|c| if c.is_ascii_digit() { '#' } else { c }).collect::<String>().replace("##", "#").replace("##", "#");
        match o.kind {
            'E' => *n.entry(format!("E {}", strip(&o.text.replace('\n', " | ")).chars().take(170).collect::<String>())).or_default() += 1,
            'T' => {
                let w: std::collections::BTreeSet<_> = o.text.lines().filter(|l| l.contains("-- Warning")).map(|l| strip(l.trim()).chars().take(90).collect::<String>()).collect();
                w.into_iter().for_each(|w| *n.entry(w).or_default() += 1);
            }
            _ => {}
        }
    }
    let mut n: Vec<_> = n.into_iter().map(|(a, b)| (b, a)).collect();
    n.sort_by(|a, b| b.cmp(a));
    n.iter().take(40).for_each(|(n, t)| println!("{n:6} {t}"));
}
