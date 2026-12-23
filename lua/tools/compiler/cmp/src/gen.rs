//! Random Lua programs: valid ones, and ones damaged by mutation or cut short.
use crate::put;
use std::io::Write;

pub struct Rng(u64);
impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(seed.wrapping_mul(0x9E3779B97F4A7C15) ^ 0xD1B54A32D192ED03)
    }
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E3779B97F4A7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
        z ^ (z >> 31)
    }
    pub fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
    pub fn one_in(&mut self, n: usize) -> bool {
        self.below(n) == 0
    }
    pub fn pick<'a, T: ?Sized>(&mut self, items: &[&'a T]) -> &'a T {
        items[self.below(items.len())]
    }
}

fn digits(r: &mut Rng, n: usize) -> String {
    (0..n).map(|_| (b'0' + r.below(10) as u8) as char).collect()
}

/// Exact decimal expansion of a double, through big integers in decimal
fn exact(v: f64) -> String {
    format!("{v:.1100}").trim_end_matches('0').to_string()
}

pub fn numbers(seed: u64, count: usize, f: &mut impl Write) {
    let mut r = Rng::new(seed);
    for i in 0..count {
        let n = match i % 12 {
            0 => { let l = 1 + r.below(20); digits(&mut r, l) }
            1 => { let (a, b) = (r.below(20), 1 + r.below(20)); format!("{}.{}", digits(&mut r, a), digits(&mut r, b)) }
            2 | 3 => { let l = 1 + r.below(25); format!("{}e{}", digits(&mut r, l), r.below(700) as i32 - 350) }
            4 => { let (a, b) = (r.below(30), 1 + r.below(30)); format!("{}.{}E{}{}", digits(&mut r, a), digits(&mut r, b), r.pick(&["", "+", "-"]), r.below(340)) }
            // Halfway between two doubles, exactly, and a little to either side
            5..=8 => {
                let bits = match r.below(4) {
                    0 => r.next() & 0x000F_FFFF_FFFF_FFFF, // subnormal
                    1 => (r.next() & 0x000F_FFFF_FFFF_FFFF) | ((1000 + r.below(60) as u64) << 52),
                    _ => (r.next() >> 1) % 0x7FE0_0000_0000_0000,
                };
                let bits = if r.one_in(8) { bits & 0xFFF0_0000_0000_0000 } else { bits };
                let lo = f64::from_bits(bits);
                // the midpoint has one more bit: (2m+1) * 2^(e-1); print via exact decimal addition of halves
                let mid = midpoint(lo);
                match i % 12 {
                    5 => mid,
                    6 => { let z = r.below(900); format!("{}{}1", with_point(&mid), "0".repeat(z)) }
                    7 => { // a little less: last digit 5 -> 4999
                        let mut s = with_point(&mid); s.pop(); let z = r.below(900); format!("{s}4{}", "9".repeat(z)) }
                    _ => { let z = 700 + r.below(120); let mut s = with_point(&mid); let sig = s.trim_start_matches(['0', '.']).len(); s += &"0".repeat(z.saturating_sub(sig)); format!("{s}{}", 1 + r.below(9)) }
                }
            }
            9 => { let e = r.below(12000) as i64 - 6000; let z = r.below(6500);
                   if e < 0 { format!("{}{}e{}", 1 + r.below(9), "0".repeat(z), e) } else { format!("0.{}{}e{}", "0".repeat(z), 1 + r.below(9), e) } }
            10 => { let e = r.below(10400) as i64 - 5200; let z = (e.unsigned_abs() as i64 + r.below(700) as i64 - 350).max(0) as usize;
                   if e < 0 { format!("{}{}e{}", 1 + r.below(9), "0".repeat(z), e) } else { format!("0.{}{}e{}", "0".repeat(z), 1 + r.below(9), e) } }
            _ => { let l = 1 + r.below(22); format!("{}e{}{}", r.pick(&["0", "1", "0.0", "123.456", "9", ".0", "00000"]), r.pick(&["", "+", "-", "0", "-000"]), digits(&mut r, l)) }
        };
        put(f, format!("x={n}").as_bytes(), b"@n");
    }
}

