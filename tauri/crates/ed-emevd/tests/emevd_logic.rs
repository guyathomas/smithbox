//! `tests/fixtures/emevd_core` is made by `parity-app/Generators/ScriptEmevdCore.cs`: made-up events of every game with layouts,
//! and what C# makes of them, as short texts. The functions here write the same texts from what the Rust makes of the events.
//!
//! What differs on purpose, and so isn't compared:
//!
//! - The byte order of the file. C# reads arguments as little-endian always: [`big_endian_files_read_the_same`].
//! - Blocks nest at most 200 deep. There is an event with exactly that many: [`blocks_nest_200_deep_at_most`].
//! - An edit that adds lines doesn't give them the parameters that point past the end of the event. These edits have the outcome
//!   "?", and [`World::edit`] checks what the Rust does then.
//! - Numbers of parameters that C# cuts to 32 bits: a parameter of line 0x1_0000_0000 isn't one of line 0. None is in the events.
//! - `inline` has no answer when a parameter has less than no byte, or nearly as many as an int holds. C# throws an exception, for
//!   which the fixtures have no answer either.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;

use ed_emevd::emevd_core::*;
use sb_scripts::emevd::{
    ArgRole, DecodedArg, Emevd, EmevdCatalog, Event, Game, InstrDef, Instruction, Parameter, RestBehaviorType,
};
use serde_json::Value;

const GAMES: [&str; 11] = ["ER", "DS3", "BB", "SDT", "AC6", "NR", "DS1", "DS1R", "DS2", "DS2S", "DB_NT"];

fn fixture(name: &str) -> Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/emevd_core").join(format!("{name}.json"));
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

fn catalog(game: &str) -> EmevdCatalog {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../src/Smithbox.Data/Assets/EMEVD/Layouts");
    EmevdCatalog::from_json(&std::fs::read_to_string(folder.join(format!("{game}.json"))).unwrap()).unwrap()
}

// ---- Texts ----

fn hash(text: &str) -> String {
    let hash =
        text.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, b| (hash ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
    format!("{hash:016x}")
}

/// Compares a text with one that is only a hash when it is long. Long texts are shown from the first difference on.
#[track_caller]
fn assert_text(found: &str, expected: &str, at: &str) {
    if found == expected || expected.strip_prefix('#').is_some_and(|expected| hash(found) == expected) {
        return;
    }
    let same = found.chars().zip(expected.chars()).take_while(|(a, b)| a == b).count().saturating_sub(40);
    let cut = |text: &str| text.chars().skip(same).take(400).collect::<String>();
    panic!("{at}\n   Rust: {}\n     C#: {}", cut(found), cut(expected));
}

fn strings<'v>(value: &'v Value, name: &str) -> Vec<&'v str> {
    value[name].as_array().map(|list| list.iter().map(|text| text.as_str().unwrap()).collect()).unwrap_or_default()
}

fn text<'v>(value: &'v Value, name: &str) -> &'v str {
    value[name].as_str().unwrap_or_default()
}

fn join(items: impl IntoIterator<Item = impl ToString>, separator: &str) -> String {
    items.into_iter().map(|item| item.to_string()).collect::<Vec<_>>().join(separator)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02X}")).collect()
}

fn from_hex(text: &str) -> Vec<u8> {
    text.as_bytes().chunks(2).map(|two| u8::from_str_radix(std::str::from_utf8(two).unwrap(), 16).unwrap()).collect()
}

fn numbers<T: std::str::FromStr<Err: std::fmt::Debug>>(text: &str) -> Vec<T> {
    text.split(',').filter(|number| !number.is_empty()).map(|number| number.parse().unwrap()).collect()
}

/// `0-3 5 7-9`
fn runs(numbers: &[usize]) -> String {
    let mut runs: Vec<(usize, usize)> = Vec::new();
    for number in numbers {
        match runs.last_mut() {
            Some((_, to)) if *to + 1 == *number => *to = *number,
            _ => runs.push((*number, *number)),
        }
    }
    join(runs.iter().map(|(from, to)| if from == to { from.to_string() } else { format!("{from}-{to}") }), " ")
}

fn text_of(line: &Instruction) -> String {
    let mut text = format!("{}.{}", line.bank, line.id);
    if !line.arg_data.is_empty() {
        write!(text, ":{}", hex(&line.arg_data)).unwrap();
    }
    if let Some(layer) = line.layer {
        write!(text, "/{layer}").unwrap();
    }
    text
}

fn text_of_param(param: &Parameter) -> String {
    let Parameter { instruction_index, target_start_byte, source_start_byte, byte_count, unk_id } = param;
    format!("{instruction_index},{target_start_byte},{source_start_byte},{byte_count},{unk_id}")
}

fn text_of_event(event: &Event) -> String {
    let offset = Some(event.empty_parameters_offset).filter(|offset| *offset != -1).map(|offset| offset.to_string());
    let name = event.name.as_deref().unwrap_or_default();
    let head = format!("{};{};{name};{}", event.id, event.rest_behavior as i32, offset.unwrap_or_default());
    let lines = join(event.instructions.iter().map(text_of), " ");
    format!("{}|{lines}|{}", head.trim_end_matches(';'), join(event.parameters.iter().map(text_of_param), " "))
}

fn instruction_of(text: &str) -> Instruction {
    let (text, layer) = text.split_once('/').map_or((text, None), |(text, layer)| (text, layer.parse().ok()));
    let (key, args) = text.split_once(':').unwrap_or((text, ""));
    let (bank, id) = key.split_once('.').unwrap();
    Instruction { bank: bank.parse().unwrap(), id: id.parse().unwrap(), arg_data: from_hex(args), layer }
}

