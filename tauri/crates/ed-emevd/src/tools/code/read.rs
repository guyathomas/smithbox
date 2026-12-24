//! A script read back (`EmevdCode.Read.cs`): all of it, or the first thing that is wrong with it.
//!
//! An event is the one of the file with its ID, in the order of the file when several have the same.

use std::collections::{HashMap, HashSet, VecDeque};

use sb_scripts::emevd::{pack_args, ArgDef, ArgType, ArgValue, Event, Instruction, Parameter, RestBehaviorType};

use super::names::{digits, slot};
use super::write::{form, offsets_of, types_of, Language};
use crate::emevd_core::{compile, range_of, BlockKind, ClipParam, Flow, Node, NodeKind, Script};

/// What is wrong with a script, or likely isn't meant: a text of the program, and where.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodeProblem {
    pub line: usize,
    /// In UTF-16 units, as the page counts.
    pub column: usize,
    pub key: &'static str,
    pub args: Vec<String>,
}

/// A script as the events that it stands for.
#[derive(Debug, Default)]
pub struct ReadCode {
    pub events: Vec<ReadEvent>,
    pub warnings: Vec<CodeProblem>,
    /// Events of the file that it doesn't have.
    pub removed: usize,
    pub is_reordered: bool,
}

#[derive(Debug)]
pub struct ReadEvent {
    /// Its place in the file. `None` for a new one.
    pub old: Option<usize>,
    /// Another than in the file. Those that are new are too.
    pub is_changed: bool,
    pub event: Event,
    pub comment: Option<String>,
    /// One for each instruction.
    pub comments: Vec<Option<String>>,
}

impl ReadCode {
    /// How many events are changed, and how many are new.
    pub fn counts(&self) -> (usize, usize) {
        let changed = self.events.iter().filter(|event| event.is_changed && event.old.is_some()).count();
        (changed, self.events.iter().filter(|event| event.old.is_none()).count())
    }

    pub fn is_changed(&self) -> bool {
        self.is_reordered || self.removed > 0 || self.counts() != (0, 0)
    }
}

type Read<T> = Result<T, CodeProblem>;

/// A line of the script without its indentation and comment, and the lines that are indented under it.
struct Statement<'t> {
    line: usize,
    /// In bytes, as every column here until the problem is told.
    column: usize,
    indent: usize,
    text: &'t str,
    /// The lines with nothing but a comment before it.
    comment: Option<String>,
    children: Vec<usize>,
}

impl<'t> Statement<'t> {
    fn opens(&self) -> bool {
        self.text.ends_with(':')
    }

    fn head(&self) -> &'t str {
        self.text.strip_suffix(':').map_or(self.text, str::trim_end)
    }

    fn fail(&self, key: &'static str, args: Vec<String>) -> CodeProblem {
        self.fail_at(self.column, key, args)
    }

    fn fail_at(&self, column: usize, key: &'static str, args: Vec<String>) -> CodeProblem {
        CodeProblem { line: self.line, column, key, args }
    }
}

/// Up to a `#` that isn't in quotes.
fn without_comment(text: &str) -> &str {
    let mut is_quoted = false;
    let end = text.bytes().position(|byte| {
        is_quoted ^= byte == b'"';
        byte == b'#' && !is_quoted
    });
    &text[..end.unwrap_or(text.len())]
}

/// Whether a line begins with this word.
fn is_word(head: &str, word: &str) -> bool {
    head.strip_prefix(word).is_some_and(|rest| rest.is_empty() || rest.starts_with([' ', '\t']))
}

