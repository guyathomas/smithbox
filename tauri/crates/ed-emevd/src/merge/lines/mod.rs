//! EmevdMergeLines. Align exact instructions with the vanilla body, using the landing line of a skip
//! instead of treating its count as a value. A choice can change the destination of a jump, so every
//! rebuilt body is validated before it can be applied.
mod jumps;

use std::collections::{HashMap, HashSet, VecDeque};
use std::ops::Range;
use std::sync::Arc;

use sb_core::merge::alignment::align;
use sb_scripts::emevd::{ArgType, Event, Instruction, Parameter};

use crate::emevd_core::{check, BlockKind, Flow, Layouts, Line, ProblemKind, Script};

type Result<T> = std::result::Result<T, &'static str>;

#[derive(Clone, Copy)]
struct Argument {
    offset: usize,
    kind: ArgType,
}

impl Argument {
    fn of(line: &Line) -> Option<Self> {
        let offset = line.flow_offset?;
        let arg = line.arg_at(offset as i64)?;
        Some(Self { offset, kind: arg.def.arg_type })
    }

    fn put(self, layouts: Layouts, instr: &mut Instruction, value: i64) -> Option<()> {
        let data = layouts.encode(self.kind.from_int(value)?);
        instr.arg_data.get_mut(self.offset..self.offset + data.len())?.copy_from_slice(&data);
        Some(())
    }
}

/// For instructions contributed exclusively by the incoming side, only non-parameterized event calls
/// are allowed to follow an event that the user has renumbered.
pub(super) fn retarget(layouts: Layouts, event: &mut Event, ids: &HashMap<i64, i64>) -> Result<()> {
    if ids.is_empty() {
        return Ok(());
    }
    let changes: Vec<_> = Script::new(layouts, event)
        .lines
        .iter()
        .filter_map(|line| {
            let target = ids.get(&line.starts()?)?;
            Some((line.index, Argument::of(line), *target))
        })
        .collect();
    for (index, arg, id) in changes {
        arg.and_then(|arg| arg.put(layouts, &mut event.instructions[index], id)).ok_or("Call_ID")?;
    }
    Ok(())
}

#[derive(Debug, PartialEq, Eq, Hash)]
struct Key {
    bank: i32,
    id: i32,
    layer: Option<u32>,
    bytes: Vec<u8>,
    params: Vec<(i64, i64, i32)>,
}

#[derive(Default)]
struct Info {
    skip: Option<(Argument, usize)>,
    goto: Option<(Argument, i32)>,
    dynamic_goto: bool,
    label: Option<i32>,
    call: Option<(Argument, i64)>,
    params: Vec<Parameter>,
}

struct Side {
    event: Arc<Event>,
    info: Vec<Info>,
    issues: HashMap<ProblemKind, usize>,
    calls: HashMap<[u8; 8], usize>,
}

fn issues(script: &Script) -> HashMap<ProblemKind, usize> {
    let mut counts = HashMap::new();
    for problem in check(script, None, None) {
        *counts.entry(problem.kind).or_default() += 1;
    }
    counts
}

fn calls(script: &Script) -> HashMap<[u8; 8], usize> {
    let mut counts = HashMap::new();
    for line in &script.lines {
        if line.kind == BlockKind::Call && line.flow_offset == Some(4) && !line.call_target_is_param {
            if let Some(data) = line.instruction.arg_data.first_chunk::<8>() {
                *counts.entry(*data).or_default() += 1;
            }
        }
    }
    counts
}