fn event_of(text: &str) -> Event {
    let parts: Vec<_> = text.split('|').collect();
    let [head, lines, params] = parts[..] else { panic!("{text}") };
    let head: Vec<_> = head.split(';').collect();
    let param = |text: &str| {
        let parts: Vec<i64> = numbers(text);
        Parameter {
            instruction_index: parts[0],
            target_start_byte: parts[1],
            source_start_byte: parts[2],
            byte_count: parts[3].try_into().unwrap(),
            unk_id: parts[4].try_into().unwrap(),
        }
    };
    let rest = [RestBehaviorType::Default, RestBehaviorType::Restart, RestBehaviorType::End];
    Event {
        id: head[0].parse().unwrap(),
        rest_behavior: head.get(1).map_or(rest[0], |index| rest[index.parse::<usize>().unwrap()]),
        name: head.get(2).filter(|name| !name.is_empty()).map(|name| (*name).to_owned()),
        empty_parameters_offset: head.get(3).map_or(-1, |offset| offset.parse().unwrap()),
        instructions: lines.split_whitespace().map(instruction_of).collect(),
        parameters: params.split_whitespace().map(param).collect(),
    }
}

/// An instruction with its parameters after it: `2003.66:00000000<4,0,4,1`
fn clip_of(text: &str) -> ClipLine {
    let mut parts = text.split('<');
    let Instruction { bank, id, arg_data, layer } = instruction_of(parts.next().unwrap());
    let param = |text: &str| {
        let parts: Vec<i64> = numbers(text);
        ClipParam { target: parts[0], source: parts[1], size: parts[2] as i32, unk_id: parts[3] as i32 }
    };
    ClipLine { bank, id, args: arg_data, layer, params: parts.map(param).collect() }
}

// ---- What the Rust makes of an event ----

fn text_of_line(event: &Event, line: &Line) -> String {
    use BlockKind::*;
    let mut text = String::from(match line.kind {
        Condition => "C",
        Wait => "W",
        Skip => "S",
        End => "E",
        Goto => "G",
        Label => "L",
        ControlFlow => "F",
        Call => "I",
        Command => "M",
        Unknown => "U",
    });
    let mut add = |name: &str, value: Option<String>| {
        if let Some(value) = value {
            write!(text, "{name}{value}").unwrap();
        }
    };
    add("!", line.is_cap.then(String::new));
    add("f", line.flow_offset.map(|offset| offset.to_string()));
    add("n", line.skip_count.map(|count| count.to_string()));
    add("g", line.goto_label.map(|label| label.to_string()));
    add("l", line.label.map(|label| label.to_string()));
    add("t", line.call_target.map(|target| target.to_string()));
    add("*", line.call_target_is_param.then(String::new));
    match flag_target(line) {
        FlagTarget::NoSuchArg => {}
        FlagTarget::ByParameter => add("y", Some("*".to_owned())),
        FlagTarget::Id(id) => add("y", Some(id.to_string())),
    }
    for param in &line.params {
        let index = event.parameters.iter().position(|other| std::ptr::eq(other, *param)).unwrap();
        add("p", Some(format!("{}:{index}", param.target_start_byte)));
    }
    text
}

fn names_of(line: &Line) -> String {
    let arg = |arg: &DecodedArg| {
        let passed = if is_passed(line, arg) { "^" } else { "" };
        let param = line.param_name(arg).unwrap_or_default();
        format!("{}@{}={}/{}{passed} {param}", arg_name(arg), arg.offset, int_of(arg.value), id_of(arg.value))
    };
    format!("{}|{}|{}", line.name(), line.key(), join(line.args().iter().map(arg), "|"))
}

fn text_of_spans(lanes: usize, spans: &[Span]) -> String {
    let mark = |is_there: bool, mark: &'static str| if is_there { mark } else { "" };
    let span = |s: &Span| format!("{}-{}.{}{}{}", s.from, s.to, s.lane, mark(s.is_goto, "g"), mark(s.broken, "!"));
    if spans.is_empty() {
        return String::new();
    }
    format!("{lanes}: {}", join(spans.iter().map(span), " "))
}

fn text_of_counts<'c>(counts: impl IntoIterator<Item = (&'c usize, &'c usize)>) -> String {
    join(counts.into_iter().collect::<BTreeMap<_, _>>().iter().map(|(line, count)| format!("{line}:{count}")), " ")
}

fn text_of_tree(nodes: &[Node]) -> String {
    let node = |node: &Node| {
        let mut text = String::new();
        if !node.conditions.is_empty() {
            write!(text, "({})", join(&node.conditions, ",")).unwrap();
        }
        let kind = match node.kind {
            NodeKind::Line => '_',
            NodeKind::Skip => 'S',
            NodeKind::Goto => 'G',
            NodeKind::Switch => 'W',
        };
        write!(text, "{kind}{}", node.line).unwrap();
        if let Some(level) = node.exit_level {
            write!(text, "^{level}").unwrap();
        }
        if node.is_block() {
            write!(text, "[{}]", text_of_tree(&node.body)).unwrap();
        }
        if let Some(line) = node.else_line {
            write!(text, "e{line}[{}]", text_of_tree(&node.else_part)).unwrap();
        }
        if node.kind == NodeKind::Switch {
            write!(text, "d[{}]", text_of_tree(&node.default)).unwrap();
        }
        for case in &node.cases {
            write!(text, "c[{}]", text_of_tree(case)).unwrap();
        }
        text
    };
    join(nodes.iter().map(node), " ")
}

fn text_of_row(row: &Row) -> String {
    let kind = match row.kind {
        RowKind::Line => "_",
        RowKind::Else => "e",
        RowKind::Case => "c",
        RowKind::Default => "D",
        RowKind::End => "E",
    };
    let mut text = format!("{kind}{}.{}", row.line, row.depth);
    let mut add = |name: &str, value: Option<usize>| {
        if let Some(value) = value {
            write!(text, "{name}{value}").unwrap();
        }
    };
    add(">", row.end_row);
    add("?", row.condition_of);
    if row.is_switch {
        text.push('s');
    }
    if let Some(hidden) = row.hidden {
        write!(text, "h{hidden}").unwrap();
    }
    text
}

fn text_of_place(place: Option<Place>) -> String {
    let Some(place) = place else { return "none".to_owned() };
    let list = match place.list.block {
        None => "*".to_owned(),
        Some((line, Part::Body)) => format!("{line}B"),
        Some((line, Part::Else)) => format!("{line}E"),
        Some((line, Part::Default)) => format!("{line}D"),
        Some((line, Part::Case(index))) => format!("{line}C{index}"),
    };
    format!("{list}<{}", place.before.map_or_else(|| "$".to_owned(), |line| line.to_string()))
}

