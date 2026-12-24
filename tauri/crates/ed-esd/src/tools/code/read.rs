//! A script read back: all of it, or the first thing that is wrong with it.
//!
//! What a script says is compared with the file that it is for, so that what it leaves as it is stays the very same.

use std::collections::{HashMap, HashSet};

use indexmap::IndexMap;

use super::names::{is_keyword, machine_id, CodeNames, NoCommand};
use super::write::{CALL_DONE_TEXT, MAX_DEPTH};
use crate::esd_core::catalog::ArgDef;
use crate::esd_core::expr::{ALWAYS, CALL_DONE};
use crate::esd_core::expr_text::{compile, is_word, recompile};
use crate::esd_core::{Command, CommandId, ConditionId, EsdModel, Machine, ObjectId, StateId};

/// What is wrong with a script, or likely isn't meant: a text of the program, and where.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodeProblem {
    pub line: usize,
    /// In UTF-16 units, as the page counts.
    pub column: usize,
    pub key: &'static str,
    pub args: Vec<String>,
}

/// A script as the machines that it stands for.
#[derive(Debug, Default)]
pub struct ReadCode {
    /// Those of the file in its order, then the new ones.
    pub machines: Vec<ReadMachine>,
    /// Machines of the file that it doesn't have.
    pub removed: usize,
    pub warnings: Vec<CodeProblem>,
}

#[derive(Debug)]
pub struct ReadMachine {
    pub id: i64,
    pub is_new: bool,
    /// Another than in the file. A new one is too.
    pub is_changed: bool,
    /// By their ID: those that the machine had in its order, then the new ones.
    pub states: IndexMap<i64, ReadState>,
}

#[derive(Debug, Default)]
pub struct ReadState {
    /// The one of the file, when this is the same.
    pub old: Option<StateId>,
    pub comment: Option<String>,
    pub entry: Vec<ReadCommand>,
    pub during: Vec<ReadCommand>,
    pub exit: Vec<ReadCommand>,
    pub conditions: Vec<ReadCondition>,
}

#[derive(Debug, Default)]
pub struct ReadCondition {
    /// The script doesn't show it: the state only goes on to the next one.
    pub is_implied: bool,
    pub comment: Option<String>,
    pub target: Option<i64>,
    pub pass: Vec<ReadCommand>,
    pub subconditions: Vec<ReadCondition>,
    pub evaluator: Vec<u8>,
}

#[derive(Debug)]
pub struct ReadCommand {
    /// The one that the file has at this place, when this is the same.
    pub old: Option<CommandId>,
    pub command: Command,
    pub comment: Option<String>,
}

/// A block of the file, and the comment that the script has for it.
pub type Said<'r> = (u32, Option<&'r str>);

impl ReadCode {
    /// How many machines are changed, and how many are new.
    pub fn counts(&self) -> (usize, usize) {
        let added = self.machines.iter().filter(|machine| machine.is_new).count();
        (self.machines.iter().filter(|machine| machine.is_changed).count() - added, added)
    }

    pub fn is_changed(&self) -> bool {
        self.removed > 0 || self.counts() != (0, 0)
    }
}