fn with_point(s: &str) -> String {
    if s.contains('.') { s.to_string() } else { format!("{s}.") + "0" }
}

fn midpoint(lo: f64) -> String {
    let hi = f64::from_bits(lo.to_bits() + 1);
    let (a, b) = (exact(lo), exact(hi));
    // average of two decimals, digit by digit
    let (ai, af) = a.split_once('.').unwrap();
    let (bi, bf) = b.split_once('.').unwrap();
    let il = ai.len().max(bi.len());
    let fl = af.len().max(bf.len());
    let pad = |i: &str, fr: &str| -> Vec<u8> { format!("{i:0>il$}{fr:0<fl$}").bytes().map(|b| b - b'0').collect() };
    let (x, y) = (pad(ai, af), pad(bi, bf));
    let mut sum = vec![0u8; x.len() + 1];
    let mut c = 0;
    for k in (0..x.len()).rev() { let t = x[k] + y[k] + c; sum[k + 1] = t % 10; c = t / 10; }
    sum[0] = c;
    let mut out = String::new();
    let mut rem = 0;
    for (k, d) in sum.iter().enumerate() { let t = rem * 10 + d; out.push((b'0' + t / 2) as char); rem = t % 2; if k == il { out.push('.'); } }
    if rem == 1 { out.push('5'); }
    let s = out.trim_end_matches('0').trim_start_matches('0').to_string();
    s
}

/// A program under construction: only what makes most programs valid is kept track of.
struct G<'r> {
    r: &'r mut Rng,
    out: Vec<u8>,
    depth: usize,
    /// names in scope
    locals: Vec<String>,
    loops: usize,
    budget: i64,
    eol: &'static str,
    /// chance (1 in n) of a line end between tokens
    lines: usize,
}

const GLOBALS: &[&str] = &["ai", "goal", "x", "y", "print", "GetDist", "TARGET_ENE_0", "REGISTER_GOAL", "a", "b", "c", "arg", "self", "t", "_G", "f1", "Common_Battle_Activate", "_x9"];
const NAMES: &[&str] = &["a", "b", "c", "x", "y", "self", "arg", "i", "k", "v", "local1", "dist", "fate", "hprate", "_", "t"];
const FIELDS: &[&str] = &["n", "x", "AddSubGoal", "GetDist", "a", "b", "GetRandam_Int", "IsFinishTimer", "z1"];
const STRINGS: &[&[u8]] = &[b"\"\"", b"\"abc\"", b"'x'", b"\"n\"", b"'it\\'s'", b"\"\\n\\t\\\\\\\"\\065\\0\\255\"", b"[[long]]", b"[[\nline\nline]]", b"[[a[[b]]c]]", b"[[\r\n]x] ]]", b"'\\\nq'", b"\"\x8d\x55\x8c\x82\"", b"'\x83\x5c\x83\x5c\x83\x62'", b"\"\x82\xa0\x82\xa2\"", b"\"x\0y\"", b"\"a\\\r\"", b"[[]]", b"\"\\q\\a\\b\\f\\v\\r\""];
const NUMBERS: &[&str] = &["0", "1", "2", "3", "10", "100", "0.5", ".25", "3.", "1e3", "1E-2", "2.5e+10", "3.14159", "100000", "0.1", "1e400", "4294967296", "2147483648", "-0", "1e-400", "007", "123456789012345678901234567890"];

