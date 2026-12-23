// generate <out dir> <count> <seed> [--size n]: random Lua 5.1 programs in different styles
use std::fmt::Write;
use tools::rng::Rng;

struct Gen {
    r: Rng,
    out: String,
    indent: usize,
    /// Names of the visible locals of all functions, with the function level
    locals: Vec<(String, usize)>,
    level: usize,
    counter: usize,
    vararg: Vec<bool>,
    saved_loops: Vec<usize>,
    loops: usize,
    budget: i32,
    style: usize,
    /// Without what the C# mostly fails for
    tame: bool,
    mild: bool,
    function_locals: Vec<usize>,
    up_values: Vec<std::collections::HashSet<String>>,
}

const GLOBALS: [&str; 16] = ["g", "print", "math", "string", "TARGET_ENE_0", "TRUE", "FALSE", "c_Style", "HAND_RIGHT", "x", "Flag", "g_paramHkbState", "_G", "INVALID", "env", "act"];
const FIELDS: [&str; 11] = ["x", "y", "name", "IsEnable", "AddSubGoal", "floor", "n", "Act01", "end_", "Next", "stateId"];
const STRINGS: [&str; 24] = ["\\129", "a\\255b", "\\133\\001x", "\\000", "\\160\\253\\128", "\\r\\v\\f", "W_Idle", "IndexDodge",
    "", "a", "Attack", "x y", "\\n", "\\\"q\\\"", "\\\\", "\\t", "and", "日本語", "前進する", "ソ連", "it's", "\\1\\200", "%d-%s", "12"];
const NUMBERS: [&str; 22] = ["0", "1", "2", "3", "-1", "10", "100", "0.5", "3.14159", "1e10", "1e100", "123456789", "1e15", "1e16", "0.1", "0.001", "0.00001", "360", "9999999999", "1.5e-7", "2147483648", "65535"];

impl Gen {
    fn line(&mut self, text: &str) {
        for _ in 0..self.indent {
            self.out.push_str("    ");
        }
        self.out.push_str(text);
        self.out.push('\n');
    }

    fn name(&mut self) -> String {
        self.counter += 1;
        let base = self.r.pick(&["a", "b", "dist", "rnd", "hp", "tmp", "act", "i", "val"]);
        if self.r.chance(15) { base.to_string() } else { format!("{base}{}", self.counter) }
    }

    fn declare(&mut self, name: String) {
        self.locals.push((name, self.level));
        *self.function_locals.last_mut().unwrap() += 1;
    }

    fn can_declare(&self, n: usize) -> bool {
        self.function_locals.last().unwrap() + n < 150
    }

    fn local(&mut self) -> Option<String> {
        if self.locals.is_empty() {
            return None;
        }
        // Prefer the latest
        let n = self.locals.len();
        let i = if self.r.chance(70) { n - 1 - self.r.below(n.min(6)) } else { self.r.below(n) };
        let name = self.locals[i].0.clone();
        let level = self.locals.iter().rev().find(|l| l.0 == name).unwrap().1;
        if level != self.level {
            // An up-value of this function and those between
            for up in &mut self.up_values[level..] {
                if !up.contains(&name) && up.len() >= 28 {
                    return None;
                }
            }
            for up in &mut self.up_values[level..] {
                up.insert(name.clone());
            }
        }
        Some(name)
    }

    fn atom(&mut self) -> String {
        match self.r.below(if self.mild { 10 } else { 12 }) {
            0..=5 => self.local().unwrap_or_else(|| self.r.pick(&GLOBALS).to_string()),
            6 => self.r.pick(&GLOBALS).to_string(),
            7 | 8 => {
                if self.r.chance(60) { self.r.below(40).to_string() } else { self.r.pick(&NUMBERS).to_string() }
            }
            9 => format!("\"{}\"", self.r.pick(&STRINGS)),
            10 => self.r.pick(&["nil", "true", "false"]).to_string(),
            _ => format!("K{}", self.r.below(400)),
        }
    }

    fn prefix(&mut self, depth: usize) -> String {
        let mut s = match self.r.below(5) {
            0..=2 => self.local().unwrap_or_else(|| "ai".into()),
            3 => self.r.pick(&GLOBALS).to_string(),
            _ if depth > 0 => format!("({})", self.expr(depth - 1)),
            _ => "ai".into(),
        };
        for _ in 0..self.r.below(3) {
            if self.r.chance(70) {
                let _ = write!(s, ".{}", self.r.pick(&FIELDS));
            } else {
                let index = self.expr(depth.saturating_sub(1).min(1));
                let _ = write!(s, "[{index}]");
            }
        }
        s
    }