impl ReadState {
    /// Notes the comments for a state of the file that is the same.
    pub fn comments<'r>(&'r self, model: &EsdModel, id: StateId, said: &mut Vec<Said<'r>>) {
        fn commands<'r>(read: &'r [ReadCommand], ids: &[CommandId], said: &mut Vec<Said<'r>>) {
            said.extend(ids.iter().zip(read).map(|(id, read)| (id.uid(), read.comment.as_deref())));
        }
        fn conditions<'r>(model: &EsdModel, read: &'r [ReadCondition], ids: &[ConditionId], said: &mut Vec<Said<'r>>) {
            for (id, read) in ids.iter().zip(read) {
                if !read.is_implied {
                    said.push((id.uid(), read.comment.as_deref()));
                }
                commands(&read.pass, &model[*id].pass, said);
                conditions(model, &read.subconditions, &model[*id].subconditions, said);
            }
        }
        let state = &model[id];
        said.push((id.uid(), self.comment.as_deref()));
        commands(&self.entry, &state.entry, said);
        commands(&self.during, &state.during, said);
        commands(&self.exit, &state.exit, said);
        conditions(model, &self.conditions, &state.conditions, said);
    }

    fn is_same(&self, model: &EsdModel, id: StateId) -> bool {
        fn commands(model: &EsdModel, read: &[ReadCommand], ids: &[CommandId]) -> bool {
            read.len() == ids.len() && read.iter().zip(ids).all(|(read, id)| read.command == model[*id])
        }
        fn conditions(model: &EsdModel, read: &[ReadCondition], ids: &[ConditionId]) -> bool {
            let is_same = |(read, id): (&ReadCondition, &ConditionId)| {
                let old = &model[*id];
                read.target == old.target
                    && read.evaluator == old.evaluator
                    && commands(model, &read.pass, &old.pass)
                    && conditions(model, &read.subconditions, &old.subconditions)
            };
            read.len() == ids.len() && read.iter().zip(ids).all(is_same)
        }
        let state = &model[id];
        commands(model, &self.entry, &state.entry)
            && commands(model, &self.during, &state.during)
            && commands(model, &self.exit, &state.exit)
            && conditions(model, &self.conditions, &state.conditions)
    }
}

type Read<T = ()> = Result<T, CodeProblem>;

/// A line of the script without its indentation and comment, and the lines that are indented under it.
struct Node<'t> {
    line: usize,
    /// In bytes, as every column here until the problem is told.
    column: usize,
    text: &'t str,
    /// The lines with nothing but a comment before it.
    comment: Option<String>,
    children: Vec<usize>,
}

fn problem(line: usize, column: usize, key: &'static str, args: &[&dyn ToString]) -> CodeProblem {
    CodeProblem { line, column, key, args: args.iter().map(|arg| arg.to_string()).collect() }
}

impl<'t> Node<'t> {
    fn opens(&self) -> bool {
        self.text.ends_with(':')
    }

    /// `offset` is in the text of the node.
    fn fail(&self, offset: usize, key: &'static str, args: &[&dyn ToString]) -> CodeProblem {
        problem(self.line, self.column + offset, key, args)
    }

    fn has_word(&self, word: &str) -> bool {
        self.text.strip_prefix(word).is_some_and(|rest| rest.starts_with([' ', '\t']))
    }

    fn is_state(&self) -> bool {
        self.has_word("state") || self.text.starts_with("state:")
    }

    fn is_goto(&self) -> bool {
        self.has_word("goto")
    }

    fn is_transition(&self) -> bool {
        matches!(first_word(self.text), "if" | "elif" | "else" | "always") || self.is_goto()
    }

    /// The number of `state 5:`. `None` for `state:`.
    fn state_number(&self) -> Read<Option<i64>> {
        let bad = |at, key| Err(self.fail(at, key, &[]));
        let number = self.text.strip_prefix("state").and_then(|rest| rest.strip_suffix(':'));
        let Some(number) = number.filter(|_| self.is_state()) else {
            return bad(0, if self.is_state() { "ESD_Script_Bad_State" } else { "ESD_Script_Expected_State" });
        };
        match number.trim() {
            "" => Ok(None),
            number if !is_int(number) => bad(0, "ESD_Script_Bad_State"),
            number => number.parse().map(Some).or_else(|_| bad(6, "ESD_Script_Bad_Number")),
        }
    }
}

fn is_int(text: &str) -> bool {
    let digits = text.strip_prefix('-').unwrap_or(text);
    !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit())
}

fn first_word(text: &str) -> &str {
    &text[..text.find(|letter| !is_word(letter)).unwrap_or(text.len())]
}

