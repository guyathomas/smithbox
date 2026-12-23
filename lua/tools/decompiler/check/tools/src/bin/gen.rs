// gen <out dir> <count> <seed> [budget]: Lua 5.0 programs built from idioms, each file with its own mix of them
use chk::Rng;

type S = String;

const IDIOMS: usize = 26;

struct G {
    r: Rng,
    out: S,
    ind: usize,
    /// Visible locals: name and function level
    vars: Vec<(S, usize)>,
    level: usize,
    /// Per function: whether it has "arg", the loops open in it, the locals it has now, the up-values it may still use
    funcs: Vec<(bool, usize, usize)>,
    ups: Vec<Vec<S>>,
    budget: i32,
    weights: [usize; IDIOMS],
    logic: usize,
    next: usize,
}

const G_: [&str; 12] = ["print", "ai", "goal", "Config", "math", "LEVEL", "TARGET", "unpack", "next", "state", "os", "DIST"];
const F_: [&str; 12] = ["hp", "pos", "x", "y", "getn", "insert", "Owner", "GetDist", "flags", "n", "sub", "time"];
const V_: [&str; 14] = ["i", "v", "k", "self", "node", "best", "count", "result", "tmp", "s", "len", "ok", "print", "x"];

macro_rules! o {
    ($g:expr, $($t:tt)*) => {{ let t = format!($($t)*); $g.put(&t) }};
}

impl G {
    fn put(&mut self, t: &str) {
        self.out += &"\t".repeat(self.ind);
        self.out += t;
        self.out += "\n";
    }

    fn fresh(&mut self) -> S {
        self.next += 1;
        let v = self.r.of(&V_).to_string();
        if self.r.p(35) { v } else { format!("{v}{}", self.next) }
    }

    fn declare(&mut self, n: &str) {
        self.vars.push((n.into(), self.level));
        self.funcs.last_mut().unwrap().2 += 1;
    }

    fn room(&self, n: usize) -> bool {
        self.funcs.last().unwrap().2 + n < 170
    }

    fn scope(&mut self, f: impl FnOnce(&mut Self)) {
        let (n, m) = (self.vars.len(), self.funcs.last().unwrap().2);
        self.ind += 1;
        f(self);
        self.ind -= 1;
        self.vars.truncate(n);
        self.funcs.last_mut().unwrap().2 = m;
    }

    fn var(&mut self) -> S {
        if self.vars.is_empty() || self.r.p(12) {
            return self.r.of(&G_).to_string();
        }
        let n = self.vars.len();
        let i = if self.r.p(60) { n - 1 - self.r.n(n.min(4)) } else { self.r.n(n) };
        let (name, _) = self.vars[i].clone();
        let level = self.vars.iter().rev().find(|v| v.0 == name).unwrap().1;
        for l in level + 1..=self.level {
            if !self.ups[l].contains(&name) {
                if self.ups[l].len() > 25 {
                    return "ai".into();
                }
                self.ups[l].push(name.clone());
            }
        }
        name
    }

    fn string(&mut self) -> S {
        match self.r.n(9) {
            0 => format!("\"{}\"", self.r.of(&["it's", "\\\"", "a\\\\b", "\\n\\n", "\\0x", "\\127\\128", "--[[", "]]", "%s=%d"])),
            1 => format!("'{}'", self.r.of(&["say \"hi\"", "", " ", "end", "9"])),
            2 => "[[two\nlines]]".into(),
            3 => {
                let n = self.r.n(300);
                format!("\"{}\"", "ab ".repeat(n / 3))
            }
            _ => format!("\"{}\"", self.r.of(&F_)),
        }
    }

    fn number(&mut self) -> S {
        match self.r.n(10) {
            0 => format!("{}", self.r.next() as i32 as f64 / 1024.0).replace('-', ""),
            1 => format!("{}.{}", self.r.n(3), self.r.n(100000)),
            2 => format!("{}e{}", 1 + self.r.n(99999), self.r.n(60) as i32 - 30),
            3 => self.r.of(&["65535", "4294967296", "1e14", "1e15", "1e16", "1e17", "9007199254740993", "0.0001", "0.00001", "1e308", "5e-324", "1e999"]).to_string(),
            _ => self.r.n(20).to_string(),
        }
    }