    fn call(&mut self, depth: usize) -> String {
        let mut s = self.prefix(depth);
        if s.starts_with('(') {
            s = format!("f{}", s); // never ambiguous with the line before
        }
        if self.r.chance(45) {
            let _ = write!(s, ":{}", self.r.pick(&FIELDS));
        }
        let args = self.list(depth.saturating_sub(1), 5);
        let _ = write!(s, "({args})");
        s
    }

    fn list(&mut self, depth: usize, max: usize) -> String {
        let n = self.r.below(max);
        (0..n).map(|_| self.expr(depth)).collect::<Vec<_>>().join(", ")
    }

    fn table(&mut self, depth: usize) -> String {
        let n = match self.r.below(20) {
            0..=4 => 0,
            5..=17 => self.r.below(6),
            18 => 30 + self.r.below(8),
            _ => 62 + self.r.below(70),
        };
        let style = self.r.below(4);
        let items: Vec<_> = (0..n)
            .map(|_| match if style == 3 { self.r.below(3) } else { style } {
                0 => self.expr(depth.saturating_sub(1)),
                1 => format!("{} = {}", self.r.pick(&FIELDS), self.expr(depth.saturating_sub(1))),
                _ => format!("[{}] = {}", self.expr(0), self.expr(depth.saturating_sub(1))),
            })
            .collect();
        let mut s = items.join(", ");
        if n > 0 && self.r.chance(15) {
            let call = self.call(1);
            let _ = write!(s, ", {call}");
        }
        format!("{{{s}}}")
    }

    fn compare(&mut self, depth: usize) -> String {
        let op = self.r.pick(&["==", "~=", "<", "<=", ">", ">="]);
        format!("{} {op} {}", self.arith(depth.saturating_sub(1)), self.arith(depth.saturating_sub(1)))
    }

    fn arith(&mut self, depth: usize) -> String {
        if depth == 0 || self.r.chance(45) {
            return if self.r.chance(30) { self.call(depth) } else { self.atom() };
        }
        let op = self.r.pick(&["+", "-", "*", "/", "^", "..", "+", "-", "*", "%"]);
        let (a, b) = (self.arith(depth - 1), self.arith(depth - 1));
        match self.r.below(5) {
            0 => format!("({a}) {op} {b}"),
            1 => format!("{a} {op} ({b})"),
            2 => format!("({a} {op} {b})"),
            _ => format!("{a} {op} {b}"),
        }
    }

    fn cond(&mut self, depth: usize) -> String {
        let depth = if self.mild { 0 } else { depth };
        if self.tame && depth == 0 {
            let name = self.local().unwrap_or_else(|| "ai".into());
            return match self.r.below(4) {
                0 => name,
                1 => format!("not {name}"),
                2 => format!("{name}:{}()", self.r.pick(&FIELDS)),
                _ => format!("{name} {} {}", self.r.pick(&["==", "~=", "<", "<=", ">", ">="]), self.arith(1)),
            };
        }
        match self.r.below(if depth == 0 { 6 } else { 12 }) {
            0..=2 => self.compare(depth),
            3 => self.call(1),
            4 => self.atom(),
            5 => format!("not {}", self.atom()),
            6 | 7 => format!("{} and {}", self.cond(depth - 1), self.cond(depth - 1)),
            8 | 9 => format!("{} or {}", self.cond(depth - 1), self.cond(depth - 1)),
            10 => format!("({} or {}) and {}", self.cond(depth - 1), self.cond(depth - 1), self.cond(depth - 1)),
            _ => format!("not ({})", self.cond(depth - 1)),
        }
    }

    fn expr(&mut self, depth: usize) -> String {
        if depth == 0 {
            return self.atom();
        }
        if !self.mild && *self.vararg.last().unwrap_or(&true) && self.r.chance(4) {
            return "...".into();
        }
        match self.r.below(24) {
            0..=6 => self.atom(),
            7..=10 => self.call(depth - 1),
            11..=14 => self.arith(depth),
            15 => self.table(depth - 1),
            16 => self.prefix(depth - 1),
            17 => format!("{}{}", self.r.pick(&["-", "#"]), self.atom()),
            18 => format!("not {}", self.atom()),
            19 | 20 if !self.tame => self.cond(depth.min(2)),
            21 if !self.tame => format!("({})", self.cond(1)),
            22 if !self.tame => format!("{} and {} or {}", self.cond(1), self.atom(), self.atom()),
            _ if self.budget > 10 && self.level < 5 => self.function_value(),
            _ => self.atom(),
        }
    }