/// The lines by their indentation, with those that aren't indented.
fn statements<'t>(lines: &[&'t str]) -> Read<(Vec<Statement<'t>>, Vec<usize>)> {
    let mut all: Vec<Statement> = Vec::new();
    let mut top = Vec::new();
    // Each list that is open: its indentation, and the line it belongs to
    let mut open: Vec<(usize, Option<usize>)> = vec![(0, None)];
    let mut comment: Option<String> = None;
    for (line, text) in lines.iter().enumerate() {
        let column = text.len() - text.trim_start_matches([' ', '\t']).len();
        let step = |indent: usize, byte| if byte == b'\t' { (indent / 4 + 1) * 4 } else { indent + 1 };
        let indent = text.bytes().take(column).fold(0, step);
        let rest = &text[column..];
        if rest.is_empty() {
            continue;
        }
        if let Some(said) = rest.strip_prefix('#') {
            let said = said.trim_end();
            let said = said.strip_prefix(' ').unwrap_or(said);
            comment = Some(comment.map_or_else(|| said.to_owned(), |before| format!("{before}\n{said}")));
            continue;
        }
        let text = without_comment(rest).trim_end();
        let statement = Statement { line, column, indent, text, comment: comment.take(), children: Vec::new() };
        let mut current = open[open.len() - 1];
        let list = |of: Option<usize>, all: &[Statement], top: &[usize]| match of {
            Some(of) => all[of].children.last().copied(),
            None => top.last().copied(),
        };
        if indent > current.0 {
            let owner = list(current.1, &all, &top);
            let owner = owner.filter(|owner| all[*owner].opens() && all[*owner].children.is_empty());
            current = (indent, Some(owner.ok_or_else(|| statement.fail("EMEVD_Code_Bad_Indent", vec![]))?));
            open.push(current);
        } else {
            while open.len() > 1 && indent < current.0 {
                open.pop();
                current = open[open.len() - 1];
            }
            if indent != current.0 {
                return Err(statement.fail("EMEVD_Code_Bad_Indent", vec![]));
            }
        }
        let index = all.len();
        all.push(statement);
        match current.1 {
            Some(owner) => all[owner].children.push(index),
            None => top.push(index),
        }
    }
    // A line comes before those under it
    for statement in &all {
        if statement.opens() && statement.children.is_empty() {
            let at = statement.column + statement.text.len() - 1;
            return Err(statement.fail_at(at, "EMEVD_Code_Empty_Block", vec![]));
        }
    }
    Ok((all, top))
}

/// Reads a script against the events of the file it was written from.
pub fn read(language: Language, text: &str, file: &[&Event]) -> Result<ReadCode, CodeProblem> {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let lines: Vec<&str> = text.split('\n').collect();
    let told = |problem: CodeProblem| {
        let before = lines.get(problem.line).map(|line| &line[..line.floor_char_boundary(problem.column)]);
        CodeProblem { column: before.unwrap_or_default().encode_utf16().count(), ..problem }
    };
    let mut code = read_events(language, &lines, file).map_err(told)?;
    code.warnings = code.warnings.into_iter().map(told).collect();
    Ok(code)
}

fn read_events(language: Language, lines: &[&str], file: &[&Event]) -> Read<ReadCode> {
    let (all, top) = statements(lines)?;
    if top.is_empty() && !file.is_empty() {
        return Err(CodeProblem { line: 0, column: 0, key: "EMEVD_Code_No_Events", args: vec![] });
    }
    let has_ids = file.iter().any(|event| event.parameters.iter().any(|param| param.unk_id != 0));
    let mut old: HashMap<i64, VecDeque<usize>> = HashMap::new();
    file.iter().enumerate().for_each(|(index, event)| old.entry(event.id).or_default().push_back(index));

    let mut code = ReadCode::default();
    let mut seen = HashSet::new();
    for statement in top.into_iter().map(|index| &all[index]) {
        let (id, rest) = header(statement)?;
        let mut reader = Reader::new(language, &all);
        let tree = reader.block(&statement.children, 0)?;
        reader.finish(&tree)?;
        let place = old.get_mut(&id).and_then(VecDeque::pop_front);
        let before = place.map(|place| file[place]);
        let is_same = before.is_some_and(|before| reader.is_same(before, rest));
        let parameters = match before.filter(|_| is_same) {
            Some(before) => before.parameters.clone(),
            None => reader.parameters(before, has_ids),
        };
        code.events.push(ReadEvent {
            old: place,
            is_changed: !is_same,
            comment: statement.comment.clone(),
            comments: reader.sources.iter().map(|source| all[*source].comment.clone()).collect(),
            event: Event { instructions: reader.instructions, parameters, ..Event::new(id, rest) },
        });
        code.warnings.append(&mut reader.warnings);
        if !seen.insert(id) {
            code.warnings.push(statement.fail("EMEVD_Code_Duplicate_Event", vec![id.to_string()]));
        }
    }
    code.removed = old.values().map(VecDeque::len).sum();
    code.is_reordered = !code.events.iter().map(|event| event.old).eq((0..file.len()).map(Some));
    Ok(code)
}