    fn atom(&mut self) -> S {
        match self.r.n(12) {
            0..=6 => self.var(),
            7 | 8 => self.number(),
            9 => self.string(),
            10 => self.r.of(&["nil", "true", "false"]).to_string(),
            _ if self.funcs.last().unwrap().0 => self.r.of(&["arg", "arg.n", "arg[1]"]).to_string(),
            _ => self.r.of(&G_).to_string(),
        }
    }

    fn index(&mut self, d: usize) -> S {
        let mut s = self.var();
        for _ in 0..1 + self.r.n(3) {
            s += &match self.r.n(6) {
                0 => format!("[{}]", self.number()),
                1 => { let v = self.var(); format!("[{v}]") }
                2 if d > 0 => { let e = self.arith(d - 1); format!("[{e}]") }
                3 => format!("[{}]", self.r.of(&["\"a b\"", "\"end\"", "\"\"", "\"9\"", "true"])),
                _ => format!(".{}", self.r.of(&F_)),
            };
        }
        s
    }

    fn args(&mut self, d: usize) -> S {
        let n = *self.r.of(&[0, 1, 1, 2, 2, 3, 4, 7]);
        let mut l: Vec<_> = (0..n).map(|_| self.expr(d)).collect();
        if self.r.p(10) {
            l.push(if d > 0 { self.call(d - 1) } else { "print()".into() });
        }
        if self.funcs.last().unwrap().0 && self.r.p(20) {
            l.push("unpack(arg)".into());
        }
        l.join(", ")
    }

    fn call(&mut self, d: usize) -> S {
        let mut s = if self.r.p(50) { self.r.of(&G_).to_string() } else { self.var() };
        for _ in 0..1 + self.r.n(10) / 8 {
            if self.r.p(40) {
                s += &format!(".{}", self.r.of(&F_));
            }
            if self.r.p(35) {
                s += &format!(":{}", self.r.of(&F_));
            }
            s += &match self.r.n(12) {
                0 => { let t = self.table(d.min(1)); t }
                1 => format!("\"{}\"", self.r.of(&F_)),
                _ => { let a = self.args(d.saturating_sub(1)); format!("({a})") }
            };
        }
        s
    }

    /// An operator tree with random parentheses, all operators of the arithmetic
    fn arith(&mut self, d: usize) -> S {
        if d == 0 || self.r.p(30) {
            return match self.r.n(7) {
                0 => self.index(0),
                1 => self.call(0),
                2 => self.number(),
                _ => self.var(),
            };
        }
        match self.r.n(10) {
            0 => { let e = self.arith(d - 1); format!("-({e})") }
            1 => { let e = self.arith(d - 1); if e.starts_with("-") { e } else { format!("-{e}") } }
            2 | 3 => {
                let n = 2 + self.r.n(4);
                (0..n).map(|_| { let e = self.arith(d - 1); if self.r.p(40) { format!("({e})") } else { e } }).collect::<Vec<_>>().join(" .. ")
            }
            4 => { let (a, b, c) = (self.arith(d - 1), self.arith(d - 1), self.arith(0)); format!("({a}) ^ ({b}) ^ {c}") }
            _ => {
                let (p, q) = (*self.r.of(&["+", "-", "*", "/", "^"]), *self.r.of(&["+", "-", "*", "/"]));
                let (a, b, c) = (self.arith(d - 1), self.arith(d - 1), self.arith(0));
                match self.r.n(4) {
                    0 => format!("({a} {p} {b}) {q} {c}"),
                    1 => format!("{a} {p} ({b} {q} {c})"),
                    2 => format!("({a}) {p} {b}"),
                    _ => format!("{a} {p} {b} {q} {c}"),
                }
            }
        }
    }

    fn compare(&mut self) -> S {
        let o = *self.r.of(&["==", "~=", "<", ">", "<=", ">="]);
        let a = if self.r.p(75) { self.var() } else { self.arith(1) };
        let b = match self.r.n(6) { 0 => self.arith(1), 1 => self.r.of(&["nil", "true", "false"]).to_string(), 2 => self.string(), 3 => self.var(), _ => self.number() };
        if self.r.p(10) { format!("{b} {o} {a}") } else { format!("{a} {o} {b}") }
    }