impl G<'_> {
    fn s(&mut self, s: &str) {
        self.out.extend(s.as_bytes());
    }
    /// a token, with space around it
    fn t(&mut self, s: &str) {
        self.out.extend(s.as_bytes());
        self.space();
    }
    fn space(&mut self) {
        if self.r.one_in(self.lines) {
            self.nl();
        } else if self.r.one_in(150) {
            let c: &[u8] = [&b"-- comment\n"[..], b"--[[ long\n comment ]]", b"--[x\n", b"--\n", b"\t", b"\x0b\x0c", b"--[[a[[b]]]]", b"-- \x95\\\x8e\xa6\n", b"\r"][self.r.below(9)];
            self.out.extend(c);
        } else {
            self.s(" ");
        }
    }
    fn nl(&mut self) {
        let e = self.eol;
        self.s(e);
    }
    fn name(&mut self) -> String {
        if !self.locals.is_empty() && !self.r.one_in(3) {
            let i = self.r.below(self.locals.len());
            self.locals[i].clone()
        } else {
            self.r.pick(GLOBALS).to_string()
        }
    }
    fn new_name(&mut self) -> String {
        if self.r.one_in(4) { format!("l{}", self.r.below(500)) } else { self.r.pick(NAMES).to_string() }
    }
    fn number(&mut self) {
        let n = if self.r.one_in(3) { self.r.below(3000).to_string() } else { self.r.pick(NUMBERS).to_string() };
        self.t(&n);
    }
    fn string(&mut self) {
        if self.r.one_in(3) {
            let n = format!("\"s{}\"", self.r.below(400));
            self.t(&n);
        } else {
            let s = STRINGS[self.r.below(STRINGS.len())];
            self.out.extend(s);
            self.space();
        }
    }
    fn exp(&mut self) {
        self.budget -= 1;
        self.depth += 1;
        if self.depth > 14 || self.budget < 0 {
            match self.r.below(5) {
                0 => self.number(),
                1 => self.string(),
                2 => self.t("nil"),
                3 => self.t("true"),
                _ => { let n = self.name(); self.t(&n) }
            }
            self.depth -= 1;
            return;
        }
        match self.r.below(40) {
            0..=4 => self.number(),
            5..=7 => self.string(),
            8 => self.t("nil"),
            9 => self.t("true"),
            10 => self.t("false"),
            11..=16 => { let n = self.name(); self.t(&n) }
            17..=19 => self.prefix(true),
            20 => { self.t("not"); self.exp() }
            21 => { self.t("-"); self.exp() }
            22 => { self.t("("); self.exp(); self.t(")") }
            23 => self.table(),
            24 => { self.t("function"); self.func_body(false) }
            25..=27 => { self.exp(); let o = self.r.pick(&["and", "or"]); self.t(o); self.exp() }
            28..=30 => { self.exp(); let o = self.r.pick(&["==", "~=", "<", ">", "<=", ">="]); self.t(o); self.exp() }
            31 | 32 => { self.exp(); self.t(".."); self.exp() }
            _ => { self.exp(); let o = self.r.pick(&["+", "-", "*", "/", "^"]); self.t(o); self.exp() }
        }
        self.depth -= 1;
    }
    fn explist(&mut self) {
        self.exp();
        while self.r.one_in(3) {
            self.t(",");
            self.exp();
        }
    }
    fn table(&mut self) {
        self.t("{");
        if self.r.one_in(12) { self.t(";"); }
        let n = match self.r.below(12) { 0 => self.r.below(100), 1 => 0, _ => self.r.below(6) };
        for i in 0..n {
            match self.r.below(6) {
                0 => { let n = self.r.pick(FIELDS); self.t(n); self.t("="); self.exp() }
                1 => { self.t("["); self.exp(); self.t("]"); self.t("="); self.exp() }
                _ if n > 20 => self.number(),
                _ => self.exp(),
            }
            if i + 1 < n || self.r.one_in(4) { let s = if self.r.one_in(6) { ";" } else { "," }; self.t(s); }
        }
        self.t("}");
    }
    fn args(&mut self) {
        match self.r.below(8) {
            0 => self.string(),
            1 => self.table(),
            _ => {
                // The bracket has to be on the line of the function
                while matches!(self.out.last(), Some(b' ' | b'\n' | b'\r')) && !self.r.one_in(40) { self.out.pop(); }
                self.t("(");
                if !self.r.one_in(4) { self.explist(); }
                self.t(")");
            }
        }
    }
    /// something that starts with a name or a parenthesis; `call` whether it may end in a call
    fn prefix(&mut self, call: bool) {
        self.budget -= 1;
        self.depth += 1;
        if self.r.one_in(12) && call { self.t("("); self.exp(); self.t(")"); } else { let n = self.name(); self.t(&n); }
        let n = self.r.below(4);
        for i in 0..n {
            let last = i + 1 == n;
            match self.r.below(5) {
                0 | 1 => { self.t("."); let f = self.r.pick(FIELDS); self.t(f) }
                2 => { self.t("["); self.exp(); self.t("]") }
                3 if call || !last => { self.t(":"); let f = self.r.pick(FIELDS); self.t(f); self.args() }
                _ if call || !last => self.args(),
                _ => { self.t("."); let f = self.r.pick(FIELDS); self.t(f) }
            }
        }
        self.depth -= 1;
    }
    fn func_body(&mut self, method: bool) {
        let locals = self.locals.len();
        let loops = std::mem::take(&mut self.loops);
        if method { self.locals.push("self".into()); }
        self.t("(");
        let n = self.r.below(4);
        for i in 0..n {
            let l = self.new_name();
            self.t(&l);
            self.locals.push(l);
            if i + 1 < n { self.t(","); }
        }
        if self.r.one_in(6) { if n > 0 { self.t(","); } self.t("..."); self.locals.push("arg".into()); }
        self.t(")");
        self.block();
        self.t("end");
        self.locals.truncate(locals);
        self.loops = loops;
    }
    fn block(&mut self) {
        self.depth += 1;
        let locals = self.locals.len();
        let n = if self.depth > 9 { self.r.below(2) } else { self.r.below(6) };
        for _ in 0..n { self.stat(); }
        match self.r.below(12) {
            0 => { self.t("return"); if !self.r.one_in(3) { if self.r.one_in(3) { self.prefix(true); } else { self.explist(); } } if self.r.one_in(3) { self.t(";"); } }
            1 if self.loops > 0 => self.t("break"),
            _ => {}
        }
        self.locals.truncate(locals);
        self.depth -= 1;
    }
    fn stat(&mut self) {
        self.budget -= 1;
        if self.budget < 0 { return; }
        match self.r.below(22) {
            0..=2 => {
                self.t("local");
                let mut names = vec![self.new_name()];
                while self.r.one_in(3) { names.push(self.new_name()); }
                let l = names.join(" , ");
                self.t(&l);
                if !self.r.one_in(4) { self.t("="); self.explist(); }
                self.locals.extend(names);
            }
            3..=6 => { // call statement
                let n = self.name(); self.t(&n);
                if self.r.one_in(2) { let d = self.r.pick(&[".", ":"]); self.t(d); let f = self.r.pick(FIELDS); self.t(f); }
                self.args();
            }
            7..=9 => { self.prefix(false); self.t("="); self.exp(); if self.r.one_in(8) { self.t(","); self.exp(); } }
            10 => {
                let n = 2 + self.r.below(4);
                for i in 0..n { self.prefix(false); if i + 1 < n { self.t(","); } }
                self.t("=");
                self.explist();
            }
            11..=13 => {
                self.t("if"); self.exp(); self.t("then"); self.block();
                while self.r.one_in(3) { self.t("elseif"); self.exp(); self.t("then"); self.block(); }
                if self.r.one_in(2) { self.t("else"); self.block(); }
                self.t("end");
            }
            14 => { self.t("while"); let d = self.depth; self.depth = d.max(11); self.exp(); self.depth = d; self.t("do"); self.loops += 1; self.block(); self.loops -= 1; self.t("end") }
            15 => { self.t("repeat"); self.loops += 1; self.block(); self.loops -= 1; self.t("until"); self.exp() }
            16 => {
                self.t("for"); let v = self.new_name(); self.t(&v); self.t("="); self.exp(); self.t(","); self.exp();
                if self.r.one_in(3) { self.t(","); self.exp(); }
                self.t("do"); self.locals.push(v); self.loops += 1; self.block(); self.loops -= 1; self.locals.pop(); self.t("end")
            }
            17 => {
                self.t("for"); let v = self.new_name(); self.t(&v); let n = self.r.below(4); let mut k = 1; self.locals.push(v);
                for _ in 0..n { self.t(","); let v = self.new_name(); self.t(&v); self.locals.push(v); k += 1; }
                self.t("in"); if self.r.one_in(2) { self.t("pairs(x)") } else { self.explist() }
                self.t("do"); self.loops += 1; self.block(); self.loops -= 1; let l = self.locals.len() - k; self.locals.truncate(l); self.t("end")
            }
            18 => { self.t("do"); self.block(); self.t("end") }
            19 => {
                self.t("function"); let n = self.name(); self.t(&n);
                while self.r.one_in(3) { self.t("."); let f = self.r.pick(FIELDS); self.t(f); }
                let m = self.r.one_in(3);
                if m { self.t(":"); let f = self.r.pick(FIELDS); self.t(f); }
                self.func_body(m);
            }
            20 => { self.t("local function"); let n = self.new_name(); self.t(&n); self.locals.push(n); self.func_body(false) }
            _ => { self.block_of_calls() }
        }
        if self.r.one_in(5) { self.t(";"); }
        if self.r.one_in(2) { self.nl(); }
    }
    fn block_of_calls(&mut self) {
        for _ in 0..self.r.below(5) {
            let s = format!("goal:AddSubGoal( {} , {}, ai:GetDist(TARGET_ENE_0) + {}, \"\\065\", {} )", self.r.below(9999), self.r.below(9999), self.r.below(9), self.r.below(300));
            self.t(&s);
        }
    }
}