/// `event 11002800 restart:`
fn header(statement: &Statement) -> Read<(i64, RestBehaviorType)> {
    let head = statement.head();
    let parts: Vec<_> = head.split([' ', '\t']).filter(|part| !part.is_empty()).collect();
    let (id, rest) = match parts[..] {
        ["event", id, rest] if statement.opens() => (id, rest),
        _ if statement.indent == 0 && !is_word(head, "event") => {
            return Err(statement.fail("EMEVD_Code_Expected_Event", vec![]));
        }
        _ => return Err(statement.fail("EMEVD_Code_Bad_Event", vec![])),
    };
    let fail = |at: Option<usize>, key, text: &str| {
        Err(statement.fail_at(statement.column + at.unwrap_or_default(), key, vec![text.to_owned()]))
    };
    let Ok(number) = id.parse() else { return fail(statement.text.find(id), "EMEVD_Code_Bad_Number", id) };
    let rest = match rest.to_ascii_lowercase().as_str() {
        "default" => RestBehaviorType::Default,
        "restart" => RestBehaviorType::Restart,
        "end" => RestBehaviorType::End,
        "unknown3" => RestBehaviorType::Unknown3,
        _ => return fail(statement.text.rfind(rest), "EMEVD_Code_Bad_Rest", rest),
    };
    Ok((number, rest))
}

/// An argument as it is written, and where.
#[derive(Clone, Copy)]
struct Argument<'t> {
    text: &'t str,
    column: usize,
}

/// Those between the brackets, split at the commas that aren't in quotes.
fn arguments(text: &str, column: usize) -> Vec<Argument<'_>> {
    if text.trim().is_empty() {
        return Vec::new();
    }
    let (mut is_quoted, mut start) = (false, column);
    let parts = text.split(|letter| {
        is_quoted ^= letter == '"';
        letter == ',' && !is_quoted
    });
    parts
        .map(|part| {
            let at = start + part.len() - part.trim_start().len();
            start += part.len() + 1;
            Argument { text: part.trim(), column: at }
        })
        .collect()
}

/// Where an argument is written in its line, in bytes, and its offset in the instruction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ArgSpan {
    pub start: usize,
    pub end: usize,
    pub offset: usize,
}

/// One line of a script as it is typed, for what is shown about its words: an event with nothing but its instruction. `None` when it
/// isn't one, or can't be read.
pub fn read_line(language: Language, text: &str) -> Option<(Event, Vec<ArgSpan>)> {
    let column = text.len() - text.trim_start().len();
    let code = without_comment(&text[column..]).trim();
    let statement = Statement { line: 0, column, indent: 0, text: code, comment: None, children: Vec::new() };
    let head = statement.head();
    let head = if is_word(head, "else") { head[4..].trim() } else { head };
    if head.is_empty() {
        return None;
    }
    let all = [statement];
    let mut reader = Reader::new(language, &all);
    reader.instruction(0, head, all[0].opens(), usize::MAX - 1).ok()?;
    let parameters = reader.params.iter().map(|(line, param)| param.at(*line)).collect();
    let event = Event { instructions: reader.instructions, parameters, ..Event::default() };
    Some((event, reader.spans))
}

struct Reader<'r, 't> {
    language: Language<'r>,
    all: &'r [Statement<'t>],
    instructions: Vec<Instruction>,
    /// The statement of each instruction.
    sources: Vec<usize>,
    /// The instruction, and the parameter that writes it.
    params: Vec<(usize, ClipParam)>,
    spans: Vec<ArgSpan>,
    /// Instructions with `break`.
    exits: Vec<usize>,
    /// The first `else` of each block, `switch` and such, by the instruction that heads it.
    heads: HashMap<usize, usize>,
    warnings: Vec<CodeProblem>,
}

/// What was made of an instruction.
struct Made {
    index: usize,
    exit_level: Option<usize>,
    flow: Flow,
}

