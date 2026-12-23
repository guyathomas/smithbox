use ed_lua::sim::*;
use sb_lua::lua_lang::{parse, ExprId, LuaNode};
use std::io::BufRead;
use std::sync::Arc;

const POOL: [f64; 28] = [0., 1., 2., 3., 5., 14., 30., 45., 90., 100., 180., 270., 359.5, -1., -45., -180., 540., 720.25, 3000., 0.1, 1e-9, 1e300, f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -0.0, 7.5, 3.];
struct Teller { o: Vec<String>, state: u64 }
struct Scene(f64, f64, f64);
impl LuaScene for Scene {
    fn distance(&self) -> f64 { self.0 }
    fn target_angle_from_self(&self) -> f64 { self.1 }
    fn self_angle_from_target(&self) -> f64 { self.2 }
}
struct Npc(i32, f64);
impl LuaNpcState for Npc {
    fn map_hit_radius(&self) -> Option<f64> { (self.0 & 1 != 0).then_some(self.1) }
    fn has_sp_effect(&self, id: i32) -> bool { (id ^ self.0) & 3 == 0 }
    fn think_param(&self, f: &str) -> Option<f64> { (!f.is_empty() && self.0 & 2 != 0).then(|| f.encode_utf16().count() as f64 + self.1) }
    fn target_has_sp_effect(&self, id: i32) -> bool { (id ^ self.0) & 5 == 0 }
    fn is_target_guarding(&self) -> Option<bool> { (self.0 & 4 != 0).then_some(self.0 & 8 != 0) }
    fn team_role(&self) -> Option<f64> { (self.0 & 16 != 0).then_some(f64::from((self.0 & 3) - 1)) }
}
fn n(d: impl Into<Option<f64>>) -> String {
    match d.into() { None => "-".into(), Some(v) if v.is_nan() => "nan".into(), Some(v) => format!("{:x}", v.to_bits()) }
}
fn b(v: bool) -> &'static str { if v { "1" } else { "0" } }
fn lit(l: &Option<LuaLiteral>) -> String { l.as_ref().map_or("-".into(), |v| format!("{}.{}.{}.{}.{}", v.first, v.last, v.line, n(v.value), v.text())) }
fn j<T>(s: impl IntoIterator<Item = T>, f: impl FnMut(T) -> String) -> String { s.into_iter().map(f).collect::<Vec<_>>().join(",") }
fn node(x: &impl LuaNode) -> String { format!("{}.{}", x.first(), x.last()) }
fn or<T: ToString>(o: &Option<T>) -> String { o.as_ref().map_or("-".into(), T::to_string) }
fn input(i: &LuaSituationInput) -> String {
    format!("{} {} {} {} {}", i.kind as i32, n(i.number), b(i.boolean), if i.kind == LuaInputKind::Choice { i.choice.as_deref().unwrap_or("") } else { "" }, b(i.from_npc))
}
fn notes(x: &[LuaNote]) -> String { j(x, |x| format!("{}:{}", x.line, x.message)) }
fn res(r: &LuaSituationResult) -> String {
    let mut l: Vec<_> = r.assigned_literals.iter().collect(); l.sort();
    format!("{} pc {} lit {} last {} {}", j(&r.weights, |(k, w)| format!("{k}={}", n(*w))), j(r.percentages().values(), |w| n(*w)), j(l, |x| x.to_string()), r.last_weight_line, notes(&r.notes))
}
fn steps(s: &[LuaActStep]) -> String {
    j(s, |x| format!("{} {} {} {} {} {} {}{} {}", x.kind as i32, x.goal, x.line, n(x.life), x.animation, n(x.distance), b(x.walk), b(x.right), n(x.angle)))
}
fn ans(a: Option<LuaAnswer>) -> String { match a { None => "-".into(), Some(LuaAnswer::Bool(v)) => b(v).into(), Some(LuaAnswer::Number(v)) => n(v) } }

