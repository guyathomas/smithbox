//! Pieces of the packages on top of lua_lang, written on its public items only, to see what is missing.
use sb_lua::lua_lang::*;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

fn shared<T: Send + Sync + 'static>() {}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Literal { first: usize, last: usize, value: f64, line: usize }

/// A function of any script: LuaDefinitionIndex.Functions, LuaBattleGoal.Functions
#[derive(Clone)]
struct Function { script: Arc<LuaParseResult>, id: ExprId }

fn literal(p: &LuaParseResult, t: &LuaTree, e: ExprId) -> Option<Literal> {
    t.as_number(e).map(|value| Literal { first: t[e].first, last: t[e].last, value, line: p.line_of(&t[e]) })
}
fn all_calls(t: &LuaTree, b: BlockId) -> impl Iterator<Item = (ExprId, &LuaCall)> {
    t.all_statements(b).flat_map(|s| t.calls(s)).filter_map(|c| Some((c, t.call(c)?)))
}
// LuaBattleGoal.PickerCall
fn picker_call(t: &LuaTree, f: ExprId) -> Option<&LuaCall> {
    let body = t.function(f)?.body;
    all_calls(t, body).map(|c| c.1).find(|c| {
        t.name(c.callee).is_some_and(|n| n.starts_with("Common_Battle_Activate") || n.starts_with("Common_Kengeki_Activate")) && matches!(c.arguments.len(), 5 | 6)
    })
}
// LuaBattleGoal.ActTables: a global, or self.X / Goal.X
fn called_name(t: &LuaTree, c: &LuaCall, self_name: Option<&str>) -> Option<String> {
    if c.method.is_some() { return None; }
    match &t[c.callee].kind {
        LuaExprKind::Name(n) => Some(n.clone()),
        LuaExprKind::Field { object, name } => t.name(*object).filter(|&o| Some(o) == self_name || o == "Goal").map(|_| format!("Goal.{name}")),
        _ => None,
    }
}
// LuaBattleGoal.FindOddsChain
fn find_odds_chain(t: &LuaTree, b: BlockId) -> Option<(StatId, Vec<ExprId>)> {
    fn summands(t: &LuaTree, mut e: ExprId) -> Vec<ExprId> {
        let mut out = Vec::new();
        while let LuaExprKind::Binary { operator: "+", left, right } = t[e].kind { out.push(right); e = left; }
        out.push(if let LuaExprKind::Paren(inner) = t[e].kind { inner } else { e });
        out.reverse();
        out
    }
    let same = |a: ExprId, b: ExprId| match (t.name(a), t.name(b)) { (Some(a), Some(b)) => a == b, _ => t.as_number(a).is_some() && t.as_number(a) == t.as_number(b) };
    't: for s in t.all_statements(b) {
        let LuaStatKind::If { clauses, .. } = &t[s].kind else { continue };
        if clauses.len() < 2 { continue }
        let (mut roll, mut terms) = (None, Vec::new());
        for c in clauses {
            let LuaExprKind::Binary { operator: "<=" | "<", left, right } = t[c.condition].kind else { continue 't };
            let Some(r) = t.name(left) else { continue 't };
            if roll.is_some_and(|x| x != r) { continue 't }
            roll = Some(r);
            let sum = summands(t, right);
            if sum.len() != terms.len() + 1 || !sum.iter().zip(&terms).all(|(&a, &b)| same(a, b)) { continue 't }
            terms.push(sum[sum.len() - 1]);
        }
        return Some((s, terms));
    }
    None
}
// LuaBattleGoal.ReadSubGoals, on a function's body or a clause's
fn sub_goals(p: &LuaParseResult, t: &LuaTree, body: BlockId) -> Vec<(String, usize, Vec<(String, Option<Literal>)>)> {
    let assigned: HashSet<&str> = t.all_statements(body).filter_map(|s| if let LuaStatKind::Assign { targets, .. } = &t[s].kind { Some(targets) } else { None }).flatten().filter_map(|&e| t.name(e)).collect();
    let mut constants: HashMap<&str, Option<Literal>> = HashMap::new();
    for s in t.all_statements(body) {
        let LuaStatKind::Local { names, values } = &t[s].kind else { continue };
        if let ([n], [v]) = (&names[..], &values[..]) {
            if let Some(l) = literal(p, t, *v).filter(|_| !assigned.contains(n.as_str())) { constants.entry(n).and_modify(|l| *l = None).or_insert(Some(l)); }
        }
    }
    all_calls(t, body).filter(|(_, c)| c.method.as_deref() == Some("AddSubGoal") && c.arguments.len() >= 2).map(|(id, c)| {
        let goal = t.name(c.arguments[0]).unwrap_or(p.source_of(&t[c.arguments[0]])).to_owned();
        let rest = c.arguments[1..].iter().map(|&a| (p.source_of(&t[a]).to_owned(), literal(p, t, a).or_else(|| *constants.get(t.name(a)?)?))).collect();
        (goal, p.line_of(&t[id]), rest)
    }).collect()
}
// LuaBattleGoal.ReplaceLiteral
fn replace_literal(p: &LuaParseResult, l: Literal, to: &str) -> String {
    let (a, b) = (p.tokens[l.first], p.tokens[l.last]);
    format!("{}{to}{}", p.source.slice(0, a.start), p.source.slice(b.end(), usize::MAX))
}
// LuaBattleGoal.ReadRows: weights[n] = v by branch
fn rows(p: &LuaParseResult, t: &LuaTree, b: BlockId, path: &[String], table: &str, out: &mut Vec<(Vec<String>, BTreeMap<i32, Literal>)>) {
    let mut run: Option<usize> = None;
    for &s in &t[b].stats {
        if let LuaStatKind::Assign { targets, values } = &t[s].kind {
            if let (LuaExprKind::Index { object, key }, [_], [v]) = (&t[targets[0]].kind, &targets[..], &values[..]) {
                if let (true, Some(k), Some(l)) = (t.name(*object) == Some(table), t.as_number(*key), literal(p, t, *v)) {
                    let at = *run.get_or_insert_with(|| { out.push((path.to_vec(), BTreeMap::new())); out.len() - 1 });
                    out[at].1.insert(k as i32, l);
                    continue;
                }
            }
        }
        run = None;
        let deeper = |label: String| { let mut p = path.to_vec(); p.push(label); p };
        match &t[s].kind {
            LuaStatKind::If { clauses, else_body } => {
                for (i, c) in clauses.iter().enumerate() { rows(p, t, c.body, &deeper(format!("{}if {}", if i > 0 { "else" } else { "" }, p.source_of(&t[c.condition]))), table, out); }
                if let Some(e) = else_body { rows(p, t, *e, &deeper("else".into()), table, out); }
            }
            LuaStatKind::Loop { keyword, body } => rows(p, t, *body, &deeper(format!("{keyword} …")), table, out),
            _ => {}
        }
    }
}
// LuaSituation.LooksLikeConstant
fn looks_like_constant(name: &str) -> bool {
    if name.encode_utf16().count() < 2 || !name.starts_with(chars::is_letter) { return false; }
    if !name.contains(chars::is_lower) { return true; }
    let before = name.split('_').next().unwrap_or_default();
    before.len() < name.len() && before.encode_utf16().count() >= 2 && before.chars().all(|c| chars::is_upper(c) || chars::is_digit(c))
}
// LuaDefinitionIndex.StartBuild
fn index(scripts: &[Arc<LuaParseResult>]) -> (HashMap<String, Vec<usize>>, HashMap<String, f64>, HashMap<String, Function>) {
    let (mut names, mut constants, mut functions) = (HashMap::<String, Vec<usize>>::new(), HashMap::new(), HashMap::new());
    for p in scripts {
        for (n, id) in p.tree.iter().flat_map(|t| t.global_functions()) { functions.entry(n.to_owned()).or_insert(Function { script: p.clone(), id }); }
        for c in structure::list_constants(p) { constants.insert(c.name, c.value); }
        for d in &p.definitions {
            let Some(name) = &d.name else { continue };
            let last = name.rsplit(['.', ':']).next().unwrap_or(name);
            names.entry(name.clone()).or_default().push(d.line);
            if last != name { names.entry(last.to_owned()).or_default().push(d.line); }
        }
    }
    (names, constants, functions)
}
// LuaCompletionSource.Collect and ParameterList
fn methods(p: &LuaParseResult) -> HashMap<&str, usize> {
    let mut out = HashMap::new();
    for w in p.tokens.windows(4) {
        if w[0].kind == LuaTokenKind::Name && w[1].is(":") && w[2].kind == LuaTokenKind::Name && w[3].is("(") { *out.entry(p.text(&w[2])).or_default() += 1; }
    }
    out
}
// HavokScriptAnnotations.Apply, its calls
fn annotate(text: &str, name: impl Fn(&str, i32) -> String) -> String {
    let source = LuaSource::new(text);
    let t = tokenize(&source, None, false);
    let (mut out, mut at) = (String::new(), 0);
    for i in 0..t.len().saturating_sub(3) {
        let what = source.text(&t[i]);
        if t[i].kind != LuaTokenKind::Name || !matches!(what, "env" | "act") || i > 0 && (t[i - 1].is(".") || t[i - 1].is(":")) { continue; }
        if !t[i + 1].is("(") || t[i + 2].kind != LuaTokenKind::Number || !(t[i + 3].is(",") || t[i + 3].is(")")) { continue; }
        let Ok(id) = source.text(&t[i + 2]).parse::<i32>() else { continue };
        out += source.slice(at, t[i + 2].start - at);
        out += &name(what, id);
        at = t[i + 2].end();
    }
    out + source.slice(at, usize::MAX)
}

fn main() {
    shared::<LuaParseResult>();
    shared::<LuaReferences>();
    let text = "-- 表\nfunction A(ai, goal) local anim = 3000 goal:AddSubGoal(G, 5, anim, f(1)) goal:AddSubGoal(H.x, - 5) end\nfunction B_Activate(self, ai, goal)\n local w = {} if ai:X() then w[1] = 30 w[2] = -5 elseif 1 < 2 then w[3] = 1 else w[1] = 2 end while a do w[9] = 1 end\n self.C() Common_Battle_Activate(ai, goal, w, f, a)\n if r <= a then x() elseif r <= (a) + 5 then y() elseif r <= a + 5 + b then z() end end L = 5\nt[1] = function() end Goal.Q = function() end";
    let p = Arc::new(parse(text));
    assert!(p.is_valid(), "{:?}", p.problems);
    let t = p.tree.as_ref().unwrap();
    let functions: Vec<_> = t.global_functions().collect();
    println!("{:?}", functions.iter().map(|f| (f.0, picker_call(t, f.1).map(|c| c.arguments.len()))).collect::<Vec<_>>());
    let b = t.function(functions[1].1).unwrap();
    println!("{:?}", all_calls(t, b.body).map(|c| called_name(t, c.1, b.parameters.first().map(String::as_str))).collect::<Vec<_>>());
    let chain = find_odds_chain(t, b.body).unwrap();
    println!("line {}: {:?}", p.line_of(&t[chain.0]), chain.1.iter().map(|&e| p.source_of(&t[e])).collect::<Vec<_>>());
    let goals = sub_goals(&p, t, t.function(functions[0].1).unwrap().body);
    println!("{goals:?}");
    println!("{}", &replace_literal(&p, goals[1].2[0].1.unwrap(), "7")[..120]);
    let mut out = Vec::new();
    rows(&p, t, b.body, &[], "w", &mut out);
    for r in out { println!("{:?} {:?}", r.0, r.1.iter().map(|(k, v)| (*k, v.value)).collect::<Vec<_>>()); }
    println!("{:?}", ["TARGET_ENE_0", "GOAL_COMMON_x", "f1_local0", "Goal", "A", "表示", "ａB", "x9"].map(looks_like_constant));
    let i = index(&[p.clone()]);
    println!("{:?} {:?} {:?}", i.0.keys().collect::<std::collections::BTreeSet<_>>(), i.1, i.2.values().map(|f| f.script.tree.as_ref().unwrap().function(f.id).unwrap().parameters.join(", ")).collect::<std::collections::BTreeSet<_>>());
    println!("{:?} {}", methods(&p).len(), annotate("env(1116, 1) x.env(5) act(2, a) -- 表\nenv('a')", |w, i| format!("{w}_{i}")));
}