/// Programs that go to one of the limits
fn stress(r: &mut Rng) -> String {
    let n = r.below(320);
    let near = |r: &mut Rng, limit: usize| (limit + r.below(7)).saturating_sub(3);
    let list = |n: usize, f: &dyn Fn(usize) -> String, sep: &str| (0..n).map(f).collect::<Vec<_>>().join(sep);
    match r.below(34) {
        0 => { let n = near(r, 200); format!("local {}", list(n, &|i| format!("v{i}"), ",")) }
        1 => { let n = near(r, 200); format!("{} v0=v1", list(n, &|i| format!("local v{i}={i} "), "")) }
        2 => { let n = near(r, 32); format!("local {} function f() return {} end", list(n, &|i| format!("v{i}"), ","), list(n, &|i| format!("v{i}"), ",")) }
        3 => { let n = near(r, 100); format!("function {}({}{}) return v1 end", r.pick(&["f", "a:b"]), list(n, &|i| format!("v{i}"), ","), r.pick(&["", ",..."])) }
        4 => format!("x={}", list(n + 200, &|i| i.to_string(), "+")),
        5 => format!("x={{{}}} y=nil+x z=x.foo", list(n + 200, &|i| i.to_string(), ",")),
        6 => format!("x={{{}}}", list(n, &|i| format!("k{i}={i}"), ",")),
        7 => format!("x={{{}, f()}}", list(n, &|i| i.to_string(), ",")),
        8 => { let n = near(r, 200); format!("x={}1{}", "(".repeat(n), ")".repeat(n)) }
        9 => { let n = near(r, 200); format!("x={}{}", "{".repeat(n), "}".repeat(n)) }
        10 => { let n = near(r, 200); format!("{} {}", "do ".repeat(n), "end ".repeat(n)) }
        11 => { let n = near(r, 200); format!("x={}", list(n, &|_| "a".into(), "..")) }
        12 => { let n = near(r, 200); format!("x={}", list(n, &|_| "a".into(), "^")) }
        13 => { let n = near(r, 200); format!("x={}a", "not ".repeat(n)) }
        14 => { let n = near(r, 200); format!("x={}a", "- ".repeat(n)) }
        15 => { let n = near(r, 100); format!("{} {}", "function f() ".repeat(n * 2), "end ".repeat(n * 2)) }
        16 => { let n = near(r, 100); format!("return {}1{}", "function() return ".repeat(n), " end".repeat(n)) }
        17 => { let n = near(r, 33); format!("while {} do x=1 end", list(n, &|i| format!("a{i}==b"), " and ")) }
        18 => { let n = near(r, 25); format!("while {} do if x then break end end", list(n, &|i| format!("a{i}<b"), " or ")) }
        19 => { let n = near(r, 245); format!("f({})", list(n, &|_| "a".into(), ",")) }
        20 => { let n = near(r, 248); format!("x={}", list(n, &|_| "a".into(), ",")) }
        21 => { let n = near(r, 240); format!("{}=1", list(n, &|_| "a".into(), ",")) }
        22 => { let n = near(r, 240); format!("{}=f()", list(n, &|_| "a.b".into(), ",")) }
        23 => { let n = near(r, 100); format!("x=f{}", "[a".repeat(n) + &"]".repeat(n)) }
        24 => { let n = near(r, 100); format!("x={}a{}", "f(".repeat(n), ")".repeat(n)) }
        25 => { let n = near(r, 240); format!("return {}", list(n, &|i| i.to_string(), ",")) }
        26 => { let n = near(r, 196); format!("for {} in f do end", list(n, &|i| format!("v{i}"), ",")) }
        27 => format!("if a then x=0 {} end", list(n, &|i| format!("elseif b=={i} then x={i}"), " ")),
        28 => { let n = near(r, 250); format!("local a={} x=a==nil y={{[nil]=1}} z=a.b", list(n, &|i| format!("\"s{i}\""), "..x..").replacen("..x..", ",", 0)) }
        29 => { let n = near(r, 258); format!("x={{{}}} y=x+nil z=nil..x w=x.zz", list(n, &|i| format!("{i}.5"), ",")) }
        30 => format!("local {} ={}", list(n % 200 + 1, &|i| format!("v{i}"), ","), list(r.below(60) + 1, &|i| i.to_string(), ",")),
        31 => { let n = r.below(1200); format!("{} \"unfinished", "x".repeat(n)) }
        32 => { let n = r.below(1200); format!("x={} y", format!("\"{}\"", "q".repeat(n))) }
        _ => format!("t={{{}}}", list(n, &|i| if i % 3 == 0 { format!("k{i}={i}") } else if i % 7 == 0 { "f()".into() } else { format!("a.b{i}") }, ",")),
    }
}

