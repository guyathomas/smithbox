//! `LuaScriptStructure`: text work for creating and duplicating battle and logic scripts. How a script registers its goals,
//! renaming a copy for its new goal ID, the lines of the list scripts, and the minimal scripts a new goal starts from.

use super::chars::{is_digit_char, starts_with_culture};
use super::lexer::{is_keyword, LuaTokenKind};
use super::parser::LuaParseResult;
use super::syntax::{LuaExprKind, LuaStatKind};
use sb_scripts::luainfo::Goal;
use std::collections::{HashMap, HashSet};

/// aicommon's list of goal IDs (goal_list.lua, ER's goal_list_dlc1.lua)
pub const GOAL_LIST_PREFIX: &str = "goal_list";
/// aicommon's list of logic IDs (logic_list.lua)
pub const LOGIC_LIST_PREFIX: &str = "logic_list";

/// A goal registration at a script's top level: RegisterTableGoal(GOAL_X, "X"), REGISTER_GOAL(GOAL_X, "XBattle"), or a
/// logic's REGISTER_LOGIC_FUNC(LOGIC_ID_X, "X_Logic", "X_Interupt") (DES; one registration per name string)
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LuaRegistration {
    /// The goal-list (logic-list) constant it names
    pub constant: String,
    /// The token of its name string
    pub name_token: Option<usize>,
}

/// A top-level NAME = number of a list script (goal_list: GOAL_… = goal ID; logic_list: LOGIC_ID_… = logic ID)
#[derive(Debug, Clone, PartialEq)]
pub struct LuaListConstant {
    pub name: String,
    pub value: f64,
    pub first_line: usize,
    pub last_line: usize,
}

/// The goal registrations at the script's top level
pub fn registrations(parse: &LuaParseResult) -> Vec<LuaRegistration> {
    let mut list = Vec::new();
    let Some(tree) = &parse.tree else { return list };
    for stat in tree.top_level() {
        let LuaStatKind::Call { call } = stat.kind else { continue };
        let Some(call) = tree.call(call) else { continue };
        let Some(constant) = call.arguments.first().and_then(|&goal| tree.name(goal)) else { continue };
        let name_strings = call.arguments[1..]
            .iter()
            .map(|&argument| &tree[argument])
            .map(|argument| (argument.kind == LuaExprKind::String).then_some(argument.first));
        let mut add = |name_token| list.push(LuaRegistration { constant: constant.into(), name_token });

        match tree.name(call.callee) {
            Some("RegisterTableGoal" | "REGISTER_GOAL") => add(name_strings.take(1).next().flatten()),
            // A logic and its interrupt, by name (DES): both strings are the script's function names
            Some("REGISTER_LOGIC_FUNC") => {
                let names: Vec<_> = name_strings.flatten().collect();
                if names.is_empty() {
                    add(None);
                }
                names.into_iter().for_each(|name| add(Some(name)));
            }
            _ => {}
        }
    }
    list
}

/// The top-level NAME = number assignments of a list script, with their lines
pub fn list_constants(parse: &LuaParseResult) -> Vec<LuaListConstant> {
    let mut list = Vec::new();
    let Some(tree) = &parse.tree else { return list };
    let line = |token: usize| parse.tokens.get(token).map_or(0, |token| token.line);
    for stat in tree.top_level() {
        let LuaStatKind::Assign { targets, values } = &stat.kind else { continue };
        let ([target], [value]) = (targets.as_slice(), values.as_slice()) else { continue };
        if let (Some(name), Some(value)) = (tree.name(*target), tree.as_number(*value)) {
            list.push(LuaListConstant {
                name: name.into(),
                value,
                first_line: line(stat.first),
                last_line: line(stat.last),
            });
        }
    }
    list
}

/// The global functions the script defines (function X, X = function), by name. The C# throws if a function is given to
/// something without a plain name (`acts[1] = function`); here it is left out.
pub fn defined_functions(parse: &LuaParseResult) -> HashSet<&str> {
    let functions = parse.definitions.iter().filter(|d| d.is_function);
    functions.filter_map(|d| d.name.as_deref()).filter(|name| !name.contains(['.', ':'])).collect()
}

/// Whether a goal-table (.luainfo) entry belongs to a script: the script defines the goal's functions (a battle goal's
/// Name_Activate, a logic's Name, or its logic interrupt)
pub fn owns_goal(goal: &Goal, functions: &HashSet<&str>) -> bool {
    functions.contains(format!("{}_Activate", goal.name).as_str())
        || functions.contains(goal.name.as_str())
        || goal.logic_interrupt_name.as_deref().is_some_and(|name| functions.contains(name))
}