/// `x3` in `x3 (1, 2)`, and where its bracket is.
fn call(text: &str) -> Option<(&str, usize)> {
    let name = first_word(text);
    let is_name = name.starts_with(|letter: char| letter.is_ascii_alphabetic() || letter == '_');
    let rest = text[name.len()..].trim_start();
    (is_name && rest.starts_with('(')).then(|| (name, text.len() - rest.len()))
}

/// The machine of `def x3(arg0):`
fn def(text: &str) -> Option<&str> {
    let head = text.strip_prefix("def")?;
    let (name, open) = call(head.trim_start()).filter(|_| head.starts_with(char::is_whitespace))?;
    let (_, end) = head.trim_start()[open..].split_once(')')?;
    (end.trim_start() == ":").then_some(name)
}

/// The number behind each `goto` in a line, also in one that is wrong.
fn goto_numbers(text: &str) -> impl Iterator<Item = i64> + '_ {
    text.match_indices("goto").filter_map(|(at, word)| {
        let rest = &text[at + word.len()..];
        let number = rest.trim_start();
        let sign = usize::from(number.starts_with('-'));
        let digits = number[sign..].bytes().take_while(u8::is_ascii_digit).count();
        let is_goto = !text[..at].ends_with(is_word) && number.len() < rest.len() && digits > 0;
        number[..sign + digits].parse().ok().filter(|_| is_goto)
    })
}

/// The places of a text that aren't in quotes, with how many brackets are open there. An opening one doesn't count itself, a
/// closing one does.
fn plain(text: &str) -> impl Iterator<Item = (usize, char, i32)> + '_ {
    let (mut depth, mut is_quoted) = (0, false);
    let mut letters = text.char_indices();
    std::iter::from_fn(move || loop {
        let (at, letter) = letters.next()?;
        match letter {
            '\\' if is_quoted => drop(letters.next()),
            '"' => is_quoted = !is_quoted,
            _ if is_quoted => {}
            '(' | '[' => {
                depth += 1;
                return Some((at, letter, depth - 1));
            }
            ')' | ']' => {
                depth -= 1;
                return Some((at, letter, depth + 1));
            }
            _ => return Some((at, letter, depth)),
        }
    })
}

/// Reads a script against the file it was written from.
pub fn read(names: &CodeNames, text: &str, model: &EsdModel) -> Result<ReadCode, CodeProblem> {
    let lines: Vec<&str> = text.split('\n').collect();
    let told = |problem: CodeProblem| {
        let before = lines.get(problem.line).map(|line| &line[..line.floor_char_boundary(problem.column)]);
        CodeProblem { column: before.unwrap_or_default().encode_utf16().count(), ..problem }
    };
    let mut code = read_machines(names, &lines, model).map_err(told)?;
    code.warnings = code.warnings.into_iter().map(told).collect();
    Ok(code)
}

fn read_machines(names: &CodeNames, lines: &[&str], model: &EsdModel) -> Read<ReadCode> {
    // The machines first, so that calls can be checked
    let mut nodes = Vec::new();
    let mut defs = Vec::new();
    let mut defined = HashSet::new();
    for piece in pieces(lines) {
        for def in tree(lines, piece, &mut nodes)? {
            let node = &nodes[def];
            let id = machine_of(node)?;
            if !defined.insert(id) {
                let name = self::def(node.text).unwrap_or_default();
                return Err(node.fail(4, "ESD_Script_Duplicate_Machine", &[&name]));
            }
            defs.push((def, id));
        }
    }
    if defs.is_empty() && !model.machines().is_empty() {
        return Err(problem(0, 0, "ESD_Script_No_Machines", &[]));
    }

    let mut code = ReadCode::default();
    let mut reader =
        Reader { names, nodes, defined, model, old: None, machine: Default::default(), warnings: Vec::new() };
    let mut read = HashMap::new();
    for (def, id) in &defs {
        read.insert(*id, reader.machine(*def, *id)?);
    }
    code.warnings = reader.warnings;
    for id in model.machines().keys() {
        match read.remove(id) {
            Some(machine) => code.machines.push(machine),
            None => code.removed += 1,
        }
    }
    code.machines.extend(defs.iter().filter_map(|(_, id)| read.remove(id)));
    Ok(code)
}