const TOKENS: &[&[u8]] = &[b"and", b"break", b"do", b"else", b"elseif", b"end", b"false", b"for", b"function", b"if", b"in", b"local", b"nil", b"not", b"or", b"repeat", b"return", b"then", b"true", b"until", b"while", b"a", b"b", b"..", b"...", b"==", b">=", b"<=", b"~=", b"12", b"\"s\"", b"+", b"-", b"*", b"/", b"^", b"=", b"<", b">", b"(", b")", b"{", b"}", b"[", b"]", b";", b":", b",", b".", b"~", b"%", b"#", b"!", b"\n", b"--", b"--[[", b"]]", b"[[", b"'", b"\"", b"\\", b"1..2", b"3e", b"1.2.3", b"0x1", b"\\999", b"\x01", b"\x00", b"\x7f", b"\x80", b"\x83\x5c", b"\r\n", b"&", b"$", b"@", b"`"];

fn mutate(r: &mut Rng, s: &mut Vec<u8>) {
    for _ in 0..1 + r.below(3) {
        if s.is_empty() { return; }
        let at = r.below(s.len());
        let word = |s: &[u8], at: usize| {
            let c = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
            let mut a = at; let mut e = at + 1;
            if c(s[at]) { while a > 0 && c(s[a - 1]) { a -= 1; } while e < s.len() && c(s[e]) { e += 1; } }
            a..e
        };
        match r.below(9) {
            0 => s.truncate(at),
            1 => { let w = word(s, at); s.drain(w); }
            2 => { let w = word(s, at); let t = TOKENS[r.below(TOKENS.len())]; s.splice(w, t.iter().copied()); }
            3 => { let w = word(s, at); let t = s[w.clone()].to_vec(); s.splice(w.end..w.end, [b" ", &t[..]].concat()); }
            4 => { let t = [b" ", TOKENS[r.below(TOKENS.len())], b" "].concat(); let w = word(s, at); s.splice(w.start..w.start, t); }
            5 => { s[at] = r.next() as u8; }
            6 => { let e = (at + r.below(60)).min(s.len()); s.drain(at..e); }
            7 => { let e = (at + r.below(60)).min(s.len()); let t = s[at..e].to_vec(); let to = r.below(s.len()); s.splice(to..to, t); }
            _ => { let to = r.below(s.len()); let (a, b) = (word(s, at), word(s, to)); let t = s[a].to_vec(); s.splice(b, t); }
        }
    }
}