impl<'r, 't> Reader<'r, 't> {
    fn new(language: Language<'r>, all: &'r [Statement<'t>]) -> Self {
        Self {
            language,
            all,
            instructions: Vec::new(),
            sources: Vec::new(),
            params: Vec::new(),
            spans: Vec::new(),
            exits: Vec::new(),
            heads: HashMap::new(),
            warnings: Vec::new(),
        }
    }

    /// `depth` is how many blocks are around these lines.
    fn block(&mut self, statements: &[usize], depth: usize) -> Read<Vec<Node>> {
        let all = self.all;
        let mut nodes = Vec::new();
        let mut rest = statements.iter().copied().peekable();
        while let Some(index) = rest.next() {
            let statement = &all[index];
            let (head, opens) = (statement.head(), statement.opens());
            let fail = |key, args| Err(statement.fail(key, args));
            match head {
                "pass" if opens => return fail("EMEVD_Code_Bad_Statement", vec![]),
                "pass" => continue,
                "default" | "case" => return fail("EMEVD_Code_Stray", vec![head.to_owned()]),
                _ if is_word(head, "else") => {
                    // Up to a space, as in C#
                    let word = head.split(' ').next().unwrap_or_default();
                    return fail("EMEVD_Code_Stray", vec![word.to_owned()]);
                }
                _ if is_word(head, "event") => return fail("EMEVD_Code_Nested_Event", vec![]),
                "switch" if !opens => return fail("EMEVD_Code_Bad_Statement", vec![]),
                "switch" => {
                    let mut node = self.switch(index, depth)?;
                    if let Some(default) = rest.next_if(|next| all[*next].text == "default:") {
                        node.default = self.block(&all[default].children, depth + 2)?;
                    }
                    while let Some(case) = rest.next_if(|next| all[*next].text == "case:") {
                        node.cases.push(self.block(&all[case].children, depth + 2)?);
                    }
                    if node.cases.is_empty() {
                        return fail("EMEVD_Code_Switch_No_Case", vec![]);
                    }
                    nodes.push(node);
                    continue;
                }
                _ => {}
            }
            let made = self.instruction(index, head, opens, depth)?;
            if !opens {
                nodes.push(Node { exit_level: made.exit_level, ..Node::line(made.index) });
                continue;
            }
            let kind = match made.flow {
                Flow::Skip(_) => NodeKind::Skip,
                Flow::Goto(_) => NodeKind::Goto,
                _ => {
                    let name = head.split('(').next().unwrap_or_default().trim();
                    return fail("EMEVD_Code_Not_Block", vec![name.to_owned()]);
                }
            };
            let mut node = Node { kind, ..Node::line(made.index) };
            node.body = self.block(&statement.children, depth + 1)?;
            if let Some(other) = rest.next_if(|next| is_word(all[*next].head(), "else")) {
                node.else_line = Some(self.else_line(other, kind, depth)?);
                node.else_part = self.block(&all[other].children, depth + 1)?;
            }
            nodes.push(node);
        }
        Ok(nodes)
    }

    fn else_line(&mut self, index: usize, kind: NodeKind, depth: usize) -> Read<usize> {
        let statement = &self.all[index];
        if !statement.opens() {
            return Err(statement.fail("EMEVD_Code_Bad_Statement", vec![]));
        }
        let names = self.language.names;
        let jump = statement.head()[4..].trim();
        if !jump.is_empty() {
            return Ok(self.instruction(index, jump, true, depth)?.index);
        }
        if kind != NodeKind::Skip {
            return Err(statement.fail("EMEVD_Code_Goto_Else_Jump", vec![names.name(1000, 103)]));
        }
        Ok(self.instruction(index, &format!("{}()", names.name(1000, 3)), true, depth)?.index)
    }

    /// The gotos of a switch, the first of which heads it.
    fn switch(&mut self, index: usize, depth: usize) -> Read<Node> {
        let mut lines = Vec::new();
        for child in &self.all[index].children {
            let statement = &self.all[*child];
            if statement.opens() || statement.head() == "pass" {
                return Err(statement.fail("EMEVD_Code_Switch_Lines", vec![]));
            }
            let made = self.instruction(*child, statement.head(), false, depth + 1)?;
            lines.push(Node { exit_level: made.exit_level, ..Node::line(made.index) });
        }
        // What opens a block has lines in it
        let first = lines.remove(0).line;
        self.heads.insert(first, index);
        Ok(Node { kind: NodeKind::Switch, body: lines, ..Node::line(first) })
    }

    /// `Name(args)`, perhaps with a layer. When it opens a block, or is an else line, a skip goes without its count.
    fn instruction(&mut self, index: usize, text: &str, opens: bool, depth: usize) -> Read<Made> {
        let statement = &self.all[index];
        // An else line has something before it
        let column = statement.column + statement.text.find(text).unwrap_or_default();
        let fail = |column, key, args| Err(statement.fail_at(column, key, args));
        let (Some(open), Some(close)) = (text.find('(').filter(|open| *open > 0), text.rfind(')')) else {
            return fail(column, "EMEVD_Code_Expected_Instruction", vec![]);
        };
        let name = text[..open].trim();
        let is_name = |name: &str| name.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'_');
        if close < open || name.is_empty() || !is_name(name) {
            return fail(column, "EMEVD_Code_Expected_Instruction", vec![]);
        }
        let after: Vec<_> = text[close + 1..].trim().split([' ', '\t']).filter(|part| !part.is_empty()).collect();
        let layer = match after[..] {
            [] => None,
            ["layer", layer] if digits::<u32>(layer).is_some() => digits(layer),
            _ => return fail(column + close + 1, "EMEVD_Code_Bad_Layer", vec![]),
        };
        let args = arguments(&text[open + 1..close], column + open + 1);
        if name == "raw" {
            return self.raw(index, column, &args, layer);
        }

        let Language { layouts, names } = self.language;
        let Some((bank, id)) = names.instruction(name) else {
            return fail(column, "EMEVD_Code_Unknown_Instruction", vec![name.to_owned()]);
        };
        let Some(def) = layouts.catalog.find(bank, id) else {
            return fail(column, "EMEVD_Code_No_Layout", vec![name.to_owned()]);
        };
        let flow = layouts.flow(bank, id);
        let omitted = usize::from(opens && matches!(flow, Flow::Skip(_)));
        let Some(form) = form(def, args.len() + omitted) else {
            let required = (def.args.iter().take_while(|arg| !arg.optional).count() as i64) - omitted as i64;
            let most = def.args.len() as i64 - omitted as i64;
            let wanted = match def.repeat_last_arg {
                true => format!("{required}–…"),
                false if required == most => required.to_string(),
                false => format!("{required}–{most}"),
            };
            let args = vec![name.to_owned(), wanted, args.len().to_string()];
            return fail(column, "EMEVD_Code_Arg_Count", args);
        };
        let (types, offsets) = (types_of(&form), offsets_of(&form));
        let flow_index = flow.offset().and_then(|flow| offsets.iter().position(|offset| *offset == flow));
        if omitted > 0 && flow_index.is_none() {
            return fail(column, "EMEVD_Code_Not_Skip", vec![name.to_owned()]);
        }

        let mut written = args.iter();
        let mut values = Vec::with_capacity(form.len());
        let mut exit_level = None;
        let mut misfit = None;
        for (at, (def, offset)) in form.iter().zip(&offsets).enumerate() {
            let nothing = def.arg_type.from_int(0).unwrap_or(ArgValue::F32(0.0));
            if omitted > 0 && flow_index == Some(at) {
                values.push(nothing);
                continue;
            }
            let Some(&argument) = written.next() else { break };
            let Argument { text, column } = argument;
            self.spans.push(ArgSpan { start: column, end: column + text.len(), offset: *offset });
            if text.is_empty() {
                return fail(column, "EMEVD_Code_Empty_Arg", vec![]);
            }
            if is_word(text, "break") {
                if !matches!(flow, Flow::Skip(_)) || flow_index != Some(at) {
                    return fail(column, "EMEVD_Code_Break_Here", vec![]);
                }
                let count = text[5..].trim();
                let blocks = if count.is_empty() { Some(1) } else { digits::<i32>(count).filter(|count| *count > 0) };
                let Some(blocks) = blocks else {
                    return fail(column, "EMEVD_Code_Bad_Number", vec![count.to_owned()]);
                };
                let level = blocks as usize - 1;
                if level > depth {
                    let args = vec![blocks.to_string(), (depth + 1).to_string()];
                    return fail(column, "EMEVD_Code_Break_Too_Far", args);
                }
                exit_level = Some(level);
                values.push(nothing);
                continue;
            }
            // A parameter, perhaps with what the file has under it
            let (left, under) = match text.split_once('=') {
                Some((left, under)) => (left, Some(Argument { text: under.trim(), column: column + left.len() + 1 })),
                None => (text, None),
            };
            let value = match slot(left.trim()) {
                Some(slot) => {
                    let param = ClipParam { target: *offset as i64, source: slot.source, size: slot.size, unk_id: 0 };
                    self.params.push((self.instructions.len(), param));
                    under
                }
                None => Some(argument),
            };
            values.push(match value {
                Some(value) => match self.value(statement, value, def)? {
                    Ok(value) => value,
                    // Told when the others are read
                    Err(_) => {
                        misfit = misfit.or(Some((argument, types[at])));
                        nothing
                    }
                },
                None => nothing,
            });
        }
        if let Some((Argument { text, column }, of)) = misfit {
            let (least, most) = range_of(of);
            let args = vec![text.to_owned(), of.name().to_owned(), least.to_string(), most.to_string()];
            return fail(column, "EMEVD_Code_Out_Of_Range", args);
        }
        let arg_data = pack_args(&values, layouts.big_endian)
            .map_err(|_| statement.fail_at(column, "EMEVD_Code_Internal", vec![]))?;
        let index = self.add(index, Instruction { bank, id, arg_data, layer }, exit_level.is_some());
        Ok(Made { index, exit_level, flow })
    }