fn text_of_problem(problem: &Problem) -> String {
    let line = problem.line.map_or_else(|| "-1".to_owned(), |line| line.to_string());
    format!("{:?}@{line} {}", problem.kind, problem.detail)
}

fn is_stored(flag: i64) -> bool {
    flag % 3 != 0
}

/// A part of a query, where `~` stands for none.
fn part(text: &str) -> Option<String> {
    (text != "~").then(|| text.to_owned())
}

fn role_of(name: &str) -> Option<ArgRole> {
    use ArgRole::*;
    [None, Entity, EventFlag, Param, Text, MapId, MapPart].into_iter().find(|role| format!("{role:?}") == name)
}

/// The two files of a fixture: the first has all events but the last ones, which are in the file with the shared events.
struct World<'a> {
    layouts: Layouts<'a>,
    events: Vec<Event>,
    own: usize,
}

impl<'a> World<'a> {
    fn new(catalog: &'a EmevdCatalog, case: &Value) -> Self {
        let events: Vec<_> =
            case["Events"].as_array().unwrap().iter().map(|event| event_of(text(event, "In"))).collect();
        let own = events.len() - case["Common"].as_u64().unwrap() as usize;
        Self { layouts: Layouts::new(catalog, false), events, own }
    }

    fn file_of(&self, index: usize) -> usize {
        usize::from(index >= self.own)
    }

    /// The event that a call starts: one of the calling file, or else a shared one.
    fn find(&self, file: usize, id: i64) -> Option<(usize, &Event)> {
        let files = [&self.events[..self.own], &self.events[self.own..]];
        (file..2).find_map(|file| Some((file, files[file].iter().find(|event| event.id == id)?)))
    }

    fn read(&self, index: usize, expected: &Value, at: &str) {
        let (event, file) = (&self.events[index], self.file_of(index));
        let script = Script::new(self.layouts, event);
        let tree = decompile(&script);
        let assert_field =
            |name: &str, found: String| assert_text(&found, text(expected, name), &format!("{at} {name}"));

        assert_field("Lines", join(script.lines.iter().map(|line| text_of_line(event, line)), " "));
        assert_field("Names", join(script.lines.iter().map(names_of), "\n"));
        let next = [1, 2, 4].map(|size| {
            let next = script.next_slot(size);
            assert_eq!(next.size, size, "{at}");
            next.source
        });
        let counts = format!("{} {} {}", script.bad_params, script.undecoded_lines, join(next, " "));
        assert_field("Counts", format!("{counts} {}", join(&script.slots, " ")));
        assert_field("Spans", text_of_spans(script.lane_count, &script.spans));
        assert_field("Tree", text_of_tree(&tree));

        let compiled = compile(&script, &tree);
        assert_field("Compiled", format!("{} {}", runs(&compiled.order), text_of_counts(&compiled.skip_counts)));
        let structured = structured_lines(&tree);
        let mut lines: Vec<_> = structured.iter().collect();
        lines.sort();
        assert_field("Structured", join(lines, ","));
        let mut drawn: Vec<_> = script.spans.iter().filter(|span| !structured.contains(&span.from)).cloned().collect();
        let lanes = assign_lanes(&mut drawn);
        assert_field("Drawn", text_of_spans(lanes, &drawn));

        let all = rows(&tree, &|_| false);
        assert!(all.hidden.is_empty());
        assert_field("Rows", join(all.rows.iter().map(text_of_row), " "));
        assert_field("Places", join(all.rows.iter().map(|row| text_of_place(place_of(&tree, row))), " "));
        if let Some((collapsed, expected)) = text(expected, "Collapsed").split_once(" => ") {
            let collapsed: Vec<usize> = numbers(collapsed);
            let some = rows(&tree, &|line| collapsed.contains(&line));
            let found = format!("{} {}", join(some.rows.iter().map(text_of_row), " "), text_of_counts(&some.hidden));
            assert_text(&found, expected, &format!("{at} with {collapsed:?} collapsed"));
        }
        assert_eq!(flat_rows(&script).len(), script.lines.len());

        let find = |id| self.find(file, id).map(|(_, event)| event);
        let problems = check(&script, Some(&find), Some(&is_stored));
        assert_eq!(problems.iter().map(text_of_problem).collect::<Vec<_>>(), strings(expected, "Problems"), "{at}");
        for one in text(expected, "Leads").split_whitespace() {
            let Some((lines, leads)) = one.split_once('>') else { panic!("{at}: a hash of selections") };
            assert_eq!(join(unit_leads(&script, &tree, &numbers(lines)), ","), leads, "{at} units of {lines}");
        }

        let mut targets: Vec<i64> = Vec::new();
        for target in script.lines.iter().filter_map(|line| line.call_target) {
            if !targets.contains(&target) {
                targets.push(target);
            }
        }
        let calls = |id: &i64| format!("{id}>{}", join(call_lines(&script, *id).map(|line| line.index), ","));
        assert_field("Calls", join(targets.iter().map(calls), " "));
        let calls = script.lines.iter().filter(|line| line.call_target.is_some());
        assert_field("Inline", join(calls.filter_map(|line| self.inline(event, line, file)), " "));
        assert_field("Uses", self.uses(&script, file));
        for one in strings(expected, "Search") {
            self.search(event, one, at);
        }
        for one in strings(expected, "Mass") {
            self.mass_edit(event, one, at);
        }
    }

    fn search(&self, event: &Event, case: &str, at: &str) {
        let (query, expected) = case.split_once(" => ").unwrap();
        let parts: Vec<_> = query.split('|').collect();
        let query = Query {
            value: part(parts[0]).map(|value| value.parse().unwrap()),
            instruction: part(parts[1]),
            match_floats: parts[2] == "1",
        };
        let hits = search(self.layouts, event, &query);
        let found = join(hits.iter().map(|hit| format!("{} {}", hit.line, hit.what)), "; ");
        assert_text(&found, expected, &format!("{at} search {query:?}"));
    }