impl Side {
    fn of(layouts: Layouts, event: Arc<Event>) -> Result<(Self, Vec<Key>)> {
        let script = Script::new(layouts, &event);
        if script.bad_params > 0 {
            return Err("Bad_Parameters");
        }
        let mut keys = Vec::with_capacity(script.lines.len());
        let mut info = Vec::with_capacity(script.lines.len());
        for line in &script.lines {
            let instr = line.instruction;
            let mut bytes = instr.arg_data.clone();
            let mut own = Info { label: line.label, ..Default::default() };
            let flow = layouts.flow(instr.bank, instr.id);
            if matches!(flow, Flow::Skip(_) | Flow::Goto(_)) && !matches!(line.kind, BlockKind::Skip | BlockKind::Goto)
            {
                return Err("Undecoded_Flow");
            }
            if line.kind == BlockKind::Skip {
                if line.flow_is_param() {
                    return Err("Parameter_Skip");
                }
                let arg = Argument::of(line).ok_or("Undecoded_Flow")?;
                bytes.get_mut(arg.offset..arg.offset + arg.kind.size()).ok_or("Undecoded_Flow")?.fill(0);
                let target = line.index.checked_add(1).and_then(|i| i.checked_add(line.skip_count?));
                own.skip = Some((arg, target.ok_or("Skip_Target")?));
            }
            own.dynamic_goto = line.kind == BlockKind::Goto && line.flow_is_param();
            if line.kind == BlockKind::Goto && !line.flow_is_param() {
                own.goto = Argument::of(line).zip(line.goto_label.filter(|&id| id >= 0));
            }
            own.call = Argument::of(line).zip(line.starts());
            info.push(own);
            keys.push(Key { bank: instr.bank, id: instr.id, layer: instr.layer, bytes, params: vec![] });
        }
        for param in &event.parameters {
            let index = param.instruction_index as usize;
            info.get_mut(index).ok_or("Bad_Parameters")?.params.push(param.clone());
            keys[index].params.push((param.target_start_byte, param.source_start_byte, param.byte_count));
        }
        let issues = issues(&script);
        let calls = calls(&script);
        Ok((Self { event, info, issues, calls }, keys))
    }
}

/// Index on each side. The same instruction present on both sides must keep both provenances
/// when resolving control flow. A line present on both takes the local instruction.
#[derive(Clone, Copy, Debug)]
struct Pair {
    mine: Option<usize>,
    other: Option<usize>,
}

impl Pair {
    fn mine(index: usize) -> Self {
        Self { mine: Some(index), other: None }
    }

    fn other(index: usize) -> Self {
        Self { mine: None, other: Some(index) }
    }

    fn both((mine, other): (usize, usize)) -> Self {
        Self { mine: Some(mine), other: Some(other) }
    }
}

pub(super) struct Hunk(pub [Range<usize>; 3]);

enum Segment {
    Line(Pair),
    Choice(usize),
}

pub(super) struct Lines {
    base: Side,
    mine: Side,
    other: Side,
    mine_to_base: Vec<Option<usize>>,
    other_to_base: Vec<Option<usize>>,
    segments: Vec<Segment>,
    pub hunks: Vec<Hunk>,
    pub warnings: Vec<String>,
}

fn inverse(map: &[Option<usize>], count: usize) -> Vec<Option<usize>> {
    let mut output = vec![None; count];
    for (index, &key) in map.iter().enumerate() {
        if let Some(key) = key {
            output[key] = Some(index);
        }
    }
    output
}

impl Lines {
    pub fn merge(layouts: Layouts, base: Arc<Event>, mine: Arc<Event>, other: Arc<Event>) -> Result<Self> {
        let (base, v) = Side::of(layouts, base)?;
        let (mine, m) = Side::of(layouts, mine)?;
        let (other, o) = Side::of(layouts, other)?;
        let slots = |side: &Side| {
            side.event.parameters.iter().map(|p| (p.source_start_byte, p.byte_count)).collect::<HashSet<_>>()
        };
        let [vs, ms, os] = [&base, &mine, &other].map(slots);
        if ms != vs && os != vs && ms != os {
            return Err("Parameters_Changed");
        }
        let vm = align(v.len(), m.len(), |i, j| v[i] == m[j]).ok_or("Too_Large")?;
        let vo = align(v.len(), o.len(), |i, j| v[i] == o[j]).ok_or("Too_Large")?;
        let mut result = Self {
            base,
            mine,
            other,
            mine_to_base: inverse(&vm, m.len()),
            other_to_base: inverse(&vo, o.len()),
            segments: vec![],
            hunks: vec![],
            warnings: vec![],
        };
        let mut starts = [0; 3];
        for i in 0..v.len() {
            let (Some(j), Some(k)) = (vm[i], vo[i]) else { continue };
            result.chunk([&v, &m, &o], starts, [i, j, k]);
            result.segments.push(Segment::Line(Pair::both((j, k))));
            starts = [i + 1, j + 1, k + 1];
        }
        result.chunk([&v, &m, &o], starts, [v.len(), m.len(), o.len()]);
        // A plan that cannot safely take either of the two simple choices is a whole-body conflict.
        for take in [false, true] {
            if take && result.hunks.is_empty() {
                break;
            }
            let (_, warnings) = result.build(layouts, |_| take, &HashMap::new())?;
            for warning in warnings {
                if !result.warnings.contains(&warning) {
                    result.warnings.push(warning);
                }
            }
        }
        Ok(result)
    }

