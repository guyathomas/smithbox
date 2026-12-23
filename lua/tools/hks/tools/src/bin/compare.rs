// compare <dir> <pack> [-v]: decompiles the files of a pack and compares with the C#'s results
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::Instant;

fn first_difference(a: &str, b: &str) -> String {
    let (la, lb): (Vec<_>, Vec<_>) = (a.split('\n').collect(), b.split('\n').collect());
    let i = (0..la.len().min(lb.len())).find(|&i| la[i] != lb[i]).unwrap_or(la.len().min(lb.len()));
    let part = |l: &[&str]| l[i.saturating_sub(2).min(l.len())..(i + 4).min(l.len())].join("\n");
    format!("line {}\n--- C#\n{}\n--- Rust\n{}", i + 1, part(&la), part(&lb))
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let entries = tools::read_pack(Path::new(&args[2]));
    let verbose = args.iter().any(|a| a == "-v");
    let next = AtomicUsize::new(0);
    let counts: Mutex<BTreeMap<String, usize>> = Mutex::new(BTreeMap::new());
    let slowest = Mutex::new((0.0, String::new()));
    let shown = AtomicUsize::new(0);
    std::thread::scope(|s| {
        for _ in 0..3 {
            s.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                let Some(e) = entries.get(i) else { break };
                let data = std::fs::read(Path::new(&args[1]).join(&e.name)).unwrap();
                let start = Instant::now();
                let (kind, text, irs) = tools::run(&data, !e.irs.is_empty(), e.kind);
                let time = start.elapsed().as_secs_f64();
                {
                    let mut slowest = slowest.lock().unwrap();
                    if time > slowest.0 {
                        *slowest = (time, e.name.clone());
                    }
                }
                let mut problem = None;
                for (n, (pass, ir)) in e.irs.iter().enumerate() {
                    match irs.get(n) {
                        Some((p, i)) if p == pass && i == ir => {}
                        Some((p, i)) => {
                            problem = Some(format!("IR after {pass} ({p}): {}", first_difference(ir, i)));
                            break;
                        }
                        None => {
                            problem = Some(format!("no IR after {pass}: {text}"));
                            break;
                        }
                    }
                }
                let class = if e.kind == kind && (kind == 'R' || e.text == text) {
                    format!("{kind} equal")
                } else if matches!(e.kind, 'H' | 'C') && kind != 'T' {
                    format!("{} in C#, {kind} in Rust: {}", e.kind, text.lines().last().unwrap_or(""))
                } else {
                    let line = |t: &str| t.lines().nth(1).unwrap_or(t).to_string();
                    let (a, b) = if kind == 'E' { (line(&e.text), line(&text)) } else { Default::default() };
                    problem = problem.or_else(|| Some(first_difference(&e.text, &text)));
                    format!("DIFFERENT {} {kind} {a} {b}", e.kind)
                };
                if problem.is_some() && class.ends_with("equal") {
                    *counts.lock().unwrap().entry("IR DIFFERENT".into()).or_default() += 1;
                }
                if let Some(p) = problem {
                    if verbose || shown.fetch_add(1, Ordering::Relaxed) < 10 {
                        println!("=== {} {class}\n{p}", e.name);
                    }
                }
                *counts.lock().unwrap().entry(class).or_default() += 1;
            });
        }
    });
    for (class, n) in counts.into_inner().unwrap() {
        println!("{n:7} {class}");
    }
    println!("slowest: {:?}", slowest.into_inner().unwrap());
}
