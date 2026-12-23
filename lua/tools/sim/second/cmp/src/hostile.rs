//! Robustness of my own: raw noise, damaged scripts, shapes of nesting the first tests lack, sizes that double
use ed_lua::sim::*;
use sb_lua::lua_lang::parse;
use std::sync::Arc;
use std::time::Instant;
struct S; impl LuaScene for S { fn distance(&self) -> f64 { 3.0 } fn target_angle_from_self(&self) -> f64 { 20.0 } fn self_angle_from_target(&self) -> f64 { 170.0 } }
struct R(u64);
impl R { fn n(&mut self, n: usize) -> usize { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; (self.0 >> 20) as usize % n } }
fn all(src: &str, lib: &str) -> (bool, bool) {
    let script = Arc::new(parse(src));
    let mut library = LuaLibrary::default(); library.add(&Arc::new(parse(lib)), true);
    let Ok(goal) = LuaBattleGoal::read(&script, None) else { return (false, false) };
    for t in goal.tables.iter().take(3) { let _ = LuaBattleGoal::read(&script, Some(t)); }
    for r in goal.rows.iter().take(1000) { goal.path(r); }
    let goal = Arc::new(goal); let mut cut = false;
    let mut s = LuaSituation::new(goal.clone(), Arc::new(library));
    for scene in [None, Some(&S as &dyn LuaScene)] {
        let w = LuaWorld { scene, npc: None }; s.live = scene.is_some();
        cut |= s.evaluate(&w).notes.iter().any(|n| n.message == LuaSimMessage::TooMuch);
        for a in goal.acts.keys().take(8) { s.plan_act(&w, *a, 2.0); }
        cut |= s.run_interrupt(&w, "Damaged", Some(5), 1.0).notes.iter().any(|n| n.message == LuaSimMessage::TooMuch);
        let mut sim = LuaSimulation::default(); sim.start(&mut s); sim.update(0.1, &mut s, &w, true, &mut || 0.3);
    }
    (true, cut)
}
fn timed(name: String, src: String, lib: String) {
    let len = src.len() + lib.len();
    let t = Instant::now();
    let r = std::thread::Builder::new().stack_size(256 * 1024).spawn(move || all(&src, &lib)).unwrap().join().unwrap();
    let ms = t.elapsed().as_secs_f64() * 1000.0;
    println!("{name}: {:.2} MB, goal {}, cut off {}, {ms:.0} ms", len as f64 / 1e6, r.0, r.1);
}
fn goal(before: &str, body: &str) -> String {
    format!("{before} RegisterTableGoal(GOAL_X_Battle, 'x') Goal.Activate = function (self, ai, goal) local w, f = {{}}, {{}} {body} f[1] = REGIST_FUNC(ai, goal, Act) Common_Battle_Activate(ai, goal, w, f, 5) end function Act(ai, goal) {body} end Goal.Interrupt = function (self, ai, goal) {body} return true end")
}
fn main() {
    let what = std::env::args().nth(1).unwrap();
    if what == "sizes" {
        for n in [20_000usize, 40_000, 80_000, 160_000] {
            timed(format!("weights x{n}"), goal("", &(0..n).map(|i| format!("w[{i}] = {} ", i % 90)).collect::<String>()), String::new());
            timed(format!("ifs with text x{n}"), goal("", &(0..n).map(|i| format!("if ai:GetHpRate({i}) < {i} then w[{}] = {i} end ", i % 9)).collect::<String>()), String::new());
            timed(format!("sub-goals x{n}"), goal("", &(0..n).map(|i| format!("goal:AddSubGoal(GOAL_COMMON_Attack, 1, {i}) ")).collect::<String>()), String::new());
            timed(format!("acts of one function x{n}"), goal("", &(0..n).map(|i| format!("f[{i}] = REGIST_FUNC(ai, goal, Act) ")).collect::<String>()), String::new());
            timed(format!("functions x{n}"), goal(&(0..n).map(|i| format!("function X{i}_Activate(ai, goal) end ")).collect::<String>(), "X1_Activate(ai, goal)"), String::new());
            timed(format!("odds chain x{}", n / 40), goal("", "").replace("local w, f = {}, {}", &format!("if roll <= a1 then {} end", (2..n / 40).map(|i| format!("elseif roll <= a1{} then goal:AddSubGoal(GOAL_COMMON_Wait, 1) ", (2..=i).map(|k| format!(" + a{k}")).collect::<String>())).collect::<String>())).replace("Common_Battle_Activate(ai, goal, w, f, 5)", ""), String::new());
            timed(format!("library helpers x{n}"), goal("", "if H5(ai) then w[1] = 5 end"), (0..n).map(|i| format!("function H{i}(ai) return H{}(ai) or ai:GetDist(TARGET_ENE_0) < {i} end C_{i} = {i} ", (i * 7) % n)).collect());
            timed(format!("strings x{n}"), goal("", &(0..n).map(|i| format!("ai:SetStringIndexedNumber(\"k{i}\", {i}) if ai:GetStringIndexedNumber(\"k{i}\") == {i} then w[1] = {i} end ")).collect::<String>()), String::new());
            timed(format!("tables x{n}"), goal(&format!("local T = {{{}}}", (0..n).map(|i| format!("a{i} = {i}, {{x = {i}}}, ")).collect::<String>()), &"if T[5].x == T.a5 then w[1] = 1 end ".repeat(n / 20)), String::new());
            timed(format!("comments x{n}"), goal("", &"-- x\n --[[ y ]] ".repeat(n)), String::new());
            timed(format!("sections x{n}"), "RegisterTableGoal(GOAL_X_Battle) Goal.Activate = function (self, ai, goal) helper(ai) end ".repeat(n), String::new());
            timed(format!("table functions x{n}"), format!("{} RegisterTableGoal(GOAL_X_Battle) Goal.Activate = function (self, ai, goal) {} end", (0..n).map(|i| format!("function T{i}(ai, goal) Common_Battle_Activate(ai, goal, w, f, 5) end ")).collect::<String>(), (0..n).map(|i| format!("T{i}(ai, goal) ")).collect::<String>()), String::new());
        }
        return;
    }
    // Noise: tokens in any order, cut and doubled scripts, bytes
    let seed: u64 = std::env::args().nth(2).unwrap().parse().unwrap();
    let count: usize = std::env::args().nth(3).unwrap().parse().unwrap();
    let base = goal("function H(ai, a) if a then return ai:GetDist(TARGET_ENE_0) end return H2(ai) end function H2(ai) return ai:GetMapHitRadius(TARGET_SELF) end", "if H(ai, 1) < 3 and ai:GetHpRate(TARGET_SELF) > 0.5 then w[1] = 5 elseif SetCoolTime(ai, goal, 3000, 5, 1, 1) then w[2] = {1, a = {2}} end goal:AddSubGoal(GOAL_COMMON_Attack, 1, 3000, TARGET_ENE_0) arr:Add(H(ai, 2)) ai:SetStringIndexedNumber('a', 2)");
    let words: Vec<&str> = "if then else elseif end function local return do while for in repeat until and or not nil true false ( ) { } [ ] , ; : . .. = == ~= < <= > >= + - * / ^ w f ai goal self Goal Goal.Activate RegisterTableGoal REGIST_FUNC Common_Battle_Activate GOAL_X_Battle Act H H2 1 3000 1e999 0.5 TARGET_ENE_0 TARGET_SELF AddSubGoal GetDist SetCoolTime \"s\" [[ ]] --[[ -- \n \u{3042} \u{0} \u{1f600} \u{feff} TacCtrlFuncArr EZOP_MakeActLotTable OpSetArr".split(' ').collect();
    let (mut goals, mut slow) = (0, 0.0f64);
    for i in 0..count {
        let mut r = R(seed * 1_000_003 + i as u64 + 1);
        let src = match r.n(4) {
            0 => (0..r.n(300)).map(|_| words[r.n(words.len())].to_owned() + " ").collect::<String>(),
            _ => {
                let mut c: Vec<char> = base.chars().collect();
                for _ in 0..1 + r.n(4) {
                    let a = r.n(c.len()); let b = (a + r.n(60)).min(c.len());
                    match r.n(5) {
                        0 => { c.drain(a..b); }
                        1 => { let part = c[a..b].to_vec(); let at = r.n(c.len()); c.splice(at..at, part); }
                        2 => { let w: Vec<char> = words[r.n(words.len())].chars().collect(); c.splice(a..a, w); }
                        3 => { c[a] = char::from(32 + r.n(95) as u8); }
                        _ => { let w: Vec<char> = words[r.n(words.len())].chars().collect(); c.splice(a..(a + 1).min(b.max(a)), w); }
                    }
                    if c.is_empty() { c.push('x'); }
                }
                c.into_iter().collect()
            }
        };
        let t = Instant::now(); goals += usize::from(all(&src, &base).0); slow = slow.max(t.elapsed().as_secs_f64());
    }
    println!("{count} damaged, {goals} with a goal, slowest {slow:.3} s, no panic");
}