    fn chunk(&mut self, keys: [&[Key]; 3], starts: [usize; 3], ends: [usize; 3]) {
        let [v, m, o] = std::array::from_fn(|i| starts[i]..ends[i]);
        let (vk, mk, ok) = (&keys[0][v.clone()], &keys[1][m.clone()], &keys[2][o.clone()]);
        let out = &mut self.segments;
        if mk == vk {
            out.extend(o.map(Pair::other).map(Segment::Line));
        } else if ok == vk {
            out.extend(m.map(Pair::mine).map(Segment::Line));
        } else if mk == ok {
            out.extend(m.zip(o).map(Pair::both).map(Segment::Line));
        } else if v.is_empty() {
            // Simultaneous insertions: the k-th equal instruction is paired with its k-th copy.
            let mut waiting = HashMap::<&Key, VecDeque<usize>>::new();
            for i in m {
                waiting.entry(&keys[1][i]).or_default().push_back(out.len());
                out.push(Segment::Line(Pair::mine(i)));
            }
            for j in o {
                if let Some(index) = waiting.get_mut(&keys[2][j]).and_then(VecDeque::pop_front) {
                    if let Segment::Line(pair) = &mut out[index] {
                        pair.other = Some(j);
                    }
                } else {
                    out.push(Segment::Line(Pair::other(j)));
                }
            }
        } else {
            out.push(Segment::Choice(self.hunks.len()));
            self.hunks.push(Hunk([v, m, o]));
        }
    }

    fn selected(&self, take: impl Fn(usize) -> bool) -> Vec<Pair> {
        let mut output = vec![];
        for segment in &self.segments {
            match *segment {
                Segment::Line(line) => output.push(line),
                Segment::Choice(index) => {
                    let [_, m, o] = self.hunks[index].0.clone();
                    if take(index) {
                        output.extend(o.map(Pair::other));
                    } else {
                        output.extend(m.map(Pair::mine));
                    }
                }
            }
        }
        output
    }

    fn line(&self, pair: Pair) -> (&Instruction, &Info) {
        let (side, index) = match pair {
            Pair { mine: Some(i), .. } => (&self.mine, i),
            Pair { other: Some(i), .. } => (&self.other, i),
            _ => unreachable!("an output line is contributed by at least one side"),
        };
        (&side.event.instructions[index], &side.info[index])
    }

    pub fn build(
        &self,
        layouts: Layouts,
        take: impl Fn(usize) -> bool,
        ids: &HashMap<i64, i64>,
    ) -> Result<(Event, Vec<String>)> {
        let lines = self.selected(take);
        let mut event =
            Event { instructions: Vec::with_capacity(lines.len()), parameters: vec![], ..(*self.mine.event).clone() };
        for (index, &pair) in lines.iter().enumerate() {
            let (instr, info) = self.line(pair);
            let mut instr = instr.clone();
            if pair.mine.is_none() {
                if let Some((arg, id)) = info.call {
                    if let Some(&new_id) = ids.get(&id) {
                        arg.put(layouts, &mut instr, new_id).ok_or("Call_ID")?;
                    }
                }
            }
            event.instructions.push(instr);
            event
                .parameters
                .extend(info.params.iter().map(|p| Parameter { instruction_index: index as i64, ..p.clone() }));
        }
        self.jumps(layouts, &lines, &mut event.instructions)?;
        let merged = Script::new(layouts, &event);
        for (kind, count) in issues(&merged) {
            let value = |side: &Side| side.issues.get(&kind).copied().unwrap_or(0);
            let [v, m, o] = [&self.base, &self.mine, &self.other].map(value);
            if count > m.max(o).max((m + o).saturating_sub(v)) {
                return Err("Adds_Problem");
            }
        }
        let mut warnings = vec![];
        for (key, count) in calls(&merged) {
            if count > 1
                && [&self.mine, &self.other]
                    .iter()
                    .all(|side| side.calls.get(&key).copied().unwrap_or_default() < count)
            {
                let bytes: String = key.iter().map(|b| format!("{b:02X}")).collect();
                warnings.push(format!("Duplicate_Initialize:{bytes}"));
            }
        }
        warnings.sort();
        Ok((event, warnings))
    }
}