    /// A condition
    fn cond(&mut self) -> S {
        let d = if self.r.p(self.logic) { 1 + self.r.n(3) } else { 0 };
        self.logic(d, 6)
    }

    /// And, or, not; constants in `odd` percent of the leaves
    fn logic(&mut self, d: usize, odd: usize) -> S {
        if d == 0 {
            return match self.r.n(8) {
                _ if self.r.p(odd) => self.r.of(&["true", "false", "nil", "1", "\"s\"", "{}"]).to_string(),
                0..=2 => self.compare(),
                3 => { let v = self.var(); format!("not {v}") }
                4 => self.call(0),
                5 => self.index(0),
                _ => self.var(),
            };
        }
        let (a, b) = (self.logic(d - 1, odd), self.logic(d - 1, odd));
        match self.r.n(9) {
            0..=2 => format!("{a} and {b}"),
            3 | 4 => format!("{a} or {b}"),
            5 => format!("({a}) and ({b})"),
            6 => format!("({a}) or ({b})"),
            7 => format!("not ({a})"),
            _ => format!("(({a}) == ({b}))"),
        }
    }

    fn table(&mut self, d: usize) -> S {
        let sep = *self.r.of(&[", ", "; "]);
        let n = *self.r.of(&[0, 0, 1, 2, 3, 3, 5, 9]);
        let mut l = Vec::new();
        for _ in 0..n {
            let v = self.expr(d.saturating_sub(1));
            l.push(match self.r.n(8) {
                0 | 1 => format!("{} = {v}", self.r.of(&F_)),
                2 => { let k = self.arith(0); format!("[{k}] = {v}") }
                3 => format!("[\"{}\"] = {v}", self.r.of(&["and", "a-b", "1", "é", "ok"]).replace('é', "\\200")),
                _ => v,
            });
        }
        if self.r.p(12) {
            l.push(self.call(0));
        }
        format!("{{{}}}", l.join(sep))
    }

    fn expr(&mut self, d: usize) -> S {
        if d == 0 {
            return self.atom();
        }
        match self.r.n(20) {
            0..=5 => self.atom(),
            6..=8 => self.arith(d),
            9 | 10 => self.call(d - 1),
            11 => self.table(d - 1),
            12 => self.index(d - 1),
            13 if self.r.p(self.logic) => { let k = 1 + self.r.n(2); self.logic(k, 12) }
            14 if self.r.p(self.logic) => self.compare(),
            15 if self.r.p(self.logic) => { let (c, a, b) = (self.compare(), self.atom(), self.atom()); format!("{c} and {a} or {b}") }
            16 if self.level < 4 && self.budget > 0 => self.lambda(),
            17 => { let v = self.var(); format!("not {v}") }
            18 => { let c = self.call(0); format!("({c})") }
            _ => self.atom(),
        }
    }

    /// The text of a function from its parameters on; `f` writes the body
    fn body(&mut self, params: &[S], vararg: bool, hidden: &[&str], f: impl FnOnce(&mut Self)) -> S {
        let out = std::mem::take(&mut self.out);
        let n = self.vars.len();
        self.level += 1;
        self.funcs.push((vararg, 0, 0));
        self.ups.push(vec![]);
        hidden.iter().for_each(|h| self.declare(h));
        params.iter().for_each(|p| self.declare(p));
        if vararg {
            self.declare("arg");
        }
        self.ind += 1;
        f(self);
        self.ind -= 1;
        self.ups.pop();
        self.funcs.pop();
        self.level -= 1;
        self.vars.truncate(n);
        let body = std::mem::replace(&mut self.out, out);
        let mut p = params.to_vec();
        if vararg {
            p.push("...".into());
        }
        format!("({})\n{body}{}end", p.join(", "), "\t".repeat(self.ind))
    }

    fn params(&mut self) -> (Vec<S>, bool) {
        let n = if self.r.p(3) { 20 + self.r.n(30) } else { self.r.n(4) };
        ((0..n).map(|_| self.fresh()).collect(), self.r.p(7))
    }

    fn lambda(&mut self) -> S {
        let (p, v) = self.params();
        self.budget -= 2;
        let k = 1 + self.r.n(3);
        "function ".to_string() + &self.body(&p, v, &[], |g| g.block(k))
    }