    fn mass_edit(&self, event: &Event, case: &str, at: &str) {
        let (query, expected) = case.split_once(" => ").unwrap();
        let parts: Vec<_> = query.split('|').collect();
        let operand = parts[7].parse().unwrap();
        let query = MassQuery {
            from: parts[0].parse().unwrap(),
            to: parts[1].parse().unwrap(),
            role: role_of(parts[2]),
            param: part(parts[3]),
            instruction: part(parts[4]),
            call_targets: parts[5] == "1",
            change: if parts[6] == "Set" { MassChange::Set(operand) } else { MassChange::Add(operand) },
        };
        let changes = plan(self.layouts, event, &query);
        let change = |change: &PlannedChange| {
            assert!(change.is_current(&event.instructions[change.line].arg_data), "{at}");
            let new = change.new_bytes.as_deref().map_or_else(|| "x".to_owned(), hex);
            let PlannedChange { line, offset, old, new: value, what, .. } = change;
            let of = change.arg_type.name();
            format!("{line}.{offset} {of} {old}>{value} {}>{new} {what}", hex(&change.old_bytes))
        };
        let found = join(changes.iter().map(change), "; ");
        assert_text(&found, expected, &format!("{at} mass edit {query:?}"));
    }

    fn inline(&self, event: &Event, call: &Line<'a>, file: usize) -> Option<String>
    where
        Self: 'a,
    {
        let (_, target) = self.find(file, call.call_target?)?;
        let Some(made) = inline(self.layouts, call, target) else {
            return Some(format!("{}>-", call.index));
        };
        let args = made.args.iter().map(|arg| {
            let from = match arg.from {
                CallArg::Fixed => "=".to_owned(),
                CallArg::Unaligned => "?".to_owned(),
                CallArg::Arg(index) => format!("<{index}"),
            };
            let index = |param| event.parameters.iter().position(|other| std::ptr::eq(other, param)).unwrap();
            let param = arg.param.map(|param| format!("p{}", index(param))).unwrap_or_default();
            format!("{}{from}{param}", arg.arg.offset)
        });
        Some(format!("{}>{}({})", call.index, text_of(&made.instruction), join(args, ",")))
    }

    fn uses(&self, script: &Script, file: usize) -> String {
        // The uses borrow what they are found in, so everything is worked out from one borrow of the events
        let find = |file: usize, id: i64| self.find(file, id);
        let text_of_uses = |uses: &[RoleUse<usize>], value: i64| {
            let one = |one: &RoleUse<usize>| {
                let step = |step: &RoleStep<usize>| {
                    let index = self.events.iter().position(|event| std::ptr::eq(event, step.event)).unwrap();
                    format!("{}{index}{}/", ["o", "c"][step.file], step.slot)
                };
                let path: String = one.path.iter().map(step).collect();
                let values = [value, -1, 0x1_FFFF_FFFF, 0x89AB_CDEF].map(|value| format!(",{}", one.value(value)));
                format!("{path}{}.{}*{}{}", one.line.index, one.arg.offset, one.bytes, values.concat())
            };
            join(uses.iter().map(one), "+")
        };
        let mut all = Vec::new();
        for line in &script.lines {
            for arg in line.args() {
                let uses = uses(self.layouts, file, line, arg, &find);
                if !uses.is_empty() {
                    all.push(format!("{}.{}>{}", line.index, arg.offset, text_of_uses(&uses, int_of(arg.value))));
                }
            }
        }
        for slot in &script.slots {
            let uses = slot_uses(self.layouts, file, script.event, *slot, &find);
            all.push(format!("{slot}>{}", text_of_uses(&uses, -2)));
        }
        all.join(" ")
    }

    /// Runs an edit, which is `[+][what] => [outcome]`. One with a + stays.
    fn edit(&mut self, index: usize, case: &str, at: &str) {
        let (what, expected) = case.split_once(" => ").unwrap();
        let at = format!("{at} {what} in {}", text_of_event(&self.events[index]));
        let (stays, what) = what.strip_prefix('+').map_or((false, what), |what| (true, what));
        let event = &self.events[index];
        let script = Script::new(self.layouts, event);
        let mut edit = TreeEdit::new(&script);
        let mut answer = "";
        let is_done = self.run(&mut edit, what, &mut answer);

        let file = self.file_of(index);
        let find = |id| self.find(file, id).map(|(_, event)| event);
        let result = is_done.then(|| finish_checked(&edit, &find));
        if expected == "?" {
            assert_past_the_end(&script, result.as_ref(), &at);
            return;
        }
        let found = match &result {
            None => "-".to_owned(),
            Some(Err(Refusal::Overflow { line, count })) => format!("!{line}:{count}"),
            Some(Err(Refusal::Problems(kinds))) => {
                format!("!{}", join(kinds.iter().map(|kind| format!("{kind:?}")), "+"))
            }
            Some(Ok(result)) => outcome(event, result, &at),
        };
        let expected = match expected.strip_prefix(answer) {
            Some(expected) => expected,
            None => panic!("{at}: whether it can be wrapped"),
        };
        assert_text(&found, expected, &at);
        if let (true, Some(Ok(result))) = (stays, result) {
            let event = &mut self.events[index];
            event.instructions = result.instructions;
            event.parameters = result.parameters;
        }
    }

    fn run(&self, edit: &mut TreeEdit, what: &str, answer: &mut &'static str) -> bool {
        let script = edit.script;
        let words: Vec<_> = what.split_whitespace().collect();
        let leads = |edit: &TreeEdit, lines: &str| unit_leads(script, &edit.tree, &numbers(lines));
        let def = |text: &str| -> &'a InstrDef {
            let (bank, id) = text.split_once('.').unwrap();
            self.layouts.catalog.find(bank.parse().unwrap(), id.parse().unwrap()).unwrap()
        };
        let after = |line: &str| line.parse::<usize>().ok();
        let row = |edit: &TreeEdit, index: &str| {
            let rows = rows(&edit.tree, &|_| false).rows;
            place_of(&edit.tree, &rows[index.parse::<usize>().unwrap()]).unwrap()
        };
        match (words[0], &words[1..]) {
            ("D", [lines]) => edit.delete(&leads(edit, lines)),
            ("C", [lines]) => edit.duplicate(&leads(edit, lines)),
            ("U", [lines]) => edit.step_all(&leads(edit, lines), false),
            ("N", [lines]) => edit.step_all(&leads(edit, lines), true),
            ("M", [lines, to]) => edit.move_to(&leads(edit, lines), row(edit, to)),
            ("L", [line, clip @ ..]) => edit.insert_after(after(line), clip.iter().map(|text| clip_of(text)).collect()),
            ("P", [line, from]) => {
                let (other, lines) = from.split_once(':').unwrap();
                let other = Script::new(self.layouts, &self.events[other.parse::<usize>().unwrap()]);
                let tree = decompile(&other);
                let lines = copy(&other, &tree, &unit_leads(&other, &tree, &numbers(lines)));
                edit.insert_after(after(line), lines)
            }
            ("I", [line, new]) => edit.insert_after(after(line), vec![ClipLine::new(self.layouts, def(new))]),
            ("J", [to, new]) => {
                let top = Place { list: ListOf::EVENT, before: edit.tree.first().map(|node| node.line) };
                let place = if *to == "-1" { top } else { row(edit, to) };
                edit.insert_at(place, vec![ClipLine::new(self.layouts, def(new))])
            }
            ("W", [lines, head]) => {
                let leads = leads(edit, lines);
                *answer = if edit.can_wrap(&leads) { "1" } else { "0" };
                edit.wrap(&leads, def(head))
            }
            _ => panic!("{what}"),
        }
    }
}