/// Where the goal ID appears in a name, from a place on: not inside a longer number, with or without leading zeros (006130,
/// 6130). `(?<!\d)0*{id}(?!\d)`
fn find_id(s: &str, id: &str, from: usize) -> Option<(usize, usize)> {
    let mut previous = s[..from].chars().next_back();
    for (offset, c) in s[from..].char_indices() {
        let start = from + offset;
        if !previous.is_some_and(is_digit_char) {
            let zeros = s[start..].bytes().take_while(|&b| b == b'0').count();
            // An ID of 0 is itself the last of the zeros
            let end = (0..=zeros).rev().map(|skip| start + skip).find_map(|at| {
                let end = at + id.len();
                (s[at..].starts_with(id) && !s[end..].starts_with(is_digit_char)).then_some(end)
            });
            if let Some(end) = end {
                return Some((start, end));
            }
        }
        previous = Some(c);
    }
    None
}

/// A name with one goal ID changed to another, keeping its zero padding (430000_battle → 430500_battle, Pot6130Battle →
/// Pot6200Battle)
pub fn rename_id(s: &str, old_id: i32, new_id: i32) -> String {
    let (old_id, new_id) = (old_id.to_string(), new_id.to_string());
    let mut out = String::with_capacity(s.len());
    let mut at = 0;
    while let Some((start, end)) = find_id(s, &old_id, at) {
        out.push_str(&s[at..start]);
        out.extend(std::iter::repeat_n('0', (end - start).saturating_sub(new_id.len())));
        out.push_str(&new_id);
        at = end;
    }
    out.push_str(&s[at..]);
    out
}

pub fn contains_id(s: &str, id: i32) -> bool {
    find_id(s, &id.to_string(), 0).is_some()
}

/// A name with the first of several ID changes (from, to) that applies: the script's goal ID first, then its other goals'
/// (ER's helper goal of 300000_battle is GOAL_…300001_AfterAttackAct = 300001)
pub fn rename_ids(s: &str, ids: &[(i32, i32)]) -> String {
    ids.iter().map(|&(from, to)| rename_id(s, from, to)).find(|renamed| renamed != s).unwrap_or_else(|| s.to_owned())
}

/// The copy's name for a goal constant: its ID renamed, or one named after no ID (DS3's GOAL_NPC_YUPASAMA) given the new
/// value after it
pub fn copy_constant_name(name: &str, ids: &[(i32, i32)], new_value: f64) -> String {
    let renamed = rename_ids(name, ids);
    // As .NET, `as` takes the nearest value for a number an i64 can't hold
    if renamed != name {
        renamed
    } else {
        format!("{name}_{}", new_value as i64)
    }
}

/// The copy's name string for a registration: its IDs renamed; else, when it is its constant's name (with or without
/// GOAL_), that constant's new name. `constants` are old and new names.
pub fn copy_registration_name(s: &str, ids: &[(i32, i32)], constants: &[(String, String)]) -> String {
    let renamed = rename_ids(s, ids);
    if renamed != s {
        return renamed;
    }
    for (from, to) in constants {
        if s == from {
            return to.clone();
        }
        if from.strip_prefix("GOAL_") == Some(s) && starts_with_culture(to, "GOAL_") {
            return to["GOAL_".len()..].to_owned();
        }
    }
    s.to_owned()
}

/// A copy of a script's text for a new goal ID: every name in `renames` renamed where it is used as a name (not a field:
/// goal.X, ai:X), and each goal registration's name string renamed by `rename_string`. Comments and everything else are
/// kept as they are.
pub fn rename_script(
    parse: &LuaParseResult,
    rename_string: impl Fn(&str) -> String,
    renames: &HashMap<String, String>,
) -> String {
    let tokens = &parse.tokens;
    let mut edits: Vec<(usize, usize, String)> = Vec::new();

    for (i, token) in tokens.iter().enumerate() {
        if token.kind != LuaTokenKind::Name || i > 0 && (tokens[i - 1].is(".") || tokens[i - 1].is(":")) {
            continue;
        }
        if let Some(to) = renames.get(parse.text(token)) {
            edits.push((token.start, token.end(), to.clone()));
        }
    }

    for token in registrations(parse).iter().filter_map(|registration| tokens.get(registration.name_token?)) {
        let text = parse.text(token);
        let quote = &text[..text.len().min(1)];
        if text.len() < 2 || !matches!(quote, "\"" | "'") {
            continue;
        }
        let renamed = format!("{quote}{}{quote}", rename_string(&text[1..text.len() - 1]));
        if renamed != text {
            edits.push((token.start, token.end(), renamed));
        }
    }

    edits.sort_by_key(|&(start, ..)| start);
    let mut out = String::with_capacity(parse.source.as_str().len());
    let mut at = 0;
    for (start, end, text) in edits {
        out.push_str(parse.source.slice(at, start - at));
        out.push_str(&text);
        at = end;
    }
    out.push_str(parse.source.slice(at, usize::MAX));
    out
}