fn machine_of(node: &Node) -> Read<i64> {
    let Some(name) = def(node.text) else {
        let key = if node.text.starts_with("def") { "ESD_Script_Bad_Def" } else { "ESD_Script_Expected_Def" };
        return Err(node.fail(0, key, &[]));
    };
    machine_id(name).ok_or_else(|| node.fail(4, "ESD_Script_Bad_Machine_Name", &[&name]))
}

/// The script from each line without an indentation to the next one, and what comes before the first. What is wrong in one comes
/// before anything in the next.
fn pieces(lines: &[&str]) -> Vec<std::ops::Range<usize>> {
    let starts = |line: &str| !line.starts_with([' ', '\t', '#']) && !line.trim().is_empty();
    let mut pieces = Vec::new();
    let mut start = 0;
    for (index, _) in lines.iter().enumerate().filter(|(index, line)| *index > 0 && starts(line)) {
        pieces.push(start..index);
        start = index;
    }
    pieces.push(start..lines.len());
    pieces
}

/// Adds the lines of a piece to `nodes`, and gives the outermost.
fn tree<'t>(lines: &[&'t str], piece: std::ops::Range<usize>, nodes: &mut Vec<Node<'t>>) -> Read<Vec<usize>> {
    /// A list of lines: whose it is, how far that is indented, and how far its lines are.
    struct Open {
        owner: Option<usize>,
        indent: Option<usize>,
        inner: Option<usize>,
    }
    let mut open = vec![Open { owner: None, indent: None, inner: None }];
    let mut top = Vec::new();
    let mut comment: Vec<&str> = Vec::new();
    for line in piece {
        let text = lines[line].trim_end_matches('\r');
        let column = text.len() - text.trim_start_matches([' ', '\t']).len();
        let step = |indent: usize, byte| if byte == b'\t' { (indent / 4 + 1) * 4 } else { indent + 1 };
        let indent = text.bytes().take(column).fold(0, step);
        let rest = &text[column..];
        if rest.trim().is_empty() {
            continue;
        }
        if let Some(said) = rest.strip_prefix('#') {
            comment.push(said.strip_prefix(' ').unwrap_or(said));
            continue;
        }
        let text = without_comment(rest).trim_end();
        let comment = (!comment.is_empty()).then(|| std::mem::take(&mut comment).join("\n"));
        let node = Node { line, column, text, comment, children: Vec::new() };
        while open.last().is_some_and(|list| list.indent.is_some_and(|around| around >= indent)) {
            open.pop();
        }
        let depth = open.len();
        let Some(list) = open.last_mut() else { continue };
        if *list.inner.get_or_insert(indent) != indent {
            return Err(node.fail(0, "ESD_Script_Bad_Indent", &[]));
        }
        // The lines of a machine are at depth 1
        if depth > MAX_DEPTH + 1 {
            return Err(node.fail(0, "ESD_Script_Too_Deep", &[]));
        }
        let index = nodes.len();
        match list.owner {
            Some(owner) => nodes[owner].children.push(index),
            None => top.push(index),
        }
        if node.opens() {
            open.push(Open { owner: Some(index), indent: Some(indent), inner: None });
        }
        nodes.push(node);
    }
    Ok(top)
}

/// Up to a `#` that isn't in quotes.
fn without_comment(text: &str) -> &str {
    let end = plain(text).find(|(_, letter, _)| *letter == '#');
    &text[..end.map_or(text.len(), |(at, ..)| at)]
}

/// An argument or a test as it is written, and where in the line.
#[derive(Clone, Copy)]
struct Written<'t> {
    text: &'t str,
    offset: usize,
}

