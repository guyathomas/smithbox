use super::chars::{is_digit, is_lower, is_upper, starts_with_culture, to_upper_invariant};
use super::lexer::{is_keyword, LuaToken, LuaTokenKind, KEYWORDS};
use super::parser::{parse, LuaParseResult};
use sb_io::encoding::to_lower_invariant;
use std::collections::{HashMap, HashSet};

const GOAL_METHODS: [&str; 6] =
    ["AddSubGoal", "ClearSubGoal", "GetParam", "GetLife", "SetLifeEndSuccess", "SetFailedEndOption"];

const BATTLE_TABLES: [&str; 4] = ["actWeights", "actFuncs", "actAfter", "actParams"];

fn method_name(method: &str) -> Option<&'static str> {
    match method {
        "GetRandam_Int" => Some("randInt"),
        "GetRandam_Float" => Some("randFloat"),
        "GetSpecialEffectActivateInterruptId" => Some("spEffectInterruptId"),
        _ => None,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DecompilerName {
    Local,
    Argument,
}

/// Whether the name is one the decompiler makes up: `^f\d+_(local|arg)\d+$`
fn decompiler_name(name: &str) -> Option<DecompilerName> {
    let after_digits = |text: &str| {
        let digits = text.len() - text.trim_start_matches(is_digit).len();
        (digits > 0).then_some(digits)
    };
    let name = name.strip_prefix('f')?;
    let name = &name[after_digits(name)?..];
    let (kind, number) = match name.strip_prefix("_local") {
        Some(number) => (DecompilerName::Local, number),
        None => (DecompilerName::Argument, name.strip_prefix("_arg")?),
    };
    (after_digits(number)? == number.len()).then_some(kind)
}

/// Readable names for the decompiler's locals and arguments (fN_localK, fN_argK), for scripts shipped as bytecode without
/// debug info. Only names a rule can work out are changed; the rest stay as they are. The source itself if it doesn't parse
/// or nothing can be named.
///
/// Rules:
/// - local x = obj:GetDist(TARGET_ENE_0) → targetDist (a Get/Is/Has method; TARGET_ENE_0 / TARGET_SELF prefix the name with
///   target / self); local x = Func(…) → func; GetRandam_Int → randInt.
/// - The tables passed to Common_Battle_Activate(ai, goal, weights, funcs, after, params) → actWeights, actFuncs, actAfter,
///   actParams.
/// - An argument used with goal methods (AddSubGoal, GetParam, …) → goal; one used only with other methods → ai; the unused
///   first argument of a Goal.X = function → self.
///
/// Safety: a local can be seen only inside the top-level statement that declares it (or, declared in the main chunk,
/// everywhere after it). New names are unique within each top-level statement, file-wide for main-chunk locals, and never
/// equal to any other name in the file, so no reference can change meaning.
///
/// As in the C#, a name can come out that isn't one: `goal:GetParam(1.5)` gives param1.5, and `_1()` gives 1.
pub fn apply(src: &str) -> String {
    let parse = parse(src);
    if !parse.is_valid() {
        return src.to_owned();
    }

    let mut occurrences: HashMap<&str, Vec<usize>> = HashMap::new();
    let mut reserved: HashSet<&str> = KEYWORDS.into_iter().collect();
    for (i, token) in parse.tokens.iter().enumerate() {
        if token.kind == LuaTokenKind::Name {
            let name = parse.text(token);
            if decompiler_name(name).is_some() {
                occurrences.entry(name).or_default().push(i);
            } else {
                reserved.insert(name);
            }
        }
    }
    if occurrences.is_empty() {
        return src.to_owned();
    }

    let tokens = Tokens::new(&parse);
    let mut wanted: HashMap<&str, String> = HashMap::new();
    for (&name, uses) in &occurrences {
        let base = match decompiler_name(name) {
            Some(DecompilerName::Argument) => tokens.argument_name(uses).map(String::from),
            _ => tokens.local_name(uses[0]),
        };
        if let Some(base) = base {
            wanted.insert(name, base);
        }
    }
    tokens.battle_activate_names(&mut wanted);

    let mut wanted: Vec<_> =
        wanted.into_iter().filter_map(|(name, base)| Some((occurrences.get(name)?, name, base))).collect();
    wanted.sort_unstable_by_key(|(uses, ..)| uses[0]);

    // Main-chunk locals first: their names are taken in every statement
    let (file_wide, in_statements): (Vec<_>, Vec<_>) =
        wanted.into_iter().partition(|(_, name, _)| parse.top_level_locals.contains(*name));

    let mut renamed: HashMap<&str, String> = HashMap::new();
    let mut everywhere = Taken::default();
    let mut free = FreeNames { reserved, by_base: HashMap::new() };
    for (_, name, base) in file_wide {
        renamed.insert(name, everywhere.unique(&base, &mut free));
    }

    let mut free = FreeNames { reserved: free.reserved, by_base: HashMap::new() };
    free.reserved.extend(everywhere.names.iter().map(String::as_str));
    let mut groups: HashMap<usize, Taken> = HashMap::new();
    for (uses, name, base) in in_statements {
        // Every occurrence must sit in one statement; otherwise leave the name alone
        let Some(group) = group_of(&parse, uses[0]) else { continue };
        if uses.iter().any(|&i| group_of(&parse, i) != Some(group)) {
            continue;
        }
        renamed.insert(name, groups.entry(group).or_default().unique(&base, &mut free));
    }

    let mut out = String::with_capacity(src.len());
    let mut at = 0;
    for token in &parse.tokens {
        if token.kind != LuaTokenKind::Name {
            continue;
        }
        if let Some(replacement) = renamed.get(parse.text(token)) {
            out.push_str(parse.source.slice(at, token.start - at));
            out.push_str(replacement);
            at = token.end();
        }
    }
    out.push_str(parse.source.slice(at, usize::MAX));
    out
}

/// The top-level statement a token is in
fn group_of(parse: &LuaParseResult, token: usize) -> Option<usize> {
    let statements = &parse.top_level_statements;
    let group = statements.partition_point(|&(_, last)| last < token);
    statements.get(group).filter(|&&(first, _)| first <= token).map(|_| group)
}

/// The names that can be made from a base (itself, then with the numbers from 2) and that nothing else in the file has.
/// They are kept for all statements, or each would try all the reserved ones again.
struct FreeNames<'a> {
    reserved: HashSet<&'a str>,
    /// How many were tried for each base, and the free ones among them
    by_base: HashMap<String, (usize, Vec<String>)>,
}

