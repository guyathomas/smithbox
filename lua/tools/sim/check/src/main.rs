#[path = "/home/user/wt/lua-sim/tauri/crates/ed-lua/tests/sim/describe.rs"]
#[allow(dead_code)]
mod describe;
use serde_json::Value;
use std::io::BufRead;

fn main() {
    let shown: usize = std::env::args().nth(1).map_or(5, |n| n.parse().unwrap());
    let (mut cases, mut different, mut lines, mut throws, mut goals, mut slowest) = (0, 0, 0, 0, 0, 0.0f64);
    let mut kinds = std::collections::BTreeMap::<String, usize>::new();
    for line in std::io::stdin().lock().lines() {
        let case: Value = serde_json::from_str(&line.unwrap()).unwrap();
        let strings = |v: &Value| -> Vec<String> { v.as_array().unwrap().iter().map(|s| s.as_str().unwrap().into()).collect() };
        let expected = strings(&case["Expected"]);
        let started = std::time::Instant::now();
        let source = case["Source"].as_str().unwrap();
        let actual = describe::describe(source, &strings(&case["Libraries"]), case["Seed"].as_u64().unwrap() as u32);
        slowest = slowest.max(started.elapsed().as_secs_f64());
        cases += 1;
        lines += expected.len();
        throws += usize::from(expected.last().is_some_and(|l| l == "throws"));
        goals += usize::from(expected.len() > 1);
        for line in &expected { *kinds.entry(line.trim_start().split([' ', ':']).next().unwrap_or("").into()).or_default() += 1; }
        let found = describe::differences(&expected, &actual);
        if !found.is_empty() {
            different += 1;
            if different <= shown {
                println!("=== {}", case["Name"]);
                for (e, a) in found.iter().take(3) { println!("  C#:   {e}\n  Rust: {a}"); }
                std::fs::write(format!("/home/user/lua-ref/sim/diff{different}.lua"), source).unwrap();
            }
        }
    }
    println!("{cases} scripts, {goals} with a goal, {lines} lines, {throws} end with an exception in C#; {different} differ; slowest here {slowest:.3} s");
    println!("{kinds:?}");
}