    fn add(&mut self, statement: usize, instruction: Instruction, is_exit: bool) -> usize {
        let index = self.instructions.len();
        self.instructions.push(instruction);
        self.sources.push(statement);
        if is_exit {
            self.exits.push(index);
        }
        index
    }

    /// `raw(2003, 66, "01000000", X0_4@0)`
    fn raw(&mut self, index: usize, column: usize, args: &[Argument], layer: Option<u32>) -> Read<Made> {
        let statement = &self.all[index];
        let fail = |column, key, args| Err(statement.fail_at(column, key, args));
        let [bank, id, bytes, params @ ..] = args else { return fail(column, "EMEVD_Code_Raw_Form", vec![]) };
        let number = |of: &Argument| {
            digits::<i32>(of.text)
                .ok_or_else(|| statement.fail_at(of.column, "EMEVD_Code_Bad_Number", vec![of.text.to_owned()]))
        };
        let (bank, id) = (number(bank)?, number(id)?);
        let hex = bytes.text.strip_prefix('"').and_then(|hex| hex.strip_suffix('"'));
        let Some(hex) = hex else { return fail(bytes.column, "EMEVD_Code_Raw_Form", vec![]) };
        let hex = hex.replace(' ', "");
        let digit = |byte: &u8| char::from(*byte).to_digit(16);
        let digits_of: Option<Vec<u32>> = hex.as_bytes().iter().map(digit).collect();
        let Some(digits_of) = digits_of.filter(|digits| digits.len().is_multiple_of(2)) else {
            return fail(bytes.column, "EMEVD_Code_Bad_Hex", vec![]);
        };
        let arg_data = digits_of.as_chunks::<2>().0.iter().map(|[high, low]| (high * 16 + low) as u8).collect();
        for param in params {
            let parsed = param.text.split_once('@').and_then(|(of, target)| {
                let of = slot(of.trim())?;
                Some(ClipParam { target: digits(target.trim())?, source: of.source, size: of.size, unk_id: 0 })
            });
            let Some(parsed) = parsed else { return fail(param.column, "EMEVD_Code_Raw_Param", vec![]) };
            self.params.push((self.instructions.len(), parsed));
        }
        let flow = self.language.layouts.flow(bank, id);
        let index = self.add(index, Instruction { bank, id, arg_data, layer }, false);
        Ok(Made { index, exit_level: None, flow })
    }