/// The event after an edit: the old lines by their numbers, the new ones, the old ones with other bytes, and the parameters.
fn outcome(event: &Event, result: &EditResult, at: &str) -> String {
    let (mut texts, mut run, mut patched, mut new_lines) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let mut patches = event.instructions.clone();
    for patch in &result.patches {
        patches[patch.line].arg_data[patch.offset..patch.offset + patch.bytes.len()].copy_from_slice(&patch.bytes);
    }
    assert_eq!(result.lines.len(), result.instructions.len(), "{at}");
    for (index, (origin, line)) in result.lines.iter().zip(&result.instructions).enumerate() {
        match origin {
            Origin::Old(old) => {
                run.push(*old);
                assert_eq!(line, &patches[*old], "{at}: the patches make another line");
                if *line != event.instructions[*old] {
                    patched.push(format!("~{index}={}", text_of(line)));
                }
            }
            Origin::New(new) => {
                new_lines.push(*new);
                if !run.is_empty() {
                    texts.push(runs(&std::mem::take(&mut run)));
                }
                texts.push(format!("+{}", text_of(line)));
            }
        }
    }
    assert!(new_lines.is_sorted(), "{at}: {new_lines:?}");
    if !run.is_empty() {
        texts.push(runs(&run));
    }
    texts.extend(patched);
    let params = |params: &[Parameter]| join(params.iter().map(text_of_param), " ");
    let is_same = params(&result.parameters) == params(&event.parameters);
    format!("{}|{}", texts.join(" "), if is_same { "=".to_owned() } else { params(&result.parameters) })
}

/// A parameter that points past the end of the event is gone after an edit, and no new line has it.
fn assert_past_the_end(script: &Script, result: Option<&Result<EditResult, Refusal>>, at: &str) {
    let lines = script.lines.len() as i64;
    assert!(script.event.parameters.iter().any(|param| param.instruction_index >= lines), "{at}");
    let Some(Ok(result)) = result else { return };
    let kept =
        |param: &&Parameter| usize::try_from(param.instruction_index).is_ok_and(|line| line < script.lines.len());
    // Those with a line that is there still, as none of these edits deletes any
    let kept = script.event.parameters.iter().filter(kept).count();
    let new = |index: &i64| matches!(result.lines[*index as usize], Origin::New(_));
    let on_new = result.parameters.iter().map(|param| param.instruction_index).filter(new).count();
    assert_eq!(result.parameters.len(), kept + on_new, "{at}");
}

// ---- Tests ----

#[test]
fn control_flow_is_that_of_csharp() {
    let expected = fixture("flow");
    let asked: Vec<(i32, i32)> = strings(&expected, "Asked")
        .iter()
        .flat_map(|line| {
            let (bank, ids) = line.split_once(": ").unwrap();
            let bank = bank.parse().unwrap();
            numbers(ids).into_iter().map(move |id| (bank, id))
        })
        .collect();
    assert!(asked.len() > 2000);
    let games = expected["Games"].as_array().unwrap();
    assert_eq!(games.len(), GAMES.len() + 2);
    for case in games {
        let game = case["Game"].as_str();
        assert_eq!(has_flow(game), case["HasFlow"].as_bool().unwrap(), "{game:?}");
        let flow = asked.iter().filter_map(|(bank, id)| {
            let flow = match Flow::of(game, *bank, *id) {
                Flow::None => return None,
                Flow::Skip(offset) => format!("Skip{offset}"),
                Flow::Goto(offset) => format!("Goto{offset}"),
                Flow::Call(offset) => format!("Call{offset}"),
                flow => format!("{flow:?}"),
            };
            Some(format!("{bank}.{id}={flow}"))
        });
        let expected: Vec<_> = text(case, "Flow").split_whitespace().collect();
        assert_eq!(flow.collect::<Vec<_>>(), expected, "{game:?}");
    }
}