    fn function_value(&mut self) -> String {
        let out = std::mem::take(&mut self.out);
        let params = self.enter();
        self.budget -= 5;
        self.block(3);
        self.leave();
        let body = std::mem::replace(&mut self.out, out);
        let mut s = format!("function({params})\n{body}");
        for _ in 0..self.indent {
            s.push_str("    ");
        }
        s + "end"
    }

    /// Begins a function. Returns its parameters.
    fn enter(&mut self) -> String {
        self.saved_loops.push(std::mem::take(&mut self.loops));
        self.level += 1;
        self.indent += 1;
        self.function_locals.push(0);
        self.up_values.push(Default::default());
        let mut params: Vec<_> = (0..self.r.below(5)).map(|_| self.name()).collect();
        for p in params.clone() {
            self.declare(p);
        }
        let vararg = !self.mild && self.r.chance(if self.tame { 1 } else { 8 });
        self.vararg.push(vararg);
        if vararg {
            params.push("...".into());
        }
        params.join(", ")
    }

    fn leave(&mut self) {
        self.loops = self.saved_loops.pop().unwrap();
        self.locals.retain(|l| l.1 < self.level);
        self.level -= 1;
        self.indent -= 1;
        self.function_locals.pop();
        self.up_values.pop();
        self.vararg.pop();
    }

    fn scoped(&mut self, f: impl FnOnce(&mut Self)) {
        let (n, count) = (self.locals.len(), *self.function_locals.last().unwrap());
        self.indent += 1;
        f(self);
        self.indent -= 1;
        self.locals.truncate(n);
        *self.function_locals.last_mut().unwrap() = count;
    }

    fn block(&mut self, max: usize) {
        let n = self.r.below(max + 1);
        for _ in 0..n {
            if self.budget <= 0 {
                return;
            }
            self.statement();
        }
        if self.r.chance(if self.mild { 4 } else { 12 }) {
            self.last_statement();
        }
    }

    fn last_statement(&mut self) {
        if self.loops > 0 && (self.tame || self.r.chance(60)) {
            self.line("break");
        } else if self.r.chance(30) {
            let call = self.call(2);
            self.line(&format!("return {call}"));
        } else {
            let list = self.list(2, 4);
            self.line(&format!("return {list}"));
        }
    }

    fn loop_body(&mut self, max: usize, f: impl FnOnce(&mut Self)) {
        self.scoped(|g| {
            f(g);
            g.loops += 1;
            if g.mild {
                let call = g.call(1);
                g.line(&call);
            }
            g.block(max);
            g.loops -= 1;
        });
    }

    fn target(&mut self) -> String {
        match self.r.below(6) {
            0..=2 => self.local().unwrap_or_else(|| "g".into()),
            3 => self.r.pick(&GLOBALS).to_string(),
            _ => {
                let base = self.local().unwrap_or_else(|| "ai".into());
                if self.r.chance(60) {
                    format!("{base}.{}", self.r.pick(&FIELDS))
                } else {
                    let index = self.expr(1);
                    format!("{base}[{index}]")
                }
            }
        }
    }