pub fn program(r: &mut Rng) -> Vec<u8> {
    let kind = r.below(20);
    let mut s = match kind {
        0 | 1 => stress(r).into_bytes(),
        2 => { let n = r.below(40); let mut v = vec![]; for _ in 0..n { v.extend(TOKENS[r.below(TOKENS.len())]); if !r.one_in(6) { v.push(b' '); } } v }
        _ => {
            let size = [30, 100, 300, 1000, 5000][r.below(5)];
            let mut g = G { depth: 0, out: vec![], locals: vec![], loops: 0, budget: size, eol: if r.one_in(3) { "\r\n" } else { "\n" }, lines: [8, 40, 1000][r.below(3)], r };
            if g.r.one_in(30) { g.s("#!lua -x\n"); }
            for _ in 0..1 + g.r.below(12) { g.stat(); }
            if g.r.one_in(6) { g.t("return"); g.explist(); }
            g.out
        }
    };
    if s.first() == Some(&0x1B) { s.clear(); }
    if kind > 2 && r.one_in(3) || r.one_in(20) { mutate(r, &mut s); }
    if s.first() == Some(&0x1B) { s[0] = b' '; }
    s
}

pub fn generate(seed: u64, count: usize, f: &mut impl Write) {
    let mut r = Rng::new(seed);
    for i in 0..count {
        let s = program(&mut r);
        let name = match r.below(12) {
            0 => format!("@{}.lua", "n".repeat(r.below(100))).into_bytes(),
            1 => format!("={}", "e".repeat(r.below(100))).into_bytes(),
            2 => format!("{}{}", "s".repeat(r.below(80)), ["", "\nx", "\0abc"][r.below(3)]).into_bytes(),
            3 => s.iter().copied().take(200).collect(),
            _ => format!("@{i}_battle.lua").into_bytes(),
        };
        put(f, &s, &name);
    }
}