#[test]
fn rules_are_those_of_csharp() {
    let expected = fixture("rules");
    for case in strings(&expected, "OwnFlags") {
        let (parts, flag) = case.rsplit_once('=').unwrap();
        let parts: Vec<_> = parts.split('|').collect();
        let (slot, id, index) = (parts[2].parse().unwrap(), parts[3].parse().unwrap(), parts[4].parse().unwrap());
        let found = own_flag(parts[0], parts[1] == "1", slot, id, index);
        assert_eq!(found.map_or_else(|| "-".to_owned(), |flag| flag.to_string()), flag, "{case}");
    }
    let three =
        |case: &str| -> [String; 3] { case.split(" => ").map(str::to_owned).collect::<Vec<_>>().try_into().unwrap() };
    let bit = |is_true: bool| if is_true { "1" } else { "0" };
    for case in strings(&expected, "Pairs") {
        let [a, b, same] = three(case);
        let (a, b) = (event_of(&a), event_of(&b));
        assert_eq!(bit(same_event(&a, &b)).to_owned() + bit(same_body(&a, &b)), same, "{case}");
    }
    for case in strings(&expected, "Copies") {
        let [event, id, copied] = three(case);
        assert_eq!(text_of_event(&event_of(&event)), event);
        assert_eq!(text_of_event(&copy_event(&event_of(&event), id.parse().unwrap())), copied, "{case}");
    }
    for case in strings(&expected, "Files") {
        let file = |text: &str| {
            let parts: Vec<_> = text.split('|').collect();
            let format = [Game::DarkSouls1, Game::DarkSouls1BE, Game::Bloodborne, Game::DarkSouls3, Game::Sekiro];
            Emevd {
                linked_file_offsets: numbers(parts[1]),
                string_data: from_hex(parts[2]),
                ..Emevd::new(format[parts[0].parse::<usize>().unwrap()])
            }
        };
        let [a, b, same] = three(case);
        assert_eq!(bit(same_properties(&file(&a), &file(&b))), same, "{case}");
    }
    for case in strings(&expected, "FreeIds") {
        let [ids, start, free] = three(case);
        assert_eq!(next_free_id(numbers(&ids), start.parse().unwrap()).to_string(), free, "{case}");
    }
    for case in strings(&expected, "Ranges") {
        let (name, range) = case.split_once('=').unwrap();
        assert_eq!(format!("{:?}", range_of(sb_scripts::emevd::ArgType::from_name(name).unwrap())), range, "{name}");
    }
    let games = strings(&expected, "New");
    assert_eq!(games.len(), GAMES.len());
    for case in games {
        let mut banks = case.split_whitespace();
        let game = banks.next().unwrap();
        let catalog = catalog(game);
        let layouts = Layouts::new(&catalog, false);
        assert_eq!(banks.clone().count(), catalog.classes.len());
        for (class, expected) in catalog.classes.values().zip(banks) {
            let new = |def| text_of(&ClipLine::new(layouts, def).instruction());
            let found = join(class.instructions.values().map(new), " ");
            assert_text(&found, &expected.replace(&format!("{}=", class.bank), "#"), game);
        }
    }
}

/// Every event, and then the edits of each.
fn compare_game(game: &str) {
    let catalog = catalog(game);
    let cases = fixture(game);
    let (mut events, mut edits) = (0, 0);
    for (number, case) in cases.as_array().unwrap().iter().enumerate() {
        let mut world = World::new(&catalog, case);
        let expected = case["Events"].as_array().unwrap();
        for (index, expected) in expected.iter().enumerate() {
            let input = text(expected, "In");
            assert_eq!(text_of_event(&world.events[index]), input);
            world.read(index, expected, &format!("{game} {number}.{index} {input}\n  "));
            events += 1;
        }

        let own: Vec<_> = world.events[..world.own].iter().collect();
        let find = |id| world.find(0, id).map(|(_, event)| event);
        let problems = check_own_flags(world.layouts, text(case, "File"), &own, &find, &is_stored);
        let problems = problems.iter().map(|(event, one)| format!("{}: {}", own[*event].id, text_of_problem(one)));
        assert_eq!(problems.collect::<Vec<_>>(), strings(case, "OwnFlags"), "{game} {number}");

        for (index, expected) in expected.iter().enumerate() {
            for (nth, edit) in strings(expected, "Edits").into_iter().enumerate() {
                world.edit(index, edit, &format!("{game} {number}.{index} edit {nth}"));
                edits += 1;
            }
        }
    }
    println!("{game}: {events} events, {edits} edits");
    assert!(events > 10 && edits > 50);
}

#[test]
fn elden_ring_is_that_of_csharp() {
    compare_game("ER");
}

#[test]
fn dark_souls_3_is_that_of_csharp() {
    compare_game("DS3");
}

#[test]
fn bloodborne_and_sekiro_are_those_of_csharp() {
    compare_game("BB");
    compare_game("SDT");
}

#[test]
fn armored_core_and_nightreign_are_those_of_csharp() {
    compare_game("AC6");
    compare_game("NR");
    compare_game("DB_NT");
}

#[test]
fn early_games_are_those_of_csharp() {
    compare_game("DS1");
    compare_game("DS1R");
    compare_game("DS2");
    compare_game("DS2S");
}

// ---- Hostile input ----

fn line_of(bank: i32, id: i32, args: &[u8]) -> Instruction {
    Instruction { bank, id, arg_data: args.to_vec(), layer: None }
}