impl FreeNames<'_> {
    fn get(&mut self, base: &str, index: usize) -> String {
        let (tried, free) = self.by_base.entry(base.to_owned()).or_default();
        loop {
            if let Some(name) = free.get(index) {
                return name.clone();
            }
            *tried += 1;
            let name = if *tried == 1 { base.to_owned() } else { format!("{base}{tried}") };
            if !self.reserved.contains(name.as_str()) {
                free.push(name);
            }
        }
    }
}

/// The new names in one top-level statement, or those of the main chunk
#[derive(Default)]
struct Taken {
    names: HashSet<String>,
    /// How many of a base's free names were tried here
    tried: HashMap<String, usize>,
}

impl Taken {
    /// The base's first name that is free and not taken yet
    fn unique(&mut self, base: &str, free: &mut FreeNames) -> String {
        let tried = self.tried.entry(base.to_owned()).or_default();
        loop {
            let name = free.get(base, *tried);
            *tried += 1;
            if self.names.insert(name.clone()) {
                return name;
            }
        }
    }
}

struct Tokens<'a> {
    parse: &'a LuaParseResult,
    t: &'a [LuaToken],
    /// For each token, the one after the last '(' before it, or the first
    after_open: Vec<usize>,
}

impl<'a> Tokens<'a> {
    fn new(parse: &'a LuaParseResult) -> Self {
        let t = &parse.tokens;
        let mut start = 0;
        let after_open = (0..t.len())
            .map(|i| {
                if i > 0 && t[i - 1].is("(") {
                    start = i;
                }
                start
            })
            .collect();
        Self { parse, t, after_open }
    }