/// Sources around the limits that take a lot of code
pub fn big(f: &mut impl Write) {
    let list = |a: usize, n: usize, t: &dyn Fn(usize) -> String| (a..a + n).map(t).collect::<String>();
    let mut all: Vec<String> = vec![];
    for n in [262140usize, 262141, 262142, 262143, 262144, 262145, 262146] {
        all.push(format!("x={{{}}}", list(0, n, &|_| "a,".into())));
        all.push(format!("x={{{}}}", list(0, n, &|_| "a,".into()).trim_end_matches(',')));
        all.push(format!("x={{{}f()}}", list(0, n - 1, &|_| "a,".into())));
        all.push(list(0, n - 2, &|i| format!("x={i} ")) + "y=1");
        all.push(list(0, n - 1, &|i| format!("x={i} ")));
        all.push(list(0, n, &|i| format!("x={i}.5 ")));
        all.push(list(0, n - 2, &|_| "x=function()end ".into()));
        all.push(list(0, n, &|_| "x=function()end ".into()));
    }
    for n in 65530..65542usize {
        for (a, b) in [("if a then ", " end"), ("if a then ", " else y=1 end"), ("while a do ", " end"), ("while 1 do ", " end"), ("repeat ", " until a"),
            ("for i=1,2 do ", " end"), ("for i in f do ", " end"), ("while a do if b then break end ", " end"), ("if a then else ", " end"), ("if a and b or c then ", " end")] {
            all.push(format!("{a}{}{b}", list(0, n, &|_| "x=y ".into())));
            all.push(format!("{a}{}local z{b}", list(0, n, &|_| "x=y ".into())));
        }
    }
    for n in [100usize, 1000, 5000, 20000] {
        all.push(format!("if a then x=1 {}end", list(0, n, &|i| format!("elseif b=={i} then x={i} "))));
        all.push(format!("while a do {}end", list(0, n, &|_| "if b then break end ".into())));
        all.push(format!("x=a{}", list(0, n, &|_| " and b".into())));
        all.push(format!("x=a{}", list(0, n, &|_| " or b".into())));
        all.push(format!("if a{} then x=1 end", list(0, n, &|i| format!(" or b=={i}"))));
        all.push(format!("if a{} then x=1 end", list(0, n, &|i| format!(" and b=={i}"))));
        all.push(format!("x=a{}", list(0, n, &|i| format!("{}b=={i}", if i % 3 == 0 { " and " } else { " or " }))));
        all.push(format!("x=a{}", list(0, n, &|i| format!("{}(b or c<{i})", if i % 3 == 0 { " and " } else { " or not " }))));
        all.push(format!("x=a{}", list(0, n, &|i| format!("+{i}"))));
        all.push(format!("x=a{}", list(0, n, &|i| format!(".b{i}"))));
        all.push(format!("x=a{}", list(0, n, &|i| format!("[{i}]"))));
        all.push(format!("x=a{}", list(0, n, &|i| format!("({i})"))));
        all.push(format!("x=a{}", list(0, n, &|i| format!(":b({i})"))));
        all.push(format!("x={{{}}}", list(0, n, &|i| format!("[{i}]=a{i},b{i}=1,{i},"))));
        all.push(format!("x=\"{}\"", list(0, n, &|i| format!("\\{:03}", i % 256))));
        all.push(format!("x=[[{}]]", list(0, n, &|i| format!("{i}\n"))));
        all.push(format!("{}x=y", list(0, n, &|_| "\n".into())));
        all.push(format!("{}z=y", list(0, n, &|_| "local a,b,c=1 do local d=b end do ".into())));
        if n < 3000 { all.push(format!("local t,u,v; {}=1", list(0, n, &|i| ["t.x,", "u,", "t[u],", "v,", "g,", "u[t],"][i * 7 % 6].into()) + "g")); }
        if n < 3000 { all.push(format!("local t,u,v; {}", list(0, 40, &|i| ["t.x,", "u,", "t[u],", "v,", "g,", "u[t],", "v[1],"][i * i % 7].into()) + "g=1")); }
    }
    for s in all { put(f, s.as_bytes(), b"@big.lua"); }
}