/// Long events that a damaged or hostile file could have.
fn long_events(many: usize) -> Vec<(&'static str, Event)> {
    let skip = |count: u8| line_of(1000, 3, &[count, 0, 0, 0]);
    let goto = |label: u8| line_of(1000, 103, &[label, 0, 0, 0]);
    let goto_if = |label: u8| line_of(1000, 101, &[label, 0, 0, 0]);
    let label = |id: i32| line_of(1014, id, &[]);
    let command = || line_of(2000, 2, &[0; 4]);
    let condition = || line_of(0, 0, &[0; 4]);
    let event = |lines: Vec<Instruction>| Event {
        id: 1000,
        instructions: lines,
        parameters: Vec::new(),
        rest_behavior: RestBehaviorType::Default,
        name: None,
        empty_parameters_offset: -1,
    };
    let times = |make: &dyn Fn(usize) -> Instruction| (0..many).map(make).collect::<Vec<_>>();
    let ending = |mut lines: Vec<Instruction>, end: Vec<Instruction>| {
        lines.extend(end);
        event(lines)
    };
    vec![
        ("skips in each other", event(times(&|_| skip(255)))),
        ("skips that cross", event(times(&|at| skip((at % 200 + 3) as u8)))),
        ("skips to one line", event(times(&|at| skip((255 - at % 256) as u8)))),
        ("gotos without a label", event(times(&|at| goto((at % 7) as u8)))),
        ("gotos to one label", ending(times(&|_| goto(0)), vec![label(0)])),
        ("gotos to one label, the last one without", ending(times(&|_| goto_if(0)), vec![goto_if(9), label(0)])),
        ("gotos to labels that cross", ending(times(&|at| goto((at % 21) as u8)), (0..21).map(label).collect())),
        ("gotos and commands", ending(times(&|at| if at % 2 == 0 { goto(0) } else { command() }), vec![label(0)])),
        (
            "blocks beside each other",
            event(times(&|at| if at % 2 == 0 { goto((at % 5) as u8) } else { label((at % 5) as i32) })),
        ),
        ("a goto to each label", event(times(&|at| if at < many / 2 { goto(3) } else { label((at % 21) as i32) }))),
        ("conditions", ending(times(&|_| condition()), vec![goto_if(0), label(0)])),
        ("conditions between gotos", event(times(&|at| if at % 3 == 0 { goto_if(0) } else { condition() }))),
        ("switches in each other", {
            let switch = |at: usize| match at % 6 {
                0 => goto_if(1),
                1 => goto_if(2),
                2 => command(),
                3 => goto(4),
                4 => label(1),
                _ => goto(4),
            };
            ending(times(&switch), (0..many / 6).flat_map(|_| [label(2), label(4)]).collect())
        }),
        ("commands", event(times(&|_| command()))),
        ("calls", event(times(&|_| line_of(2000, 0, &[0, 0, 0, 0, 0xE8, 3, 0, 0, 1, 0, 0, 0])))),
        ("instructions without a layout", event(times(&|at| line_of(-7, i32::MIN + at as i32, &[1, 2, 3])))),
    ]
}

/// Fails when a step takes many times what it does, as one does that looks at every line for each line.
#[track_caller]
fn in_time<R>(what: &str, name: &str, run: impl FnOnce() -> R) -> R {
    let start = std::time::Instant::now();
    let result = run();
    let took = start.elapsed();
    assert!(took.as_secs() < 20, "{what} of {name} took {took:?}");
    result
}

/// Everything but edits with an event.
fn read_all(layouts: Layouts, event: &Event, name: &str) {
    let script = in_time("Script::new", name, || Script::new(layouts, event));
    let tree = in_time("decompile", name, || decompile(&script));
    let compiled = in_time("compile", name, || compile(&script, &tree));
    assert!(compiled.order.iter().copied().eq(0..event.instructions.len()), "{name}");
    for (line, count) in &compiled.skip_counts {
        assert_eq!(script.lines[*line].skip_count, Some(*count), "{name}");
    }
    let all = in_time("rows", name, || rows(&tree, &|line| line % 3 == 0));
    let some = all.rows.iter().step_by(all.rows.len() / 100 + 1);
    in_time("place_of", name, || some.filter_map(|row| place_of(&tree, row)).count());
    in_time("structured_lines", name, || structured_lines(&tree));
    in_time("check", name, || check(&script, Some(&|_| Some(event)), Some(&is_stored)));
    in_time("check_own_flags", name, || {
        check_own_flags(layouts, "m10_00_00_00", &[event, event], &|_| Some(event), &is_stored)
    });
    in_time("call_lines", name, || call_lines(&script, 1000).count());
    in_time("search", name, || {
        search(layouts, event, &Query { value: Some(i64::MIN), match_floats: true, ..Query::default() })
    });
    for operand in [i64::MIN, i64::MAX] {
        let query = MassQuery {
            from: i64::MIN,
            to: i64::MAX,
            role: None,
            param: None,
            instruction: None,
            call_targets: true,
            change: MassChange::Add(operand),
        };
        in_time("plan", name, || plan(layouts, event, &query));
    }
    let every: Vec<_> = (0..script.lines.len() + 2).collect();
    let leads = in_time("unit_leads", name, || unit_leads(&script, &tree, &every));
    in_time("copy", name, || copy(&script, &tree, &leads));
}

/// Every edit of all lines of an event.
fn edit_all(layouts: Layouts, event: &Event, name: &str) {
    let script = Script::new(layouts, event);
    let every: Vec<_> = (0..script.lines.len()).collect();
    let find = |_| Some(event);
    let run = |what: &str, edit: &dyn Fn(&mut TreeEdit, &[usize]) -> bool| {
        in_time(what, name, || {
            let mut tree = TreeEdit::new(&script);
            let leads = unit_leads(&script, &tree.tree, &every);
            edit(&mut tree, &leads).then(|| finish_checked(&tree, &find))
        })
    };
    let def = |id| layouts.catalog.find(1000, id).unwrap();
    let top = Place { list: ListOf::EVENT, before: Some(0) };
    run("delete", &|edit, leads| edit.delete(&leads[..leads.len() / 2]));
    run("duplicate", &|edit, leads| edit.duplicate(leads));
    run("step_all up", &|edit, leads| edit.step_all(leads.get(1..).unwrap_or_default(), false));
    run("step_all down", &|edit, leads| edit.step_all(&leads[..leads.len().saturating_sub(1)], true));
    run("move_to", &|edit, leads| edit.move_to(leads.get(1..).unwrap_or_default(), top));
    run("wrap in a skip", &|edit, leads| edit.wrap(leads, def(3)));
    run("wrap in a goto", &|edit, leads| edit.wrap(leads, def(103)));
    // Units in each other, and lines that aren't there, as no caller should ask for
    let odd: Vec<_> = every.iter().rev().copied().chain([usize::MAX]).collect();
    run("duplicate of units in each other", &|edit, _| edit.duplicate(&odd[..odd.len().min(300)]));
    run("delete of units in each other", &|edit, _| edit.delete(&odd));
}

/// Parameters all over the event and past its end.
fn with_params(mut event: Event) -> Event {
    let lines = event.instructions.len() as i64;
    let param = |at: i64| Parameter {
        instruction_index: at * 7919 % (lines + 5),
        target_start_byte: 100 + at % 9,
        source_start_byte: at,
        byte_count: 1,
        unk_id: 0,
    };
    event.parameters = (0..lines).map(param).collect();
    event
}