    fn statement(&mut self) {
        self.budget -= 1;
        let control = [10, 35, 15, 25][self.style % 4];
        if self.r.chance(control) {
            return self.control();
        }
        match self.r.below(20) {
            0..=5 if self.can_declare(4) => {
                let n = if self.r.chance(80) { 1 } else { 1 + self.r.below(4) };
                let names: Vec<_> = (0..n).map(|_| self.name()).collect();
                let values = match self.r.below(10) {
                    0 => String::new(),
                    1 => format!(" = {}", self.call(2)),
                    _ if n == 1 => format!(" = {}", self.expr(3)),
                    _ => format!(" = {}", (0..n).map(|_| self.expr(2)).collect::<Vec<_>>().join(", ")),
                };
                self.line(&format!("local {}{values}", names.join(", ")));
                names.into_iter().for_each(|n| self.declare(n));
            }
            6..=9 => {
                let (target, value) = (self.target(), self.expr(3));
                self.line(&format!("{target} = {value}"));
            }
            10 => {
                let n = 2 + self.r.below(2);
                let targets: Vec<_> = (0..n).map(|_| self.target()).collect();
                let m = if self.r.chance(70) { n } else { 1 + self.r.below(4) };
                let values: Vec<_> = (0..m).map(|_| self.expr(2)).collect();
                self.line(&format!("{} = {}", targets.join(", "), values.join(", ")));
            }
            11 if self.level < 5 && self.can_declare(1) => {
                let name = self.name();
                self.declare(name.clone());
                let out = std::mem::take(&mut self.out);
                let params = self.enter();
                self.block(5);
                self.leave();
                let body = std::mem::replace(&mut self.out, out);
                self.line(&format!("local function {name}({params})"));
                self.out.push_str(&body);
                self.line("end");
            }
            12 if self.level < 4 => {
                let field = self.r.pick(&FIELDS);
                let name = match self.r.below(3) {
                    0 => format!("F{}", self.r.below(100)),
                    1 => format!("Tbl.{field}"),
                    _ => format!("Tbl:{field}"),
                };
                let out = std::mem::take(&mut self.out);
                let params = self.enter();
                if name.contains(':') {
                    self.declare("self".into());
                }
                self.block(6);
                self.leave();
                let body = std::mem::replace(&mut self.out, out);
                self.line(&format!("function {name}({params})"));
                self.out.push_str(&body);
                self.line("end");
            }
            _ => {
                let call = self.call(3);
                self.line(&call);
            }
        }
    }

    fn control(&mut self) {
        match self.r.below(20) {
            0..=9 => {
                let cond = self.cond(2);
                self.line(&format!("if {cond} then"));
                self.scoped(|g| g.block(4));
                if self.r.chance(25) {
                    for _ in 0..1 + self.r.below(4) {
                        let cond = self.cond(1);
                        self.line(&format!("elseif {cond} then"));
                        self.scoped(|g| g.block(3));
                    }
                }
                if self.r.chance(40) {
                    self.line("else");
                    self.scoped(|g| g.block(4));
                }
                self.line("end");
            }
            10 | 11 => {
                let cond = if !self.tame && self.r.chance(20) { "true".into() } else { self.cond(if self.tame { 0 } else { 2 }) };
                self.line(&format!("while {cond} do"));
                self.loop_body(5, |_| {});
                self.line("end");
            }
            12 | 13 if !self.tame || !self.mild && self.r.chance(20) => {
                self.line("repeat");
                self.loop_body(5, |_| {});
                let cond = if self.tame { self.compare(1) } else { self.cond(2) };
                self.line(&format!("until {cond}"));
            }
            14..=16 if self.can_declare(5) => {
                let name = self.name();
                let (a, b) = (self.expr(1), self.expr(2));
                let step = if self.r.chance(30) { format!(", {}", self.expr(1)) } else { String::new() };
                self.line(&format!("for {name} = {a}, {b}{step} do"));
                self.loop_body(5, |g| (0..3).for_each(|i| g.declare(if i == 0 { name.clone() } else { "x".into() })));
                self.line("end");
            }
            17 | 18 if self.can_declare(6) => {
                let names: Vec<_> = (0..1 + self.r.below(3)).map(|_| self.name()).collect();
                let values = if self.r.chance(70) {
                    format!("{}({})", self.r.pick(&["pairs", "ipairs"]), self.expr(1))
                } else {
                    (0..1 + self.r.below(3)).map(|_| self.expr(1)).collect::<Vec<_>>().join(", ")
                };
                self.line(&format!("for {} in {values} do", names.join(", ")));
                self.loop_body(5, |g| names.into_iter().for_each(|n| g.declare(n)));
                self.line("end");
            }
            _ => {
                self.line("do");
                self.scoped(|g| g.block(4));
                self.line("end");
            }
        }
    }

