undef $/; $_ = <STDIN>;
s{// generate <out dir>.*?\n}{// generate <out dir> <count> <seed> [--size n] [--mild]: random Lua 5.1 programs in different styles\n};
s{const GLOBALS: \[&str; 14\] = .*?;}{const GLOBALS: [&str; 16] = ["g", "print", "math", "string", "TARGET_ENE_0", "TRUE", "FALSE", "c_Style", "HAND_RIGHT", "x", "Flag", "g_paramHkbState", "_G", "INVALID", "env", "act"];}s;
s{const FIELDS: \[&str; 10\] = .*?;}{const FIELDS: [&str; 11] = ["x", "y", "name", "IsEnable", "AddSubGoal", "floor", "n", "Act01", "end_", "Next", "stateId"];}s;
s{const STRINGS: \[&str; 22\] = \[.*?\];}{const STRINGS: [&str; 24] = ["\\\\129", "a\\\\255b", "\\\\133\\\\001x", "\\\\000", "\\\\160\\\\253\\\\128", "\\\\r\\\\v\\\\f", "W_Idle", "IndexDodge",
    "", "a", "Attack", "x y", "\\\\n", "\\\\\\"q\\\\\\"", "\\\\\\\\", "\\\\t", "and", "日本語", "前進する", "ソ連", "it's", "\\\\1\\\\200", "%d-%s", "12"];}s;
s{pick\(&\["\+", "-", "\*", "/", "\^", "\.\.", "\+", "-", "\*"\]\)}{pick(&["+", "-", "*", "/", "^", "..", "+", "-", "*", "%"])};
s{17 => format!\("-\{\}", self\.atom\(\)\),}{17 => format!("{}{}", self.r.pick(&["-", "#"]), self.atom()),};
s{        match self\.r\.below\(24\) \{\n            0\.\.=6 => self\.atom\(\),}{        if !self.mild && *self.vararg.last().unwrap_or(&true) && self.r.chance(4) {\n            return "...".into();\n        }\n        match self.r.below(24) {\n            0..=6 => self.atom(),};
s{            self\.declare\("arg"\.into\(\)\);\n}{};
s{    /// A script like those of the games' AI}{    /// The behaviour scripts of characters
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
            3 => format!("hkbGetVariable(\\"{}\\")", self.r.pick(&["MoveSpeedLevel", "IndexDodge", "移動"])),
            4 => format!("GetVariable(\\"MoveAngle\\") / {}", 1 + self.r.below(180)),
            5 => self.local().unwrap_or_else(|| "c_HasActionRequest".into()),
            6 => format!("IsNodeActive(\\"{}\\")", self.r.pick(&["Idle", "Move LayerGenerator"])),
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
                self.line(&format!("SetVariable(\\"MoveSpeedLevelReal\\", {value})"));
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
                self.line(&format!("act({}, {value})", 9000 + self.r.below(200)));
            }
        }
    }

    /// A script like those of the games' AI};
s{let style = r\.below\(5\);}{let style = r.below(7);};
s{        if style == 4 \{\n            g\.ai_script\(\);\n        \}}{        if style == 4 {\n            g.ai_script();\n        }\n        if style > 4 {\n            g.behavior_script();\n            g.budget /= 4;\n        }};
s{g\.r\.chance\(20\) \{\n            g\.last_statement}{g.r.chance(20) \{\n            g.last_statement};
s{        // Shift-JIS isn't.*?\n        let bytes = sjis\(&g\.out\);\n}{        let bytes = &g.out;\n};
s{\nfn sjis.*}{}s;
s{vararg: vec!\[\]}{vararg: vec![true]};
print;