/// Damaged versions of the scripts of the fixtures and of Lua's test folder
pub fn scripts(seed: u64, count: usize, f: &mut impl Write) {
    let cases: serde_json::Value = serde_json::from_slice(&std::fs::read("/home/user/wt/lua-compiler/tauri/crates/sb-lua/tests/fixtures/lua50_compiler/cases.json").unwrap()).unwrap();
    let mut base: Vec<Vec<u8>> = vec![];
    for (i, c) in cases["scripts"].as_array().unwrap().iter().enumerate() { if i % 5 < 2 { for _ in 0..4 { base.push(sb_io::encoding::encode_shift_jis(c["source"].as_str().unwrap())); } } }
    for d in std::fs::read_dir("/home/user/lua-ref/lua-5.0.2/test").unwrap() { let p = d.unwrap().path(); if p.extension().is_some_and(|e| e == "lua") { base.push(std::fs::read(p).unwrap()); } }
    let mut small = vec![];
    for g in ["statements", "expressions", "tables", "functions", "lines", "japanese", "errors"] { for c in cases[g].as_array().unwrap() { small.push(sb_io::encoding::encode_shift_jis(c["source"].as_str().unwrap())); } }
    let mut r = Rng::new(seed);
    for i in 0..count {
        let mut s = match i % 3 {
            0 => base[r.below(base.len())].clone(),
            // several small ones one after the other
            1 => { let mut s = vec![]; for _ in 0..1 + r.below(8) { s.extend(&small[r.below(small.len())]); s.push(b"\n ; \r"[r.below(5)]); } s }
            _ => { let mut s = small[r.below(small.len())].clone(); if r.one_in(3) { s.extend(b"\n"); s.extend(&small[r.below(small.len())]); } s }
        };
        for _ in 0..1 + r.below(2) { mutate(&mut r, &mut s); }
        if s.first() == Some(&0x1B) { s[0] = b' '; }
        put(f, &s, format!("@{i}.lua").as_bytes());
    }
}