impl<'t> Written<'t> {
    /// Without the space around it.
    fn new(text: &'t str, offset: usize) -> Self {
        Self { text: text.trim(), offset: offset + text.len() - text.trim_start().len() }
    }
}

/// What is made of the machine that is being read.
#[derive(Default)]
struct Making {
    states: IndexMap<i64, ReadState>,
    /// IDs that its numbered states have or that something leads to. A state without a number gets none of them, as a jump to a state
    /// that isn't there is likely a mistake.
    reserved: HashSet<i64>,
    /// Where to look for the next free ID.
    next: i64,
    /// Where a state leads to: the line, the column and the ID.
    jumps: Vec<(usize, usize, i64)>,
}

struct Reader<'r, 't> {
    names: &'r CodeNames<'r>,
    nodes: Vec<Node<'t>>,
    /// The machines of the script.
    defined: HashSet<i64>,
    model: &'r EsdModel,
    /// The machine in the file.
    old: Option<&'r Machine>,
    machine: Making,
    warnings: Vec<CodeProblem>,
}

impl<'r, 't> Reader<'r, 't> {
    fn machine(&mut self, def: usize, id: i64) -> Read<ReadMachine> {
        self.old = self.model.machine(id);
        self.machine = Making::default();
        let mut open = self.nodes[def].children.clone();
        while let Some(index) = open.pop() {
            let node = &self.nodes[index];
            open.extend(&node.children);
            self.machine.reserved.extend(node.state_number().ok().flatten());
            self.machine.reserved.extend(goto_numbers(node.text));
        }

        let children = self.nodes[def].children.iter().copied();
        let mut body: Vec<_> = children.filter(|child| self.nodes[*child].text != "pass").collect();
        // Commands and transitions before the first state are a state without a number
        let lead = body.iter().take_while(|child| !self.nodes[**child].is_state()).count();
        if lead > 0 {
            let Node { line, column, .. } = self.nodes[body[0]];
            let children = body[..lead].to_vec();
            let start = Node { line, column, text: "state:", comment: None, children };
            body.splice(..lead, [self.nodes.len()]);
            self.nodes.push(start);
        }
        if let Some(start) = body.first() {
            let first = self.states(&body, None)?;
            let lowest = self.machine.states.keys().min().copied().unwrap_or(first);
            if first != lowest {
                return Err(self.nodes[*start].fail(0, "ESD_Script_Start_Not_Lowest", &[&first, &lowest]));
            }
        }

        let Making { mut states, jumps, .. } = std::mem::take(&mut self.machine);
        let missing = jumps.into_iter().filter(|(.., to)| !states.contains_key(to));
        self.warnings
            .extend(missing.map(|(line, column, to)| problem(line, column, "ESD_Script_Missing_State", &[&to])));

        let old = self.old;
        let mut ordered = IndexMap::with_capacity(states.len());
        for (id, old) in old.into_iter().flatten() {
            if let Some(mut state) = states.shift_remove(id) {
                state.old = Some(*old).filter(|old| state.is_same(self.model, *old));
                ordered.insert(*id, state);
            }
        }
        ordered.extend(states);
        let is_same =
            old.is_some_and(|old| old.len() == ordered.len()) && ordered.values().all(|state| state.old.is_some());
        Ok(ReadMachine { id, is_new: old.is_none(), is_changed: !is_same, states: ordered })
    }

    /// The lowest ID that nothing in the machine uses.
    fn free_id(&mut self) -> i64 {
        let Making { states, reserved, next, .. } = &mut self.machine;
        while reserved.contains(next) || states.contains_key(next) {
            *next += 1;
        }
        *next += 1;
        *next - 1
    }

