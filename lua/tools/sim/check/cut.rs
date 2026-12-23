use ed_lua::sim::*;
use sb_lua::lua_lang::parse;
use std::{sync::Arc, time::Instant};
fn time(name: &str, src: String, lib: String) {
    let script = Arc::new(parse(src.as_str()));
    let mut l = LuaLibrary::default();
    l.add(&Arc::new(parse(lib.as_str())), true);
    let t = Instant::now();
    let goal = Arc::new(LuaBattleGoal::read(&script, None).unwrap());
    let read = t.elapsed();
    let t = Instant::now();
    let mut s = LuaSituation::new(goal, Arc::new(l));
    let new = t.elapsed();
    let world = LuaWorld { scene: None, npc: None };
    let t = Instant::now(); s.evaluate(&world); let e = t.elapsed();
    let t = Instant::now(); let n = s.plan_act(&world, 1, 4.0).len(); let p = t.elapsed();
    let t = Instant::now(); let i = s.run_interrupt(&world, "Damaged", None, 4.0).steps.len(); let r = t.elapsed();
    println!("{name}: {} KB, read {read:?} new {new:?} evaluate {e:?} plan {p:?} ({n}) interrupt {r:?} ({i})", src.len() / 1000);
}
fn goal(before: &str, body: &str) -> String {
    format!("{before}\nGoal.Activate = function (self, ai, goal)\nlocal w = {{}} local acts = {{}}\nw[1] = 1 {body}\nacts[1] = REGIST_FUNC(ai, goal, Act01)\nCommon_Battle_Activate(ai, goal, w, acts, 1, 2)\nend\nfunction Act01(ai, goal)\n{body}\nend\nGoal.Interrupt = function (self, ai, goal)\n{body}\nreturn true\nend")
}
fn main() {
    let mut fan = String::new();
    for l in 0..6 { fan += &format!("function F{l}(ai, goal) {} end\n", format!("F{}(ai, goal) ", l + 1).repeat(200)); }
    time("fan out", goal(&(fan + "function F6(ai, goal) goal:AddSubGoal(GOAL_COMMON_Wait, 1) end"), "F2(ai, goal)"), String::new());
    let mut fan = String::new();
    for l in 0..4 { fan += &format!("function F{l}(ai, goal) {} end\n", format!("F{}(ai, goal) ", l + 1).repeat(200)); }
    time("fan out 4", goal(&(fan + "function F4(ai, goal) goal:AddSubGoal(GOAL_COMMON_Wait, 1) end"), "F0(ai, goal)"), String::new());
    let mut lib = String::from("function H0(ai, d) return ai:GetHpRate(TARGET_SELF) < d end\n");
    for l in 1..=4 { let c = vec![format!("H{}(ai, d)", l - 1); 40].join(" or "); lib += &format!("function H{l}(ai, d) return {c} end\n"); }
    time("helpers", goal("", "if H3(ai, 1) then w[1] = 1 end"), lib);
    time("statements", goal("", &"local x = 1 ".repeat(1_000_000)), String::new());
    time("ifs", goal("", &"if ai:HasSpecialEffectId(TARGET_SELF, 5) then w[1] = 2 end ".repeat(100_000)), String::new());
    time("tables", goal("", &("local t = {} ".to_owned() + &"t = {t, t} ".repeat(300_000))), String::new());
    let long = "1 + ".repeat(50_000) + "1";
    time("long texts", goal("", &format!("if ai:IsInsideTarget(TARGET_ENE_0, AI_DIR_TYPE_F, {long}) then w[1] = 1 end ").repeat(20)), String::new());
    let nested = "if dist < 1 then w[1] = 1 ".repeat(150) + &"end ".repeat(150);
    time("nested", goal("", &nested.repeat(300)), String::new());
    let locals: String = (0..20000).map(|n| format!("local a{} = a{n} + ai:GetHpRate({n}) ", n + 1)).collect();
    time("locals", goal("", &format!("local a0 = 0 {locals} if a20000 > 1 then w[1] = 1 end")), String::new());
}
