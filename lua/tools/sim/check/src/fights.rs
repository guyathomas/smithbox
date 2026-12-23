#[path = "/home/user/wt/lua-sim/tauri/crates/ed-lua/tests/sim/describe.rs"]
#[allow(dead_code)]
mod describe;
#[path = "/home/user/wt/lua-sim/tauri/crates/ed-lua/tests/sim/fight.rs"]
mod fight;
use serde_json::Value;
use std::io::BufRead;

fn main() {
    let library: Value = serde_json::from_slice(&std::fs::read("/home/user/lua-ref/sim/library.json").unwrap()).unwrap();
    let strings = |v: &Value| -> Vec<String> { v.as_array().unwrap().iter().map(|s| s.as_str().unwrap().into()).collect() };
    let library = describe::library(&strings(&library));
    let (mut fights, mut frames, mut different, mut acts, mut fired) = (0, 0, 0, 0, 0);
    for line in std::io::stdin().lock().lines() {
        let case: Value = serde_json::from_str(&line.unwrap()).unwrap();
        let expected = strings(&case["Frames"]);
        let set: Vec<f64> = case["Set"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
        assert_eq!(case["Stopped"], true);
        fights += 1;
        frames += expected.len();
        acts += expected.iter().filter(|f| f.starts_with("update") && f.contains("rolls") && f.contains(" status - clip 3")).count();
        fired += expected.iter().filter(|f| f.starts_with("fire ") || f.contains("effect")).count();
        let found = fight::differences(case["Source"].as_str().unwrap(), &library, case["Npc"].as_i64().unwrap() as i32, &set, &expected);
        if !found.is_empty() {
            different += 1;
            if different < 5 {
                println!("=== {} {}", case["Name"], found.len());
                for (e, a) in found.iter().take(2) { println!("  C#:   {e}\n  Rust: {a}"); }
            }
        }
    }
    println!("{fights} fights, {frames} frames, {acts} acts that start with a clip, {fired} interrupts; {different} differ");
}