    /// States that each go on to the next, and the last one to `follow`. The answer is the ID of the first.
    fn states(&mut self, nodes: &[usize], follow: Option<i64>) -> Read<i64> {
        let mut ids = Vec::with_capacity(nodes.len());
        for node in nodes {
            let number = self.nodes[*node].state_number()?;
            ids.push(number.unwrap_or_else(|| self.free_id()));
        }
        for (index, (node, id)) in nodes.iter().zip(&ids).enumerate() {
            self.state(*node, *id, ids.get(index + 1).copied().or(follow))?;
        }
        Ok(ids.first().copied().unwrap_or_default())
    }

    fn state(&mut self, node: usize, id: i64, follow: Option<i64>) -> Read {
        if self.machine.states.contains_key(&id) {
            return Err(self.nodes[node].fail(6, "ESD_Script_Duplicate_State", &[&id]));
        }
        // Its place in the order is before the states in it
        self.machine.states.insert(id, ReadState::default());
        let model = self.model;
        let old = self.old.and_then(|machine| machine.get(&id)).map(|state| &model[*state]);
        let mut state = ReadState { comment: self.nodes[node].comment.take(), ..ReadState::default() };
        let (mut has_transitions, mut stops) = (false, false);
        for index in self.nodes[node].children.clone() {
            let child = &self.nodes[index];
            let fail = |key| Err(child.fail(0, key, &[]));
            let is_transition = child.is_transition();
            match child.text {
                "pass" => {}
                "stop" if has_transitions => return fail("ESD_Script_Stop_With_Transitions"),
                "stop" => stops = true,
                _ if is_transition && stops => return fail("ESD_Script_Stop_With_Transitions"),
                _ if is_transition => {
                    has_transitions = true;
                    let old = old.and_then(|old| old.conditions.get(state.conditions.len()).copied());
                    state.conditions.push(self.transition(index, old, follow, true)?);
                }
                _ if child.is_state() => return fail("ESD_Script_State_In_State"),
                _ if has_transitions => return fail("ESD_Script_Commands_After_Transitions"),
                text @ ("while:" | "exit:") => {
                    let (list, old) = match text {
                        "while:" => (&mut state.during, old.map(|old| &old.during)),
                        _ => (&mut state.exit, old.map(|old| &old.exit)),
                    };
                    for index in child.children.clone() {
                        if self.nodes[index].text != "pass" {
                            let old = old.and_then(|old| old.get(list.len()).copied());
                            list.push(self.command(index, old)?);
                        }
                    }
                }
                _ => {
                    let old = old.and_then(|old| old.entry.get(state.entry.len()).copied());
                    state.entry.push(self.command(index, old)?);
                }
            }
        }
        if let Some(next) = follow.filter(|_| !has_transitions && !stops) {
            let evaluator = ALWAYS.to_vec();
            let goes_on = ReadCondition { is_implied: true, target: Some(next), evaluator, ..ReadCondition::default() };
            state.conditions.push(goes_on);
        }
        self.machine.states.insert(id, state);
        Ok(())
    }