    fn block(&mut self, n: usize) {
        for _ in 0..n {
            if self.budget <= 0 {
                break;
            }
            self.statement();
        }
        if self.r.p(8) {
            self.last();
        }
    }

    /// Statements that others can follow
    fn mid(&mut self, n: usize) {
        for _ in 0..n {
            if self.budget > 0 {
                self.statement();
            }
        }
    }

    fn last(&mut self) {
        let t = match self.r.n(9) {
            0..=2 if self.funcs.last().unwrap().1 > 0 => "break".into(),
            3 => "return".into(),
            4 => { let c = self.call(1); format!("return {c}") }
            5 => { let c = self.call(1); format!("return ({c})") }
            6 => { let (a, b) = (self.atom(), self.call(0)); format!("return {a}, {b}") }
            7 if self.r.p(self.logic) => { let c = self.logic(1, 5); format!("return {c}") }
            _ => { let e = self.expr(1); format!("return {e}") }
        };
        self.put(&t);
    }

    fn inner(&mut self, n: usize) {
        self.scope(|g| g.block(n));
    }

    fn looped(&mut self, vars: &[S], n: usize) {
        self.scope(|g| {
            // Hidden variables
            g.funcs.last_mut().unwrap().2 += 3;
            vars.iter().for_each(|v| g.declare(v));
            g.funcs.last_mut().unwrap().1 += 1;
            g.block(n);
            g.funcs.last_mut().unwrap().1 -= 1;
        });
    }

    fn statement(&mut self) {
        self.budget -= 1;
        let total: usize = self.weights.iter().sum();
        let mut at = self.r.n(total);
        let k = self.weights.iter().position(|&w| { if at < w { true } else { at -= w; false } }).unwrap();
        let k = if self.room(12) { k } else { 1 };
        self.idiom(k);
    }