    /// The behaviour scripts of characters
    fn behavior_script(&mut self) {
        for (n, v) in [("TRUE", "1"), ("FALSE", "0"), ("INVALID", "-1")] {
            self.line(&format!("{n} = {v}"));
        }
        for _ in 0..1 + self.r.below(8) {
            let base = self.r.pick(&["Idle", "Move", "AttackRight", "Dodge", "GuardStart", "FallLoop", "Throw", "ItemUse"]);
            let kind = self.r.pick(&["_onUpdate", "_onActivate", "_onDeactivate", "ExecCheck", "_Upper_onUpdate", "CommonFunction"]);
            let params = match kind {
                "ExecCheck" => "",
                "CommonFunction" => "blend_type, turn_type, r1",
                _ => self.r.pick(&["self", "", "self, dt"]),
            };
            self.line(&format!("function {base}{kind}({params})"));
            self.level += 1;
            self.indent += 1;
            self.function_locals.push(0);
            self.up_values.push(Default::default());
            self.vararg.push(false);
            params.split(", ").filter(|p| !p.is_empty()).for_each(|p| self.declare(p.into()));
            for _ in 0..self.r.below(5) {
                self.behavior_statement(2);
            }
            if self.r.chance(30) {
                self.statement();
            }
            if self.r.chance(50) {
                let result = self.r.pick(&["TRUE", "FALSE", "true", "false", "0"]);
                self.line(&format!("return {result}"));
            }
            self.locals.retain(|l| l.1 < self.level);
            self.level -= 1;
            self.indent -= 1;
            self.function_locals.pop();
            self.up_values.pop();
            self.vararg.pop();
            self.line("end");
        }
    }

    fn behavior_value(&mut self) -> String {
        let n = self.r.below(2000);
        match self.r.below(8) {
            0 => format!("env({n})"),
            1 => format!("env({n}, {})", self.r.below(9)),
            2 => format!("env({n}, ACTION_ARM_{})", self.r.pick(&["R1", "L1", "ROLLING"])),
            3 => format!("hkbGetVariable(\"{}\")", self.r.pick(&["MoveSpeedLevel", "IndexDodge", "移動"])),
            4 => format!("GetVariable(\"MoveAngle\") / {}", 1 + self.r.below(180)),
            5 => self.local().unwrap_or_else(|| "c_HasActionRequest".into()),
            6 => format!("IsNodeActive(\"{}\")", self.r.pick(&["Idle", "Move LayerGenerator"])),
            _ => self.r.pick(&["g_dodgeAngle", "c_Style", "g_stateId", "HAND_BOTH"]).to_string(),
        }
    }

    fn behavior_condition(&mut self) -> String {
        let one = |g: &mut Self| {
            let value = g.behavior_value();
            match g.r.below(7) {
                0 | 1 => format!("{value} == TRUE"),
                2 => format!("{value} == FALSE"),
                3 => format!("{value} {} {}", g.r.pick(&["<", ">", "<=", ">=", "==", "~="]), g.r.below(100)),
                4 => format!("{} {} {value}", g.r.below(100), g.r.pick(&["<", ">", "<=", ">=", "==", "~="])),
                5 => format!("not {value}").replace(" / ", " == "),
                _ => format!("{value} {} {}", g.r.pick(&["==", "~="]), g.r.pick(&["true", "false", "nil", "HAND_LEFT"])),
            }
        };
        let n = [1, 1, 1, 2, 2, 3, 6][self.r.below(7)];
        let mut s = one(self);
        for _ in 1..n {
            let op = self.r.pick(&["and", "or"]);
            let next = one(self);
            s = if self.r.chance(20) { format!("({s}) {op} {next}") } else { format!("{s} {op} {next}") };
        }
        s
    }

    fn behavior_statement(&mut self, depth: usize) {
        self.budget -= 1;
        match self.r.below(12) {
            0..=4 if depth > 0 => {
                let n = if self.r.chance(15) { 5 + self.r.below(20) } else { 1 + self.r.below(4) };
                for i in 0..n {
                    let condition = self.behavior_condition();
                    self.line(&format!("{} {condition} then", if i == 0 { "if" } else { "elseif" }));
                    self.scoped(|g| {
                        for _ in 0..1 + g.r.below(3) {
                            g.behavior_statement(depth - 1);
                        }
                        if g.r.chance(30) {
                            let result = g.r.pick(&["", " TRUE", " FALSE", " true"]);
                            g.line(&format!("return{result}"));
                        }
                    });
                }
                if self.r.chance(40) {
                    self.line("else");
                    self.scoped(|g| g.behavior_statement(depth - 1));
                }
                self.line("end");
            }
            5 | 6 if self.can_declare(1) => {
                let (name, value) = (self.name(), self.behavior_value());
                self.line(&format!("local {name} = {value}"));
                self.declare(name);
            }
            7 => {
                let value = self.behavior_value();
                self.line(&format!("SetVariable(\"MoveSpeedLevelReal\", {value})"));
            }
            8 => {
                let value = self.behavior_value();
                self.line(&format!("g_stateId = {value}"));
            }
            9 => {
                let (a, b) = (self.behavior_value(), self.behavior_value());
                self.line(&format!("ExecEventAllBody({a}, {b}, FALSE)"));
            }
            _ => {
                let value = self.behavior_value();
                let id = 9000 + self.r.below(200);
                self.line(&format!("act({id}, {value})"));
            }
        }
    }