    /// A number, or the name of one of the values that the argument can have. The inner error is a number that doesn't fit.
    fn value(&self, statement: &Statement, written: Argument, def: &ArgDef) -> Read<Result<ArgValue, i64>> {
        let Argument { text, column } = written;
        let fail = |key, args| Err(statement.fail_at(column, key, args));
        if text.is_empty() {
            return fail("EMEVD_Code_Empty_Arg", vec![]);
        }
        if def.arg_type == ArgType::F32 {
            let number = text.strip_suffix(['f', 'F']).unwrap_or(text).trim();
            return match float(number) {
                Some(value) => Ok(Ok(ArgValue::F32(value))),
                None => fail("EMEVD_Code_Bad_Number", vec![text.to_owned()]),
            };
        }
        let list = def.enum_key.as_deref();
        let value = match integer(text) {
            Some(value) => value,
            None if text.starts_with(|letter: char| letter.is_ascii_alphabetic() || letter == '_') => {
                let Language { layouts, names } = self.language;
                match names.value(list, text) {
                    Some(value) => value,
                    None => {
                        let list = list.and_then(|list| layouts.catalog.find_enum(list));
                        return match list {
                            Some(list) => {
                                fail("EMEVD_Code_Unknown_Value", vec![text.to_owned(), list.display_name().to_owned()])
                            }
                            None => fail("EMEVD_Code_No_Enum", vec![text.to_owned(), def.display_name()]),
                        };
                    }
                }
            }
            None if float(text).is_some() => return fail("EMEVD_Code_Not_Integer", vec![text.to_owned()]),
            None => return fail("EMEVD_Code_Bad_Number", vec![text.to_owned()]),
        };
        Ok(def.arg_type.from_int(value).ok_or(value))
    }