impl Teller {
    fn roll(&mut self, n: usize) -> usize {
        self.state = self.state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((self.state >> 33) % n as u64) as usize
    }
    fn any(&mut self) -> f64 { POOL[self.roll(28)] }
    fn tell(&mut self, src: &str, libs: &[String]) {
        let mut library = LuaLibrary::default();
        for l in libs { library.add(&Arc::new(parse(l.as_str())), true); }
        let script = Arc::new(parse(src));
        let mut goal = match LuaBattleGoal::read(&script, None) { Ok(g) => g, Err(w) => return self.o.push(format!("no {}", w.key())) };
        if goal.tables.len() > 1 && self.roll(2) == 0 {
            let t = goal.tables[self.roll(goal.tables.len())].clone();
            goal = match LuaBattleGoal::read(&script, Some(&t)) { Ok(g) => g, Err(w) => return self.o.push(format!("not {}", w.key())) };
        }
        let goal = Arc::new(goal);
        let tree = script.tree.as_ref().unwrap();
        let s = |e: Option<ExprId>| e.map_or("-".into(), |e| node(&tree[e]));
        self.o.push(format!("{} {} {} {} {} {} {} {} {} {} {} {} {}", or(&goal.goal_name), goal.table, goal.kind as i32, or(&goal.weight_table), or(&goal.function_table), s(Some(goal.activate)), goal.activate_line, s(goal.interrupt), goal.interrupt_line, or(&goal.after_function), s(goal.after_function_node), goal.after_function_line, j(&goal.tables, |t| t.clone())));
        let mut names: Vec<String> = goal.functions.keys().cloned().collect();
        names.sort_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
        let mut odds: Vec<_> = goal.odds_terms.iter().collect(); odds.sort_by(|a, b| a.0.encode_utf16().cmp(b.0.encode_utf16()));
        self.o.push(format!("fn {} obs {} int {} {} use {} odds {} {}", j(&names, |f| format!("{f}{}", s(Some(goal.functions[f])))), j(&goal.observed_sp_effects, |x| format!("{}.{}.{}", x.target, x.id, x.line)), j(&goal.interrupt_types, |x| format!("{}.{}", x.0, x.1)), j(&goal.interrupt_sp_effects, |x| format!("{}.{}", x.0, x.1)), j(&goal.sp_effects, |x| format!("{}.{}.{}", x.id, x.method, x.line)), goal.odds_chain.map_or("-".into(), |c| node(&tree[c])), j(odds, |t| format!("{}={}", t.0, t.1))));
        for a in goal.acts.values() {
            self.o.push(format!("act {} {} {} {} {} {} {} cd {} an {} sub {}", a.id, or(&a.function), a.register_line, a.function_line, s(a.function_node), or(&a.odds_clause), s(a.odds_term),
                j(&a.cooldowns, |c| format!("{} {} {}", lit(&c.animation), lit(&c.seconds), c.line)),
                j(a.animation_candidates(), |c| format!("{}:{}", c.0, c.1.map_or("SetCoolTime", |g| goal.text(g)))),
                j(a.sub_goals.iter(), |g| format!("{} {} {}", goal.text(g.goal), g.line, j(&g.arguments, |x| format!("{}={}", goal.text(x.source), lit(&x.literal)))))));
        }
        for r in &goal.rows { self.o.push(format!("row {} {} {}", r.line, j(goal.path(r), |p| p), j(&r.weights, |(k, w)| format!("{k}={}", lit(&Some(*w)))))); }
        if !goal.rows.is_empty() {
            let row = self.roll(goal.rows.len());
            let w: Vec<_> = goal.rows[row].weights.values().copied().collect();
            let w = w[self.roll(w.len())];
            let v = self.any();
            let text = goal.replace_literal(&w, v);
            let mut h = 14695981039346656037u64; let mut len = 0;
            for c in text.encode_utf16() { h = (h ^ u64::from(c)).wrapping_mul(1099511628211); len += 1; }
            self.o.push(format!("new {len} {h:x}"));
        }
        let mut sit = LuaSituation::new(goal.clone(), Arc::new(library));
        let inputs = |sit: &LuaSituation| format!("inputs {} {}", sit.indexed_set_by_script(), j(sit.inputs(), |i| {
            let label = match &i.label { LuaInputLabel::Text(t) => t.clone(), LuaInputLabel::Message(m) => m.to_string() };
            format!("{} {}|{}|{}|{}|{}|{} {} {} {} {} {} {}", input(i), i.key, label, goal.text(i.detail), i.line, j(&i.choices, |c| c.clone()), s(i.scene_query), s(i.npc_query), or(&i.cooldown_act), or(&i.cooldown_animation), n(i.cooldown_seconds), or(&i.indexed_key), b(i.is_live()))
        }));
        self.o.push(inputs(&sit));
        let mut npc: Option<Npc> = None; let mut scene: Option<Scene> = None;
        for _ in 0..24 {
            let count = sit.inputs().len();
            let at = if count > 0 { Some(self.roll(count)) } else { None };
            let world = LuaWorld { scene: scene.as_ref().map(|s| s as _), npc: npc.as_ref().map(|s| s as _) };
            match self.roll(14) {
                0 | 1 => if let Some(at) = at { let v = self.any(); let y = self.roll(2) == 0; let i = &mut sit.inputs_mut()[at]; i.number = v; i.boolean = y; },
                2 => if let Some(at) = at { if sit.inputs()[at].kind == LuaInputKind::Choice { let c = self.roll(sit.inputs()[at].choices.len() + 1); let i = &mut sit.inputs_mut()[at]; i.choice = i.choices.get_index(c).cloned(); } },
                3 | 4 => scene = if self.roll(4) == 0 { None } else { Some(Scene(self.any(), self.any(), self.any())) },
                5 => npc = if self.roll(3) == 0 { None } else { Some(Npc(self.roll(32) as i32, self.any())) },
                6 => sit.live = !sit.live,
                7 | 8 => { let r = sit.evaluate(&world); self.o.push(format!("eval {}", res(&r))); if self.roll(3) == 0 { self.o.push(format!("told {}", j(sit.inputs(), input))); } }
                9 => { let d = self.any(); for a in goal.acts.values() { let p = sit.plan_act(&world, a.id, d); self.o.push(format!("plan {} {} {}", a.id, n(d), steps(&p))); } let p = sit.plan_function(&world, goal.after_function_node, d, None); self.o.push(format!("after {}", steps(&p))); }
                10 => if !names.is_empty() { let f = names[self.roll(names.len())].clone(); let d = self.any(); let p = sit.plan_function(&world, Some(goal.functions[&f]), d, None); self.o.push(format!("run {f} {}", steps(&p))); },
                11 | 12 => {
                    let t = ["Damaged", "Shoot", "ActivateSpecialEffect", ""][self.roll(4)]; let id = [None, Some(5), Some(14)][self.roll(3)];
                    let d = self.any(); let r = sit.run_interrupt(&world, t, id, d);
                    self.o.push(format!("int {} {} {}{}{} {} calls {} {}", r.kind, or(&r.sp_effect), b(r.handled), b(r.clears_sub_goals), b(r.replans), steps(&r.steps), j(&r.calls, |c| format!("{}:{}", c.0, c.1)), notes(&r.notes)));
                }
                _ => if let Some(at) = at { let (key, q, m) = { let i = &sit.inputs()[at]; (i.key.clone(), i.scene_query, i.npc_query) };
                    if let Some(q) = q { let a = sit.scene_value(&world, q); self.o.push(format!("scene {key} {}", ans(a))); }
                    if let Some(q) = m { let a = sit.npc_value(&world, q); self.o.push(format!("npc {key} {}", ans(a))); } },
            }
        }
        self.o.push(inputs(&sit));
        let world = LuaWorld { scene: scene.as_ref().map(|s| s as _), npc: npc.as_ref().map(|s| s as _) };
        let r = sit.evaluate(&world); self.o.push(format!("end {}", res(&r)));
    }
}
fn main() {
    let shown: usize = std::env::args().nth(1).map_or(5, |n| n.parse().unwrap());
    let (mut cases, mut goals, mut lines, mut throws, mut different, mut slowest) = (0, 0, 0, 0, 0, 0.0f64);
    let mut kinds = std::collections::BTreeMap::<String, usize>::new();
    for line in std::io::stdin().lock().lines() {
        let c: serde_json::Value = serde_json::from_str(&line.unwrap()).unwrap();
        let expected: Vec<&str> = c["Out"].as_str().unwrap().split('\u{1}').collect();
        let libs: Vec<String> = c["Libs"].as_array().unwrap().iter().map(|l| l.as_str().unwrap().into()).collect();
        let started = std::time::Instant::now();
        let mut t = Teller { o: Vec::new(), state: c["Id"].as_u64().unwrap() };
        t.tell(c["Source"].as_str().unwrap(), &libs);
        slowest = slowest.max(started.elapsed().as_secs_f64());
        cases += 1; goals += usize::from(expected.len() > 1); lines += expected.len();
        for l in &expected { *kinds.entry(l.split([' ']).next().unwrap().chars().take(8).collect()).or_default() += 1; }
        let threw = expected.last().unwrap().starts_with("!throws");
        throws += usize::from(threw);
        let count = if threw { expected.len() - 1 } else { expected.len().max(t.o.len()) };
        let bad = (0..count).find(|&i| expected.get(i).copied() != t.o.get(i).map(String::as_str));
        if let Some(i) = bad {
            different += 1;
            if different <= shown {
                let (e, a) = (expected.get(i).copied().unwrap_or("(none)"), t.o.get(i).map_or("(none)", String::as_str));
                let at = e.chars().zip(a.chars()).take_while(|(a, b)| a == b).count().saturating_sub(60);
                let cut = |s: &str| s.chars().skip(at).take(260).collect::<String>();
                println!("=== {} line {i} {}\n  C#:   {:?}\n  Rust: {:?}", c["Id"], e.chars().take(12).collect::<String>(), cut(e), cut(a));
                std::fs::write(format!("/home/user/lua-ref/sim/second/diff{different}.lua"), c["Source"].as_str().unwrap()).unwrap();
            }
        }
    }
    println!("{cases} scripts, {goals} with a goal, {lines} lines, {throws} throw in C#; {different} differ; slowest here {slowest:.3} s");
    println!("{:?}", kinds.into_iter().filter(|k| k.1 > 20).collect::<Vec<_>>());
}