    /// A script like those of the games' AI
    fn ai_script(&mut self) {
        let id = 100000 + self.r.below(900000);
        self.line(&format!("REGISTER_GOAL(GOAL_Enemy{id}_Battle, \"Enemy{id}Battle\")"));
        if self.r.chance(50) {
            self.line(&format!("REGISTER_GOAL_NO_UPDATE(GOAL_Enemy{id}_Battle, true)"));
        }
        self.line(&format!("Goal{id} = {{}}"));
        for f in ["Battle_Activate", "Battle_Update", "Battle_Terminate", "Battle_Interupt", "PlanAfter"] {
            if self.r.chance(30) {
                continue;
            }
            self.line(&format!("function Enemy{id}{f}(ai, goal)"));
            self.level += 1;
            self.indent += 1;
            self.function_locals.push(0);
            self.up_values.push(Default::default());
            self.vararg.push(false);
            self.declare("ai".into());
            self.declare("goal".into());
            for (n, v) in [
                ("actPerArr", "{}"), ("actFuncArr", "{}"), ("hprate", "ai:GetHpRate(TARGET_SELF)"),
                ("fate", "ai:GetRandam_Int(1, 100)"), ("distToEne", "ai:GetDist(TARGET_ENE_0)"),
            ] {
                self.line(&format!("local {n} = {v}"));
                self.declare(n.into());
            }
            let n = 1 + self.r.below(6);
            for i in 0..n {
                let d = self.r.below(10);
                let op = self.r.pick(&["<", ">=", "<=", ">"]);
                self.line(&format!("{} distToEne {op} {d} then", if i == 0 { "if" } else { "elseif" }));
                self.scoped(|g| {
                    for k in 1..1 + g.r.below(6) {
                        let v = g.r.below(100);
                        g.line(&format!("actPerArr[{k}] = {v}"));
                    }
                    if g.r.chance(40) {
                        g.block(3);
                    }
                });
            }
            if self.r.chance(60) {
                self.line("else");
                self.scoped(|g| {
                    let d = g.r.below(50) as f64 / 10.0;
                    g.line(&format!("goal:AddSubGoal(GOAL_COMMON_ApproachTarget, 5, TARGET_ENE_0, {d}, TARGET_SELF, true, -1)"));
                });
            }
            self.line("end");
            self.line(&format!("actFuncArr[1] = REGIST_FUNC(ai, goal, Enemy{id}_Act01)"));
            for _ in 0..self.r.below(6) {
                self.statement();
            }
            if self.r.chance(50) {
                self.line("return GOAL_RESULT_Continue");
            }
            self.locals.retain(|l| l.1 < self.level);
            self.level -= 1;
            self.indent -= 1;
            self.function_locals.pop();
            self.up_values.pop();
            self.vararg.pop();
            self.line("end");
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let count: usize = args[2].parse().unwrap();
    let seed: u64 = args[3].parse().unwrap();
    let size: Option<i32> = args.iter().position(|a| a == "--size").map(|i| args[i + 1].parse().unwrap());
    std::fs::create_dir_all(&args[1]).unwrap();
    for i in 0..count {
        let mut r = Rng::new(seed * 1_000_000 + i as u64);
        let budget = size.unwrap_or_else(|| [6, 15, 40, 100, 200][r.below(5)]);
        let scripts = args.iter().any(|a| a == "--scripts");
        let style = if scripts { 4 + r.below(3) } else { r.below(7) };
        let mild = args.iter().any(|a| a == "--mild");
        let tame = r.chance(65) || mild;
        let mut g = Gen {
            r, out: String::new(), indent: 0, locals: vec![], level: 0, counter: 0, vararg: vec![], saved_loops: vec![], loops: 0,
            budget, style, tame, mild, function_locals: vec![0], up_values: vec![],
        };
        if style == 4 {
            g.ai_script();
        }
        if style > 4 {
            g.behavior_script();
            g.budget = if scripts { 0 } else { g.budget / 4 };
        }
        while g.budget > 0 {
            g.statement();
        }
        if g.r.chance(20) {
            g.last_statement();
        }
        let bytes = &g.out;
        std::fs::write(format!("{}/r{seed}_{i:05}.lua", args[1]), bytes).unwrap();
    }
}