    fn text(&self, i: usize) -> &'a str {
        self.t.get(i).map_or("", |token| self.parse.text(token))
    }

    fn is(&self, i: usize, symbol_or_keyword: &str) -> bool {
        self.t.get(i).is_some_and(|token| token.is(symbol_or_keyword))
    }

    fn is_name(&self, i: usize) -> bool {
        self.t.get(i).is_some_and(|token| token.kind == LuaTokenKind::Name)
    }

    /// local NAME = <value>: a name from the value's call
    fn local_name(&self, i: usize) -> Option<String> {
        if i < 1 || !self.is(i - 1, "local") || !self.is(i + 1, "=") {
            return None;
        }

        let v = i + 2;
        if v + 4 >= self.t.len() || !self.is_name(v) {
            return None;
        }

        // obj:Method(args)
        if self.is(v + 1, ":") && self.is_name(v + 2) && self.is(v + 3, "(") {
            return Some(self.call_name(self.text(v + 2), v + 4));
        }

        // Func(args)
        if self.is(v + 1, "(") && decompiler_name(self.text(v)).is_none() {
            return Some(self.call_name(self.text(v), v + 2));
        }

        None
    }

    fn call_name(&self, method: &str, first_arg: usize) -> String {
        let is_get = starts_with_culture(method, "Get");
        let base = match method_name(method) {
            Some(mapped) => mapped.to_owned(),
            None => camel(match method.strip_prefix("Get") {
                Some(rest) if is_get && rest.starts_with(is_upper) => rest,
                _ => method,
            }),
        };

        if method == "GetParam" || method == "GetNumber" {
            let is_number = self.t.get(first_arg).is_some_and(|token| token.kind == LuaTokenKind::Number);
            return if is_number { base + self.text(first_arg) } else { base };
        }

        if is_get && self.is_name(first_arg) {
            match self.text(first_arg) {
                "TARGET_ENE_0" => return format!("target{}", pascal(&base)),
                "TARGET_SELF" => return format!("self{}", pascal(&base)),
                _ => {}
            }
        }
        base
    }

    /// goal / ai / self from how a function argument is used
    fn argument_name(&self, uses: &[usize]) -> Option<&'static str> {
        let (mut goal, mut other) = (false, false);
        for &i in uses {
            if self.is(i + 1, ":") && self.is_name(i + 2) {
                if GOAL_METHODS.contains(&self.text(i + 2)) {
                    goal = true;
                } else {
                    other = true;
                }
            }
        }

        match (goal, other) {
            (true, false) => return Some("goal"),
            (false, true) => return Some("ai"),
            (true, true) => return None,
            (false, false) => {}
        }

        // Goal.X = function (self, ai, goal): FromSoftware's goal callbacks, by position, for an argument that is never a
        // method receiver (only passed on)
        let start = self.after_open[uses[0]];
        if start >= 6
            && self.is(start - 2, "function")
            && self.is(start - 3, "=")
            && self.is_name(start - 4)
            && self.is(start - 5, ".")
            && self.text(start - 6) == "Goal"
        {
            let name = self.text(uses[0]);
            return [("_arg0", "self"), ("_arg1", "ai"), ("_arg2", "goal")]
                .into_iter()
                .find_map(|(end, readable)| name.ends_with(end).then_some(readable));
        }
        None
    }

    /// Common_Battle_Activate(ai, goal, weights, funcs, after, params): name the four tables passed to it
    fn battle_activate_names(&self, wanted: &mut HashMap<&'a str, String>) {
        for i in 0..self.t.len() {
            // (and its variants: SDT's Common_Kengeki_Activate, DB_NT's Common_Battle_Activate_PCbot)
            if !self.is_name(i) || !self.is(i + 1, "(") {
                continue;
            }
            let name = self.text(i);
            if !name.starts_with("Common_Battle_Activate") && !name.starts_with("Common_Kengeki_Activate") {
                continue;
            }

            // Plain name arguments only: Common_Battle_Activate(a, b, c, d, e, f)
            let mut args = Vec::new();
            let mut j = i + 2;
            while self.is_name(j) {
                args.push(self.text(j));
                if !self.is(j + 1, ",") {
                    break;
                }
                j += 2;
            }
            // (ai, goal, weights, funcs, after[, params]): some scripts pass no params table. As in the C#, one more argument
            // that is a single other token, such as a number, goes unnoticed
            if !matches!(args.len(), 5 | 6) || !self.is(j + 1, ")") {
                continue;
            }

            for (arg, table) in args[2..].iter().zip(BATTLE_TABLES) {
                if decompiler_name(arg) == Some(DecompilerName::Local) {
                    wanted.insert(arg, table.to_owned());
                }
            }
        }
    }
}

fn camel(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for (p, word) in s.split('_').filter(|word| !word.is_empty()).enumerate() {
        let mut chars = word.chars();
        let Some(first) = chars.next() else { continue };
        let rest = chars.as_str();
        if p == 0 {
            out.push_str(&to_lower_invariant(first.encode_utf8(&mut [0; 4])));
        } else {
            out.push(to_upper_invariant(first));
        }
        // An all-caps word (REGIST_FUNC) folds to registFunc, not rEGISTFUNC
        if word.chars().any(is_lower) {
            out.push_str(rest);
        } else {
            out.push_str(&to_lower_invariant(rest));
        }
    }
    if out.is_empty() {
        return "value".to_owned();
    }
    if is_keyword(&out) {
        out.push('_');
    }
    out
}

fn pascal(s: &str) -> String {
    let mut chars = s.chars();
    chars.next().map(to_upper_invariant).into_iter().chain(chars).collect()
}