    fn idiom(&mut self, k: usize) {
        let few = 1 + self.r.n(3);
        match k {
            0 => {
                let e = self.expr(2);
                let n = self.fresh();
                o!(self, "local {n} = {e}");
                self.declare(&n);
            }
            1 => { let c = self.call(2); self.put(&c) }
            2 => { let (t, e) = (if self.r.p(50) { self.var() } else { self.index(1) }, self.expr(2)); o!(self, "{t} = {e}") }
            // Swaps, and targets that depend on each other
            3 => {
                let (a, b) = (self.var(), self.var());
                match self.r.n(6) {
                    0 => o!(self, "{a}, {b} = {b}, {a}"),
                    1 => o!(self, "{a}[{b}], {a}[{b} + 1] = {a}[{b} + 1], {a}[{b}]"),
                    2 => o!(self, "{a}, {a}.x = {a}.x, {a}"),
                    3 => { let c = self.call(1); o!(self, "{a}, {b}, Config.x = {c}") }
                    4 => { let (e, f) = (self.expr(1), self.expr(1)); o!(self, "{a}, {b} = {e}, {f}, print()") }
                    _ => { let e = self.expr(1); o!(self, "{a}.x, {b}.y, {a} = {e}, 1") }
                }
            }
            // Locals without a value, or more or fewer values
            4 => {
                let names: Vec<_> = (0..1 + self.r.n(4)).map(|_| self.fresh()).collect();
                let v = match self.r.n(5) {
                    0 | 1 => S::new(),
                    2 => { let c = self.call(1); format!(" = {c}") }
                    3 => { let (a, c) = (self.atom(), self.call(0)); format!(" = {a}, {c}") }
                    _ => { let a = self.args(1); if a.is_empty() { S::new() } else { format!(" = {a}") } }
                };
                o!(self, "local {}{v}", names.join(", "));
                names.iter().for_each(|n| self.declare(n));
                // Set in branches
                if self.r.p(50) {
                    let c = self.cond();
                    o!(self, "if {c} then");
                    let (n, e) = (self.r.of(&names).clone(), self.expr(1));
                    self.scope(|g| o!(g, "{n} = {e}"));
                    if self.r.p(60) {
                        self.put("else");
                        let (n, e) = (self.r.of(&names).clone(), self.expr(1));
                        self.scope(|g| o!(g, "{n} = {e}"));
                    }
                    self.put("end");
                }
            }
            // If chains with empty, returning and breaking branches
            5 | 6 => {
                let c = self.cond();
                o!(self, "if {c} then");
                let branch = |g: &mut Self| match g.r.n(8) {
                    0 => {}
                    1 => g.scope(|g| g.last()),
                    2 => { g.scope(|g| g.idiom(1)) }
                    _ => g.inner(few),
                };
                branch(self);
                while self.r.p(if k == 5 { 15 } else { 60 }) {
                    let c = self.cond();
                    o!(self, "elseif {c} then");
                    branch(self);
                }
                if self.r.p(45) {
                    self.put("else");
                    branch(self);
                }
                self.put("end");
            }
            7 => {
                let c = self.cond();
                o!(self, "while {c} do");
                self.looped(&[], few);
                self.put("end");
            }
            // Endless loops that are left in the middle
            8 => {
                self.put("while true do");
                let c = self.cond();
                let kind = self.r.n(4);
                self.scope(|g| {
                    g.funcs.last_mut().unwrap().1 += 1;
                    if g.r.p(50) { g.mid(1) }
                    match kind {
                        0 => o!(g, "if {c} then break end"),
                        1 => { o!(g, "if {c} then return end") }
                        2 => { o!(g, "if {c} then"); g.scope(|g| { g.idiom(1); g.put("break") }); g.put("else"); g.inner(1); g.put("end") }
                        _ => {}
                    }
                    g.block(1);
                    g.funcs.last_mut().unwrap().1 -= 1;
                });
                self.put("end");
            }
            9 => {
                let c = if self.r.p(70) { self.compare() } else { self.cond() };
                self.put("repeat");
                if self.r.p(60) {
                    self.scope(|g| g.idiom(1));
                } else {
                    self.looped(&[], few);
                }
                o!(self, "until {c}");
            }
            10 | 11 => {
                let v = self.fresh();
                let (x, y) = (self.arith(1), self.arith(1));
                let range = match self.r.n(6) {
                    0 => format!("{y}, 1, -1"),
                    1 => format!("1, {}", self.number()),
                    2 => { let z = self.arith(1); format!("{x}, {y}, {z}") }
                    3 => format!("{x}, {y}, 2"),
                    4 => format!("table.getn({y}), {x}"),
                    _ => format!("{x}, {y}"),
                };
                o!(self, "for {v} = {range} do");
                self.looped(&[v], if k == 10 { few } else { 1 });
                self.put("end");
            }
            12 => {
                let vs: Vec<_> = (0..1 + self.r.n(4)).map(|_| self.fresh()).collect();
                let e = match self.r.n(5) {
                    0 => { let t = self.var(); format!("next, {t}") }
                    1 => { let a = self.arith(0); format!("next, {a}, nil") }
                    2 => self.var(),
                    3 => self.call(1),
                    _ => { let t = self.var(); format!("{}({t})", self.r.of(&["pairs", "ipairs"])) }
                };
                o!(self, "for {} in {e} do", vs.join(", "));
                self.looped(&vs, few);
                self.put("end");
            }
            // Loops with breaks at the start, in branches and at the end
            13 => {
                let (c, d) = (self.cond(), self.cond());
                let v = self.fresh();
                let head = match self.r.n(4) { 0 => format!("while {d} do"), 1 => format!("for {v} = 1, 9 do"), 2 => format!("for {v} in {} do", self.r.of(&["ai", "next, goal"])), _ => "while true do".into() };
                self.put(&head);
                let kind = self.r.n(5);
                self.scope(|g| {
                    if head.starts_with("for") { g.funcs.last_mut().unwrap().2 += 3; g.declare(&v) }
                    g.funcs.last_mut().unwrap().1 += 1;
                    match kind {
                        0 => { o!(g, "if {c} then"); g.scope(|g| { g.idiom(1); g.put("break") }); g.put("end"); g.block(few) }
                        1 => { g.mid(1); o!(g, "if {c} then"); g.inner(1); g.put("else"); g.scope(|g| g.put("break")); g.put("end") }
                        2 => { g.mid(few); g.put("break") }
                        3 => { g.put("do break end"); g.block(few) }
                        _ => { o!(g, "if {c} then"); g.scope(|g| { let e = g.cond(); o!(g, "if {e} then break end"); g.block(1) }); g.put("elseif not Config then"); g.scope(|g| g.put("break")); g.put("end") }
                    }
                    g.funcs.last_mut().unwrap().1 -= 1;
                });
                self.put("end");
            }
            // Closures that share a variable
            14 if self.level < 4 => {
                let n = self.fresh();
                o!(self, "local {n} = 0");
                self.declare(&n);
                let first = self.body(&[], false, &[], |g| { let v = g.var(); o!(g, "{n} = {n} + 1"); o!(g, "return {n}, {v}") });
                let p = self.fresh();
                let second = self.body(std::slice::from_ref(&p), false, &[], |g| { o!(g, "{n} = {p}"); g.block(1) });
                match self.r.n(3) {
                    0 => o!(self, "return function {first}, function {second}"),
                    1 => o!(self, "Config.get, Config.set = function {first}, function {second}"),
                    _ => { let f = self.fresh(); o!(self, "local function {f}{first}"); self.declare(&f); o!(self, "{f}({{set = function {second}}})") }
                }
                if self.out.ends_with("end\n") && self.out.contains("\treturn function") {
                    // Nothing may follow a return, so it is put in a block of its own
                    let at = self.out.rfind("return function").unwrap();
                    self.out.insert_str(at, "do ");
                    self.out.truncate(self.out.len() - 1);
                    self.out += " end\n";
                }
            }
            // Closures over the variables of a loop, which has to close them
            15 if self.level < 4 => {
                let v = self.fresh();
                let kind = self.r.n(3);
                match kind { 0 => o!(self, "for {v} = 1, 3 do"), 1 => o!(self, "for {v}, w in pairs(Config) do"), _ => self.put("while Config do") }
                let c = self.cond();
                self.scope(|g| {
                    g.funcs.last_mut().unwrap().1 += 1;
                    g.funcs.last_mut().unwrap().2 += 4;
                    let l = g.fresh();
                    if kind < 2 { g.declare(&v) }
                    let e = g.atom();
                    o!(g, "local {l} = {e}");
                    g.declare(&l);
                    let f = g.body(&[], false, &[], |g| { o!(g, "{l} = {l} .. 1"); g.block(1) });
                    o!(g, "ai[{l}] = function {f}");
                    if g.r.p(50) { o!(g, "if {c} then break end") }
                    g.block(1);
                    g.funcs.last_mut().unwrap().1 -= 1;
                });
                self.put("end");
            }
            16 if self.level < 4 => {
                let (p, v) = self.params();
                let name = match self.r.n(5) { 0 => "Config.ai.Update".to_string(), 1 => "Goal:Activate".into(), 2 => "a.b.c:d".into(), 3 => "Config.end_".into(), _ => format!("F{}", self.next) };
                let hidden: &[&str] = if name.contains(':') { &["self"] } else { &[] };
                let b = self.body(&p, v, hidden, |g| g.block(few + 2));
                o!(self, "function {name}{b}");
            }
            17 if self.level < 4 => {
                let (p, v) = self.params();
                let n = self.fresh();
                self.declare(&n);
                let b = self.body(&p, v, &[], |g| { g.mid(few); if g.r.p(40) { let a = g.args(1); o!(g, "return {n}({a})") } });
                o!(self, "local function {n}{b}");
            }
            // Conditions as values
            18 => {
                let d = 1 + self.r.n(3);
                let e = self.logic(d, 10);
                match self.r.n(6) {
                    0 => { let n = self.fresh(); o!(self, "local {n} = {e}"); self.declare(&n) }
                    1 => o!(self, "print({e}, 1)"),
                    2 => { let t = self.index(0); o!(self, "{t} = {e}") }
                    3 => { let f = self.logic(1, 0); o!(self, "Config[{e}] = {f}") }
                    4 => { let f = self.logic(1, 0); o!(self, "ai({{x = {e}, {f}}})") }
                    _ => { let v = self.var(); o!(self, "{v} = {v} or {e}") }
                }
            }
            // Blocks in blocks with the same names
            19 => {
                self.put("do");
                self.scope(|g| {
                    let e = g.expr(1);
                    o!(g, "local x = {e}");
                    g.declare("x");
                    g.mid(few);
                    if g.r.p(50) { g.put("do"); g.scope(|g| { g.put("local x = x"); g.declare("x"); g.put("print(x)") }); g.put("end") }
                });
                self.put("end");
            }
            // Statements that can't be reached
            20 => {
                let e = self.atom();
                match self.r.n(4) { 0 => o!(self, "do return {e} end"), 1 => self.put("while true do end"), 2 => o!(self, "if false then {e} = 1 end").to_owned(), _ => self.put("do return end") };
                self.mid(1);
            }
            // Large tables
            21 => {
                let n = *self.r.of(&[31, 32, 33, 50, 64, 65, 100, 300]);
                let kind = self.r.n(4);
                let mut l: Vec<_> = (0..n).map(|i| match kind { 0 => i.to_string(), 1 => format!("k{i} = {i}"), 2 if i % 3 == 0 => format!("[{i}] = x"), 2 => format!("\"{i}\""), _ => if i % 7 == 0 { "{1}".into() } else { "ai".into() } }).collect();
                if self.r.p(40) { l.push("print()".into()) }
                let t = self.var();
                o!(self, "{t} = {{{}}}", l.join(", "));
            }
            // Many constants, so that the next ones need registers
            22 => {
                let k = self.next;
                self.next += 300;
                let l: Vec<_> = (0..260).map(|i| format!("{}.5", k + i)).collect();
                o!(self, "Config({{{}}})", l.join(","));
                let (a, b) = (self.var(), self.var());
                o!(self, "{a}.far{k} = {b}:far{k}({a}.far{k} + {k}.25, {k}.75 - {b})");
                o!(self, "if {a} == {k}.125 then {b} = 'far{k}' end");
            }
            23 => { let n = 5 + self.r.n(60); if self.room(n + 4) { let l: Vec<_> = (0..n).map(|i| format!("l{i}")).collect(); let v = self.args(0); let v = if v.is_empty() { v } else { format!(" = {v}") }; o!(self, "local {}{v}", l.join(", ")); l.iter().for_each(|n| self.declare(n)) } }
            24 => { let (e, f) = (self.arith(3), self.arith(2)); let t = self.var(); o!(self, "{t} = {e}"); o!(self, "print({f})") }
            25 => {
                // An accumulator over nested loops
                let (n, i, j) = (self.fresh(), self.fresh(), self.fresh());
                o!(self, "local {n} = {{}}");
                self.declare(&n);
                o!(self, "for {i} = 1, 3 do");
                self.scope(|g| { g.funcs.last_mut().unwrap().1 += 1; g.funcs.last_mut().unwrap().2 += 3; g.declare(&i); o!(g, "for {j} = {i}, 3 do"); g.scope(|g| { g.funcs.last_mut().unwrap().2 += 3; g.declare(&j); let e = g.arith(2); o!(g, "{n}[{i} * 3 + {j}] = {e}"); g.block(1) }); g.put("end"); g.block(1); g.funcs.last_mut().unwrap().1 -= 1 });
                self.put("end");
            }
            _ => self.idiom(1),
        }
    }
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (count, seed): (u64, u64) = (a[2].parse().unwrap(), a[3].parse().unwrap());
    std::fs::create_dir_all(&a[1]).unwrap();
    for i in 0..count {
        let mut r = Rng::new(seed << 24 | i);
        let mut weights = [1; IDIOMS];
        weights[20..=23].fill(0);
        weights[9] = 0;
        weights[13] = 0;
        weights[8] = 0;
        // What the C# often fails for is rare, and each file has its own favourites
        for w in weights.iter_mut() {
            *w = if r.p(50) { 0 } else { *w * 4 };
        }
        weights[0] = 3;
        weights[1] = 3;
        for _ in 0..3 {
            weights[r.n(IDIOMS)] += 5;
        }
        let budget = a.get(4).map_or(*r.of(&[1, 2, 3, 4, 5, 6, 8, 12, 20, 40]), |n| n.parse().unwrap());
        let logic = *r.of(&[0, 0, 15, 50, 100]);
        let mut g = G { r, out: S::new(), ind: 0, vars: vec![], level: 0, funcs: vec![(false, 0, 0)], ups: vec![vec![]], budget, weights, logic, next: 0 };
        while g.budget > 0 {
            g.statement();
        }
        if g.r.p(15) {
            g.last();
        }
        std::fs::write(format!("{}/g{seed}_{i:05}.lua", a[1]), g.out).unwrap();
    }
}
