// cmp <dir> <pack> [-v]: the Rust's results for the files of a pack against the C#'s, text and the IR of each pass
use chk::{pack, rust, Outcome};
use std::collections::BTreeMap;
use std::sync::{mpsc, Arc, Mutex};

fn diff(a: &str, b: &str) -> String {
    let (x, y): (Vec<_>, Vec<_>) = (a.lines().collect(), b.lines().collect());
    let i = x.iter().zip(&y).position(|(p, q)| p != q).unwrap_or(x.len().min(y.len()));
    let show = |l: &[&str]| l.iter().skip(i.saturating_sub(3)).take(8).map(|s| format!("    {}\n", s.chars().take(300).collect::<String>())).collect::<String>();
    format!("  line {}\n   C#:\n{}   Rust:\n{}", i + 1, show(&x), show(&y))
}

fn check(name: &str, cs: &Outcome, dir: &str) -> (String, Option<String>, [usize; 4]) {
    let data = std::fs::read(format!("{dir}/{name}")).unwrap();
    let start = std::time::Instant::now();
    let rs = rust(&data, !cs.irs.is_empty());
    let ms = start.elapsed().as_millis() as usize;
    let mut problem = None;
    let mut dumps = 0;
    for (i, (pass, ir)) in cs.irs.iter().enumerate() {
        match rs.irs.get(i) {
            Some((p, r)) if p == pass && r == ir => dumps += 1,
            Some((p, r)) => problem = Some(format!("IR of {pass} ({p})\n{}", diff(ir, r))),
            None => problem = Some(format!("no IR of {pass}")),
        }
        if problem.is_some() {
            break;
        }
    }
    if problem.is_none() && rs.irs.len() != cs.irs.len() && !matches!(cs.kind, 'H' | 'C' | 'X') {
        problem = Some(format!("{} IRs instead of {}", rs.irs.len(), cs.irs.len()));
    }
    let class = match (cs.kind, rs.kind) {
        ('R', 'R') | ('V', 'V') => format!("{} same", cs.kind),
        // The printer's exceptions
        (a, b) if a == b && cs.text == rs.text => format!("{a} same"),
        ('H' | 'C', b) if b != 'T' => format!("C# {} / Rust {b}: {}", cs.kind, rs.text.lines().last().unwrap_or("")),
        (a, b) => {
            problem.get_or_insert(diff(&cs.text, &rs.text));
            format!("DIFFERENT {a}{b}")
        }
    };
    let class = if problem.is_some() && !class.starts_with("DIFF") { format!("IR DIFFERENT, {class}") } else { class };
    // Functions printed with and without warnings
    let warnings = cs.text.matches("-- Warning").count().min(1);
    (class, problem, [ms, dumps, (cs.kind == 'T' && warnings == 0) as usize, (cs.kind == 'T') as usize])
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let verbose = args.iter().any(|a| a == "-v");
    let (tx, rx) = mpsc::sync_channel::<(String, Outcome)>(16);
    let rx = Arc::new(Mutex::new(rx));
    let total = Mutex::new((BTreeMap::<String, usize>::new(), [0; 4], (0, String::new()), 0));
    std::thread::scope(|s| {
        for _ in 0..3 {
            let rx = rx.clone();
            let (total, args) = (&total, &args);
            s.spawn(move || loop {
                let Ok((name, cs)) = rx.lock().unwrap().recv() else { return };
                let (class, problem, numbers) = check(&name, &cs, &args[1]);
                let mut t = total.lock().unwrap();
                if let Some(p) = problem {
                    t.3 += 1;
                    if verbose || t.3 <= 5 {
                        println!("=== {name}: {class}\n{p}");
                    }
                }
                *t.0.entry(class).or_default() += 1;
                if numbers[0] > t.2 .0 {
                    t.2 = (numbers[0], name);
                }
                (0..4).for_each(|i| t.1[i] += numbers[i]);
            });
        }
        pack(&args[2]).for_each(|e| tx.send(e).unwrap());
        drop(tx);
    });
    let t = total.into_inner().unwrap();
    for (class, n) in t.0 {
        println!("{n:7} {class}");
    }
    println!("{} IR dumps equal, {} of {} texts without a warning, slowest {} ms {}", t.1[1], t.1[2], t.1[3], t.2 .0, t.2 .1);
}