    /// Whether each block is headed by what can head it, which only shows now that the instructions are there. Then the counts of the
    /// skips are worked out.
    fn finish(&mut self, tree: &[Node]) -> Read<()> {
        let event = self.event();
        let script = Script::new(self.language.layouts, &event);
        self.check(&script, tree)?;
        for exit in &self.exits {
            if script.lines[*exit].kind != BlockKind::Skip {
                return Err(self.all[self.sources[*exit]].fail("EMEVD_Code_Break_Here", vec![]));
            }
        }
        let compiled = compile(&script, tree);
        if let Some(at) = compiled.order.iter().enumerate().position(|(at, line)| at != *line) {
            let source = self.sources[at.min(self.sources.len() - 1)];
            return Err(self.all[source].fail_at(0, "EMEVD_Code_Internal", vec![]));
        }
        let mut counts: Vec<_> = compiled.skip_counts.into_iter().collect();
        counts.sort_unstable();
        for (index, count) in counts {
            let line = &script.lines[index];
            let Some(arg) = line.flow_offset.and_then(|offset| line.arg_at(offset as i64)) else { continue };
            let of = arg.def.arg_type;
            let Some(value) = i64::try_from(count).ok().and_then(|count| of.from_int(count)) else {
                let args = vec![count.to_string(), of.name().to_owned()];
                return Err(self.all[self.sources[index]].fail("EMEVD_Code_Skip_Overflow", args));
            };
            let bytes = self.language.layouts.encode(value);
            self.instructions[index].arg_data[arg.offset..arg.offset + bytes.len()].copy_from_slice(&bytes);
        }

        let event = self.event();
        let script = Script::new(self.language.layouts, &event);
        for span in script.spans.iter().filter(|span| span.broken) {
            let source = &self.all[self.sources[span.from]];
            self.warnings.push(match script.lines[span.from].goto_label.filter(|_| span.is_goto) {
                Some(label) => source.fail("EMEVD_Code_Goto_No_Label", vec![label.to_string()]),
                None => source.fail("EMEVD_Code_Skip_Past_End", vec![]),
            });
        }
        Ok(())
    }

    fn event(&self) -> Event {
        let parameters = self.params.iter().map(|(line, param)| param.at(*line)).collect();
        Event { instructions: self.instructions.clone(), parameters, ..Event::default() }
    }