/// The lines without their ends, and the line end to join them with
fn split_lines(src: &str) -> (Vec<&str>, &'static str) {
    let newline = if src.contains("\r\n") { "\r\n" } else { "\n" };
    (src.split('\n').map(|line| line.trim_end_matches('\r')).collect(), newline)
}

/// The text with lines added, each after a line (1-based; past the end appends), in the order given per place
pub fn insert_lines(src: &str, lines: &[(usize, &str)]) -> String {
    let (list, newline) = split_lines(src);
    // A text ending with a newline ends with an empty line: append before it
    let end = if list.last().is_some_and(|line| line.is_empty()) { list.len() - 1 } else { list.len() };

    let mut added: Vec<Vec<&str>> = vec![Vec::new(); end + 1];
    for &(after_line, line) in lines {
        added[after_line.min(end)].push(line);
    }
    let mut out = Vec::with_capacity(list.len() + lines.len());
    for (i, line) in list.iter().enumerate() {
        out.extend(added.get(i).into_iter().flatten());
        out.push(*line);
    }
    // After the last line, when the text doesn't end with a newline
    out.extend(added.get(list.len()).into_iter().flatten());
    out.join(newline)
}

/// The text without some lines (1-based, inclusive ranges)
pub fn remove_lines(src: &str, ranges: &[(usize, usize)]) -> String {
    let (mut list, newline) = split_lines(src);
    let mut ranges = ranges.to_vec();
    ranges.sort_by_key(|&(first, _)| std::cmp::Reverse(first));
    for (first, last) in ranges {
        let from = first.saturating_sub(1).min(list.len());
        let count = last.saturating_add(1).saturating_sub(first).min(list.len() - from);
        list.drain(from..from + count);
    }
    list.join(newline)
}

/// Whether the text can be a script's name for something: `^[A-Za-z_][A-Za-z0-9_]*$`, where `$` also allows a line break at
/// the end, and not a keyword
pub fn is_identifier(s: &str) -> bool {
    let name = s.strip_suffix('\n').unwrap_or(s);
    name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        && !is_keyword(s)
}

/// A new battle goal that only waits. The table form (where aicommon defines RegisterTableGoal: ER, NR, SDT, DS3, DB_NT)
/// registers GOAL_{base}_Battle; the global form (BB, DS1R) is the {base}Battle_Activate family, with REGISTER_GOAL when
/// the game's scripts call it (DS1R).
pub fn battle_template(base_name: &str, table: bool, register_goal: bool) -> String {
    let goal = format!("GOAL_{base_name}_Battle");
    if table {
        return format!(
            r#"RegisterTableGoal({goal}, "{base_name}_Battle")
REGISTER_GOAL_NO_UPDATE({goal}, true)

Goal.Initialize = function (self, ai, goal, arg)
end

Goal.Activate = function (self, ai, goal)
    goal:AddSubGoal(GOAL_COMMON_Wait, 5, TARGET_NONE, 0, 0, 0)
end

Goal.Update = function (self, ai, goal)
    return Update_Default_NoSubGoal(self, ai, goal)
end

Goal.Terminate = function (self, ai, goal)
end

Goal.Interrupt = function (self, ai, goal)
    return false
end
"#
        );
    }

    let function = format!("{base_name}Battle");
    let register = if register_goal { format!("REGISTER_GOAL({goal}, \"{function}\")\n\n") } else { String::new() };
    format!(
        r#"{register}function {function}_Activate(ai, goal)
    goal:AddSubGoal(GOAL_COMMON_Wait, 5, TARGET_NONE, 0, 0, 0)
end

function {function}_Update(ai, goal)
    return GOAL_RESULT_Continue
end

function {function}_Terminate(ai, goal)
end

function {function}_Interupt(ai, goal)
    return false
end
"#
    )
}

/// A new logic that only waits: {base}_Logic with its interrupt {base}_Interupt (the names the .luainfo gives), with
/// REGISTER_LOGIC_FUNC naming them when the game's logic scripts call it (DES, which has no .luainfo)
pub fn logic_template(base_name: &str, register_logic: bool) -> String {
    let register = if register_logic {
        format!("REGISTER_LOGIC_FUNC(LOGIC_ID_{base_name}, \"{base_name}_Logic\", \"{base_name}_Interupt\")\n\n")
    } else {
        String::new()
    };
    format!(
        r#"{register}function {base_name}_Logic(ai)
    ai:AddTopGoal(GOAL_COMMON_Wait, 5, TARGET_NONE, 0, 0, 0)
end

function {base_name}_Interupt(ai, goal)
    return false
end
"#
    )
}