    /// `follow` is where the last state in it goes on to. `of_state`: it isn't in another transition.
    fn transition(
        &mut self,
        index: usize,
        old: Option<ConditionId>,
        follow: Option<i64>,
        of_state: bool,
    ) -> Read<ReadCondition> {
        let model = self.model;
        let old = old.map(|old| &model[old]);
        let comment = self.nodes[index].comment.take();
        let node = &self.nodes[index];
        let text = node.text;
        let always = ReadCondition { comment, evaluator: ALWAYS.to_vec(), ..ReadCondition::default() };
        if node.is_goto() {
            if !of_state {
                return Err(node.fail(0, "ESD_Script_Goto_In_Transition", &[]));
            }
            return Ok(ReadCondition { target: Some(self.goto(index, text, 0)?), ..always });
        }

        let colon = plain(text).find(|(_, letter, depth)| *letter == ':' && *depth == 0);
        let Some((colon, ..)) = colon else { return Err(node.fail(text.len(), "ESD_Script_Expected_Colon", &[])) };
        let (head, word) = (&text[..colon], first_word(text));
        let test = Written::new(&head[word.len()..], word.len());
        let evaluator = match word {
            "else" | "always" if test.text.is_empty() => ALWAYS.to_vec(),
            "else" | "always" => return Err(node.fail(word.len(), "ESD_Script_Else_Has_Test", &[&word])),
            _ if test.text.is_empty() => return Err(node.fail(word.len(), "ESD_Script_Expected_Test", &[])),
            _ => self.expression(node, test, old.map(|old| &old.evaluator[..]), None)?,
        };
        let mut condition = ReadCondition { evaluator, ..always };

        let tail = Written::new(&text[colon + 1..], colon + 1);
        match tail.text {
            "" => {}
            "pass" => return Ok(condition),
            goto if goto.starts_with("goto") => {
                condition.target = Some(self.goto(index, goto, tail.offset)?);
                return Ok(condition);
            }
            _ => return Err(node.fail(colon + 1, "ESD_Script_Expected_Block", &[])),
        }

        // Its commands, then the transitions in it, then where it leads
        let children = node.children.clone();
        for (place, index) in children.iter().copied().enumerate() {
            let child = &self.nodes[index];
            let fail = |key, args: &[&dyn ToString]| Err(child.fail(0, key, args));
            match child.text {
                "pass" => {}
                _ if condition.target.is_some() => return fail("ESD_Script_After_Target", &[]),
                goto if child.is_goto() => condition.target = Some(self.goto(index, goto, 0)?),
                _ if child.is_state() => {
                    condition.target = Some(self.states(&children[place..], follow)?);
                    break;
                }
                _ if child.is_transition() => {
                    let old = old.and_then(|old| old.subconditions.get(condition.subconditions.len()).copied());
                    condition.subconditions.push(self.transition(index, old, follow, false)?);
                }
                word @ ("stop" | "while:" | "exit:") => {
                    return fail("ESD_Script_Not_In_Transition", &[&word.trim_end_matches(':')]);
                }
                _ if !condition.subconditions.is_empty() => return fail("ESD_Script_Pass_Commands_First", &[]),
                _ => {
                    let old = old.and_then(|old| old.pass.get(condition.pass.len()).copied());
                    condition.pass.push(self.command(index, old)?);
                }
            }
        }
        Ok(condition)
    }

    /// `goto 5`, at an offset of a line.
    fn goto(&mut self, node: usize, text: &str, offset: usize) -> Read<i64> {
        let node = &self.nodes[node];
        let number = text.strip_prefix("goto").filter(|rest| rest.starts_with(char::is_whitespace)).map(str::trim);
        let Some(to) = number.filter(|number| is_int(number)).and_then(|number| number.parse().ok()) else {
            return Err(node.fail(offset, "ESD_Script_Bad_Goto", &[]));
        };
        self.machine.jumps.push((node.line, node.column + offset + 5, to));
        Ok(to)
    }