#[test]
fn repeated_condition_copies_keep_their_line_numbers_and_parameters() {
    let catalog = catalog("ER");
    let layouts = Layouts::new(&catalog, false);
    let leads = [10, 9, 8, 0, 0, 3, 11, 5, 4];
    let event = with_params(long_events(10).into_iter().find(|(name, _)| *name == "conditions").unwrap().1);
    let script = Script::new(layouts, &event);
    let mut together = TreeEdit::new(&script);
    let mut separate = TreeEdit::new(&script);
    assert!(together.duplicate(&leads));
    for lead in leads {
        assert!(separate.duplicate(&[lead]));
    }
    assert_eq!(together.added, separate.added);
    assert_eq!(together.finish(), separate.finish());
}

#[test]
fn long_events_are_read_in_time() {
    let catalog = catalog("ER");
    for (name, event) in long_events(60_000) {
        read_all(Layouts::new(&catalog, false), &with_params(event), name);
    }
}

/// With all lines selected each unit is looked for in the whole event, so these are shorter.
#[test]
fn long_events_are_edited_in_time() {
    let catalog = catalog("ER");
    for (name, event) in long_events(2_000) {
        edit_all(Layouts::new(&catalog, false), &with_params(event), name);
    }
}

#[test]
fn random_events_do_no_harm() {
    let numbers = [i64::MIN, i64::MAX, -1, 0, 1, 4, 1 << 32, (1 << 32) + 4, i64::from(i32::MAX), i64::from(i32::MIN)];
    let counts = [i32::MIN, i32::MAX, -1, 0, 1, 2, 4];
    for game in GAMES {
        let catalog = catalog(game);
        let defs: Vec<_> = catalog.classes.values().flat_map(|class| class.instructions.values()).collect();
        let flows: Vec<_> = defs.iter().filter(|def| (1000..=1014).contains(&def.bank)).copied().collect();
        let mut state = 0x9E37_79B9_7F4A_7C15_u64;
        let mut next = move |below: usize| {
            state = state.wrapping_mul(0x5851_F42D_4C95_7F2D).wrapping_add(0x1405_7B7E_F767_814F);
            (state >> 33) as usize % below
        };
        for round in 0..150 {
            let mut lines = Vec::new();
            for _ in 0..next(30) {
                let def = if next(3) > 0 { flows[next(flows.len())] } else { defs[next(defs.len())] };
                let size = ClipLine::new(Layouts::new(&catalog, false), def).args.len() + 4 * (next(8) / 7);
                let args: Vec<u8> =
                    (0..size).map(|_| if next(3) == 0 { next(256) as u8 } else { next(8) as u8 }).collect();
                lines.push(line_of(def.bank, def.id, &args));
            }
            let mut number =
                |near: usize| if next(2) == 0 { numbers[next(numbers.len())] } else { next(near + 2) as i64 };
            let mut params = Vec::new();
            for at in 0..12 {
                params.push(Parameter {
                    instruction_index: number(lines.len()),
                    target_start_byte: number(12),
                    source_start_byte: number(24),
                    byte_count: counts[(at + round) % counts.len()],
                    unk_id: i32::MAX,
                });
            }
            let mut event = event_of("1000;0||");
            (event.instructions, event.parameters) = (lines, params);
            for big_endian in [false, true] {
                let layouts = Layouts::new(&catalog, big_endian);
                read_all(layouts, &event, "a random event");
                let script = Script::new(layouts, &event);
                for size in [i32::MIN, -1, 0, 4, i32::MAX] {
                    script.next_slot(size);
                }
                // An event that starts itself, and one line of it as the target of each call
                let find = |file: (), _| Some((file, &event));
                for line in &script.lines {
                    let mut target = event.clone();
                    target.instructions = vec![line.instruction.clone()];
                    let _ = inline(layouts, line, &target);
                    for arg in line.args() {
                        uses(layouts, (), line, arg, &find)
                            .iter()
                            .for_each(|one| assert!(one.value(i64::MIN) <= 1 << 32));
                    }
                }
                for slot in &script.slots {
                    slot_uses(layouts, (), &event, *slot, &find);
                }
                if game != "DS2" && game != "DS2S" && catalog.find(1000, 103).is_some() {
                    edit_all(layouts, &event, "a random event");
                }
            }
        }
    }
}

/// C# reads what is in these files as little-endian, so there is nothing of its to compare with.
#[test]
fn big_endian_files_read_the_same() {
    let catalog = catalog("DS1");
    let (little, big) = (Layouts::new(&catalog, false), Layouts::new(&catalog, true));
    let mut compared = 0;
    for case in fixture("DS1").as_array().unwrap() {
        for event in World::new(&catalog, case).events {
            let script = Script::new(little, &event);
            let mut turned = event.clone();
            for (line, to) in script.lines.iter().zip(&mut turned.instructions) {
                for arg in line.args() {
                    let bytes = big.encode(arg.value);
                    to.arg_data[arg.offset..arg.offset + bytes.len()].copy_from_slice(&bytes);
                }
            }
            let turned = Script::new(big, &turned);
            for (a, b) in script.lines.iter().zip(&turned.lines) {
                assert_eq!(text_of_line(&event, a), text_of_line(turned.event, b));
                assert_eq!(names_of(a), names_of(b));
                compared += 1;
            }
            assert_eq!(decompile(&script), decompile(&turned));
        }
    }
    assert!(compared > 100);
}

/// The fixtures of Elden Ring have an event with 200 blocks in each other, which is the same in C#.
#[test]
fn blocks_nest_200_deep_at_most() {
    let catalog = catalog("ER");
    let (_, event) = long_events(1_000).into_iter().find(|(name, _)| *name == "skips to one line").unwrap();
    let script = Script::new(Layouts::new(&catalog, false), &event);
    let rows = rows(&decompile(&script), &|_| false).rows;
    assert_eq!(rows.iter().map(|row| row.depth).max(), Some(200));
}