    /// First all that head a block, then the jumps over an else part, then the switches, inner ones first, as C# has it.
    fn check(&self, script: &Script, tree: &[Node]) -> Read<()> {
        fn collect<'n>(tree: &'n [Node], nodes: &mut Vec<&'n Node>, switches: &mut Vec<&'n Node>) {
            for node in tree {
                nodes.push(node);
                node.parts().for_each(|(_, part)| collect(part, nodes, switches));
                if node.kind == NodeKind::Switch {
                    switches.push(node);
                }
            }
        }
        let (mut nodes, mut switches) = (Vec::new(), Vec::new());
        collect(tree, &mut nodes, &mut switches);
        let source = |line: usize| &self.all[self.sources[line]];
        for node in &nodes {
            let line = &script.lines[node.line];
            let (kind, key) = match node.kind {
                NodeKind::Skip => (BlockKind::Skip, "EMEVD_Code_Not_Skip"),
                NodeKind::Goto => (BlockKind::Goto, "EMEVD_Code_Not_Block"),
                _ => continue,
            };
            if line.kind != kind || line.flow_is_param() {
                return Err(source(node.line).fail(key, vec![line.name()]));
            }
        }
        let mut jumps: Vec<_> = nodes.iter().filter_map(|node| Some((node.else_line?, node.kind))).collect();
        jumps.sort_unstable_by_key(|(line, _)| *line);
        for (other, kind) in jumps {
            let (id, key) = match kind {
                NodeKind::Skip => (3, "EMEVD_Code_Bad_Skip_Else"),
                _ => (103, "EMEVD_Code_Bad_Goto_Else"),
            };
            let line = &script.lines[other];
            let is_jump = matches!(line.kind, BlockKind::Skip | BlockKind::Goto);
            if (line.instruction.bank, line.instruction.id) != (1000, id) || !is_jump {
                return Err(source(other).fail(key, vec![self.language.names.name(1000, id)]));
            }
        }
        for node in switches {
            if script.lines[node.line].kind != BlockKind::Goto {
                return Err(source(node.line).fail("EMEVD_Code_Switch_Goto", vec![]));
            }
            for case in &node.cases {
                let first = case.first();
                let is_label =
                    |first: &&Node| first.kind == NodeKind::Line && script.lines[first.line].kind == BlockKind::Label;
                if !first.as_ref().is_some_and(is_label) {
                    let at = first.map_or_else(|| &self.all[self.heads[&node.line]], |first| source(first.line));
                    return Err(at.fail("EMEVD_Code_Case_Label", vec![]));
                }
            }
        }
        Ok(())
    }

    /// The event of the file has the same instructions, to the byte, and the same parameters in any order.
    fn is_same(&self, old: &Event, rest: RestBehaviorType) -> bool {
        let sorted = |mut params: Vec<(i64, i64, i64, i32)>| {
            params.sort_unstable();
            params
        };
        let place = |of: &Parameter| (of.instruction_index, of.target_start_byte, of.source_start_byte, of.byte_count);
        old.rest_behavior == rest
            && old.instructions == self.instructions
            && sorted(old.parameters.iter().map(place).collect())
                == sorted(self.params.iter().map(|(line, param)| place(&param.at(*line))).collect())
    }

    /// The parameters as a file has them. One that was there keeps its number and its place among those of its line. The others come
    /// after them, with the next numbers where the event has numbers, or the file if the event had no parameters.
    fn parameters(&self, old: Option<&Event>, has_ids: bool) -> Vec<Parameter> {
        let olds = old.map(|old| old.parameters.as_slice()).unwrap_or_default();
        let mut is_used = vec![false; olds.len()];
        let has_ids = if olds.is_empty() { has_ids } else { olds.iter().any(|param| param.unk_id != 0) };
        let mut next = olds.iter().map(|param| param.unk_id).max().map_or(1, |last| last.wrapping_add(1));
        let kind_of = |instructions: &[Instruction], line: i64| {
            let line = instructions.get(usize::try_from(line).ok()?)?;
            Some((line.bank, line.id))
        };
        let mut params: Vec<(usize, usize, Parameter)> = Vec::with_capacity(self.params.len());
        for (line, param) in &self.params {
            let mut new = param.at(*line);
            let kind = kind_of(&self.instructions, *line as i64);
            // In the same line, or else in any with the same instruction
            let find = |is_line: bool| {
                olds.iter().enumerate().position(|(at, old_param)| {
                    let is_param = ClipParam { unk_id: 0, ..ClipParam::of(old_param) } == *param;
                    let of = old_param.instruction_index;
                    let of_kind = || kind_of(&old.expect("it has parameters").instructions, of) == kind;
                    !is_used[at] && is_param && if is_line { of == *line as i64 } else { of_kind() }
                })
            };
            let place = find(true).or_else(|| find(false));
            if let Some(place) = place {
                is_used[place] = true;
                new.unk_id = olds[place].unk_id;
            } else if has_ids {
                new.unk_id = next;
                next = next.wrapping_add(1);
            }
            params.push((*line, place.unwrap_or(usize::MAX), new));
        }
        params.sort_by_key(|(line, place, param)| (*line, *place, param.target_start_byte));
        params.into_iter().map(|(.., param)| param).collect()
    }
}

/// Also with `0x`.
fn integer(text: &str) -> Option<i64> {
    let (is_negative, body) = text.strip_prefix('-').map_or((false, text), |body| (true, body));
    let Some(hex) = body.strip_prefix("0x").or_else(|| body.strip_prefix("0X")) else { return text.parse().ok() };
    if !hex.bytes().all(|digit| digit.is_ascii_hexdigit()) {
        return None;
    }
    let value = i64::from_str_radix(hex, 16).ok()?;
    Some(if is_negative { -value } else { value })
}

/// Rust also takes `inf` and `nan`, which C# writes in another way. Neither is of use in a script.
fn float(text: &str) -> Option<f32> {
    let is_number = text.bytes().all(|byte| byte.is_ascii_digit() || b"+-.eE".contains(&byte));
    text.parse().ok().filter(|value: &f32| is_number && value.is_finite())
}