    fn command(&mut self, index: usize, old: Option<CommandId>) -> Read<ReadCommand> {
        let comment = self.nodes[index].comment.take();
        let node = &self.nodes[index];
        let text = node.text;
        if node.opens() {
            return Err(node.fail(0, "ESD_Script_Unknown_Block", &[&text]));
        }
        let mut defs: &[ArgDef] = &[];
        let (bank, id, args) = if text == "return" || node.has_word("return") {
            let value = Written::new(&text[6..], 6);
            (7, -1, Some(value).filter(|value| !value.text.is_empty()).into_iter().collect())
        } else {
            let Some((name, open)) = call(text) else {
                return Err(node.fail(0, "ESD_Script_Expected_Command", &[]));
            };
            let close = plain(&text[open..]).find(|(_, letter, depth)| matches!(letter, ')' | ']') && *depth == 1);
            let Some((close, ..)) = close else { return Err(node.fail(open, "ESD_Text_Expected_Close", &[])) };
            let close = open + close;
            if close + 1 != text.len() {
                return Err(node.fail(close + 1, "ESD_Script_After_Command", &[]));
            }
            let args = arguments(node, open + 1, close)?;
            let fail = |key| Err(node.fail(0, key, &[&name]));
            if is_keyword(name) {
                return fail("ESD_Script_Keyword_Call");
            }
            if let Some(machine) = machine_id(name) {
                if !self.defined.contains(&machine) {
                    return fail("ESD_Script_Unknown_Machine");
                }
                let Ok(machine) = i32::try_from(machine) else { return fail("ESD_Script_Bad_Machine_Name") };
                (6, machine, args)
            } else {
                let (bank, id) = match self.names.find(name) {
                    Ok(key) => key,
                    Err(NoCommand::BadNumber) => return Err(node.fail(0, "ESD_Script_Bad_Number", &[])),
                    Err(NoCommand::Ambiguous) => return fail("ESD_Script_Ambiguous_Command"),
                    Err(NoCommand::Unknown) => return fail("ESD_Script_Unknown_Command"),
                };
                let def = self.names.catalog.and_then(|catalog| catalog.command(bank, id));
                defs = def.map_or(&[], |def| &def.args);
                (bank, id, args)
            }
        };
        let old = old.map(|id| (id, &self.model[id]));
        let same = old.filter(|(_, old)| (old.bank, old.id) == (bank, id));
        let mut bytes = Vec::with_capacity(args.len());
        for (index, arg) in args.into_iter().enumerate() {
            let old = same.and_then(|(_, old)| old.args.get(index)).map(Vec::as_slice);
            bytes.push(self.expression(node, arg, old, defs.get(index))?);
        }
        let old = same.filter(|(_, old)| old.args == bytes).map(|(id, _)| id);
        Ok(ReadCommand { old, command: Command::new(bank, id, bytes), comment })
    }

    fn expression(&self, node: &Node, of: Written, old: Option<&[u8]>, arg: Option<&ArgDef>) -> Read<Vec<u8>> {
        let Written { text, offset } = of;
        if text == CALL_DONE_TEXT {
            return Ok(CALL_DONE.to_vec());
        }
        let raw = text.strip_prefix("raw(\"").and_then(|rest| rest.strip_suffix("\")"));
        if let Some(raw) = raw.filter(|raw| raw.bytes().all(|byte| byte.is_ascii_hexdigit())) {
            let (pairs, rest) = raw.as_bytes().as_chunks::<2>();
            if !rest.is_empty() {
                return Err(node.fail(offset, "ESD_Script_Bad_Number", &[]));
            }
            let digit = |digit: u8| char::from(digit).to_digit(16).unwrap_or_default() as u8;
            return Ok(pairs.iter().map(|[high, low]| digit(*high) << 4 | digit(*low)).collect());
        }
        let catalog = self.names.catalog;
        let made = match old {
            Some(old) => recompile(old, text, catalog, arg),
            None => compile(text, catalog, arg),
        };
        made.map_err(|error| {
            // It counts as the page does
            let mut units = 0;
            let at = text.char_indices().find(|(_, letter)| {
                units += letter.len_utf16();
                units > error.position
            });
            node.fail(offset + at.map_or(text.len(), |(at, _)| at), error.key, &[])
        })
    }
}

/// The arguments between two places of a line.
fn arguments<'t>(node: &Node<'t>, start: usize, end: usize) -> Read<Vec<Written<'t>>> {
    let text = &node.text[start..end];
    if text.trim().is_empty() {
        return Ok(Vec::new());
    }
    let commas = plain(text).filter(|(_, letter, depth)| *letter == ',' && *depth == 0).map(|(at, ..)| at);
    let mut from = 0;
    let mut args = Vec::new();
    for to in commas.chain([text.len()]) {
        let arg = Written::new(&text[from..to], start + from);
        if arg.text.is_empty() {
            return Err(node.fail(start + to, "ESD_Script_Empty_Arg", &[]));
        }
        args.push(arg);
        from = to + 1;
    }
    Ok(args)
}
