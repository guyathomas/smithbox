//! Structural edits of an event (`Framework/EmevdStructureEdit.cs`, and what `GUI/EmevdStructureEditor.cs` checks): deleting,
//! moving, inserting, pasting and wrapping lines. They change a copy of the tree of nested blocks, which is flattened then:
//!
//! - Skips in blocks get the counts that the new tree needs.
//! - Other skips still land on the same line, or on the next one that is left. So lines that come between such a skip and its
//!   target are skipped too.
//! - Parameters stay with their line, go with it, and come along when it is pasted.
//!
//! Labels are IDs, so gotos stay as they are. A goto's block takes its closing label along when nothing else jumps there.

use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};

use sb_scripts::emevd::{arg_offsets, ArgDef, ArgValue, Event, InstrDef, Instruction, Parameter};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::checks::{check, Problem, ProblemKind};
use super::control_flow::Flow;
use super::script::{range_of, BlockKind, Layouts, Line, Script};
use super::structure::{
    compile_with, decompile, lines_of, structured_lines, Compiled, Node, NodeKind, Part, Row, RowKind,
};

/// One of the lists of nodes in a tree: a part of the block that a line heads, or the event itself. It stays the same when nodes
/// before it are moved.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ListOf {
    /// `None` for the event itself.
    pub block: Option<(usize, Part)>,
}

impl ListOf {
    pub const EVENT: Self = Self { block: None };

    fn get(self, tree: &[Node]) -> Option<&[Node]> {
        let Some((line, part)) = self.block else { return Some(tree) };
        find_block(tree, line)?.part(part).map(Vec::as_slice)
    }

    fn get_mut(self, tree: &mut Vec<Node>) -> Option<&mut Vec<Node>> {
        let Some((line, part)) = self.block else { return Some(tree) };
        find_block_mut(tree, line)?.part_mut(part)
    }
}

/// A place between nodes, where some are moved or inserted to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Place {
    pub list: ListOf,
    /// The line of the node after it. `None` for the end of the list.
    pub before: Option<usize>,
}

/// The nodes that an edit of a line is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unit {
    pub list: ListOf,
    pub index: usize,
    pub count: usize,
}

impl Unit {
    fn of(self, tree: &[Node]) -> &[Node] {
        self.list.get(tree).and_then(|nodes| nodes.get(self.index..self.index + self.count)).unwrap_or_default()
    }

    /// Takes the nodes out of the tree.
    fn take(self, tree: &mut Vec<Node>) -> Vec<Node> {
        let Some(nodes) = self.list.get_mut(tree) else { return Vec::new() };
        nodes.drain(self.index..self.index + self.count).collect()
    }
}

/// An instruction with the parameters that write it, for the clipboard, templates, and new lines of any kind.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(rename = "EmevdClipLine")]
pub struct ClipLine {
    pub bank: i32,
    pub id: i32,
    pub args: Vec<u8>,
    pub layer: Option<u32>,
    pub params: Vec<ClipParam>,
}

/// A parameter of a [`ClipLine`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "EmevdClipParam")]
pub struct ClipParam {
    #[ts(type = "number")]
    pub target: i64,
    #[ts(type = "number")]
    pub source: i64,
    pub size: i32,
    pub unk_id: i32,
}

impl ClipParam {
    pub fn of(param: &Parameter) -> Self {
        let Parameter { target_start_byte, source_start_byte, byte_count, unk_id, .. } = *param;
        Self { target: target_start_byte, source: source_start_byte, size: byte_count, unk_id }
    }

    pub fn at(self, line: usize) -> Parameter {
        Parameter {
            instruction_index: line as i64,
            target_start_byte: self.target,
            source_start_byte: self.source,
            byte_count: self.size,
            unk_id: self.unk_id,
        }
    }
}

impl ClipLine {
    /// A new instruction with the defaults of the layout, without the optional arguments.
    pub fn new(layouts: Layouts, def: &InstrDef) -> Self {
        let required = required_args(def);
        let (offsets, size) = arg_offsets(&required.iter().map(|arg| arg.arg_type).collect::<Vec<_>>());
        let mut args = vec![0; size];
        for (arg, offset) in required.iter().zip(offsets) {
            put(&mut args, offset, &layouts.encode(default_value(arg)));
        }
        Self { bank: def.bank, id: def.id, args, ..Self::default() }
    }

    /// `None` for a line that is new itself.
    fn of(script: &Script, params: &ParamsOf, line: usize) -> Option<Self> {
        let Instruction { bank, id, arg_data, layer } = script.lines.get(line)?.instruction.clone();
        let params = params.get(&(line as i64)).cloned().unwrap_or_default();
        Some(Self { bank, id, args: arg_data, layer, params })
    }

    pub fn instruction(&self) -> Instruction {
        Instruction { bank: self.bank, id: self.id, arg_data: self.args.clone(), layer: self.layer }
    }
}

/// The parameters of each line.
type ParamsOf = HashMap<i64, Vec<ClipParam>>;

fn params_of(event: &Event) -> ParamsOf {
    let mut params = ParamsOf::new();
    for param in &event.parameters {
        params.entry(param.instruction_index).or_default().push(ClipParam::of(param));
    }
    params
}

fn required_args(def: &InstrDef) -> Vec<&ArgDef> {
    def.args.iter().filter(|arg| !arg.optional).collect()
}

/// The layout's default, as near as the type can hold it.
fn default_value(arg: &ArgDef) -> ArgValue {
    let (least, most) = range_of(arg.arg_type);
    let int = arg.arg_type.from_int((arg.default as i64).clamp(least, most));
    int.unwrap_or(ArgValue::F32(arg.default as f32))
}

fn put(data: &mut [u8], offset: usize, bytes: &[u8]) {
    if let Some(place) = data.get_mut(offset..offset + bytes.len()) {
        place.copy_from_slice(bytes);
    }
}

fn find_block(nodes: &[Node], line: usize) -> Option<&Node> {
    nodes.iter().find_map(|node| match node.line == line {
        true => Some(node),
        false if node.is_block() => node.parts().find_map(|(_, nodes)| find_block(nodes, line)),
        false => None,
    })
}

fn find_block_mut(nodes: &mut [Node], line: usize) -> Option<&mut Node> {
    for node in nodes {
        if node.line == line {
            return Some(node);
        }
        if !node.is_block() {
            continue;
        }
        let parts = [&mut node.body, &mut node.else_part, &mut node.default].into_iter().chain(&mut node.cases);
        for nodes in parts {
            if let Some(found) = find_block_mut(nodes, line) {
                return Some(found);
            }
        }
    }
    None
}

/// The list and the index there of the node that a line belongs to: as its own line, as its jump over the else part, or as one
/// of its conditions.
pub fn find(tree: &[Node], line: usize) -> Option<(ListOf, usize)> {
    fn find_in(nodes: &[Node], list: ListOf, line: usize) -> Option<(ListOf, usize)> {
        nodes.iter().enumerate().find_map(|(index, node)| {
            if node.line == line || node.else_line == Some(line) || node.conditions.contains(&line) {
                return Some((list, index));
            }
            if !node.is_block() {
                return None;
            }
            node.parts().find_map(|(part, nodes)| find_in(nodes, ListOf { block: Some((node.line, part)) }, line))
        })
    }
    find_in(tree, ListOf::EVENT, line)
}

/// The nodes that an edit of a line is about: its node, which is a whole block with its conditions when the line is the head or
/// the else of one. For a goto's block also the label that closes it, when nothing else jumps there.
pub fn unit_of(script: &Script, tree: &[Node], line: usize) -> Option<Unit> {
    let (list, index) = find(tree, line)?;
    Some(Unit { list, index, count: 1 + usize::from(takes_label(script, list.get(tree)?, index)) })
}

/// Whether the node after another one is the label that closes its block, and nothing else jumps there.
fn takes_label(script: &Script, nodes: &[Node], index: usize) -> bool {
    let label = nodes.get(index + 1).filter(|next| nodes[index].kind == NodeKind::Goto && !next.is_block());
    let Some(label) = label.and_then(|next| script.lines.get(next.line)).filter(|line| line.label.is_some()) else {
        return false;
    };
    let inside: HashSet<_> = lines_of(&nodes[index..=index]).into_iter().collect();
    let mut landing = landing_on(script, label).peekable();
    landing.peek().is_some() && landing.all(|goto| inside.contains(&goto))
}

/// The gotos that land on a label: those before it, back to the last label with the same ID.
fn landing_on<'a>(script: &'a Script, label: &'a Line) -> impl Iterator<Item = usize> + 'a {
    let before = script.lines[..label.index].iter().rev().take_while(|line| line.label != label.label);
    before.filter(|line| line.kind == BlockKind::Goto && line.goto_label == label.label).map(|line| line.index)
}

/// The nodes of the unit of each line, found at once for many lines.
struct Units<'t> {
    script: &'t Script<'t>,
    /// The list that a line's node is in, and its index there.
    nodes: HashMap<usize, (&'t [Node], usize)>,
}

impl<'t> Units<'t> {
    fn new(script: &'t Script, tree: &'t [Node]) -> Self {
        fn add<'t>(nodes: &'t [Node], found: &mut HashMap<usize, (&'t [Node], usize)>) {
            for (index, node) in nodes.iter().enumerate() {
                let lines = node.conditions.iter().copied().chain([node.line]).chain(node.else_line);
                found.extend(lines.map(|line| (line, (nodes, index))));
                if node.is_block() {
                    node.parts().for_each(|(_, nodes)| add(nodes, found));
                }
            }
        }
        let mut nodes = HashMap::new();
        add(tree, &mut nodes);
        Self { script, nodes }
    }

    fn lead(&self, line: usize) -> Option<usize> {
        let (nodes, index) = self.nodes.get(&line)?;
        Some(nodes.get(*index)?.line)
    }

    fn of(&self, line: usize) -> &'t [Node] {
        let Some(&(nodes, index)) = self.nodes.get(&line) else { return &[] };
        let count = 1 + usize::from(takes_label(self.script, nodes, index));
        nodes.get(index..index + count).unwrap_or_default()
    }
}

/// The units that some lines are about, each named by its own line, in the order of the file. One in another one is left out, as
/// it goes with that.
pub fn unit_leads(script: &Script, tree: &[Node], lines: &[usize]) -> Vec<usize> {
    struct Found<'t> {
        lead: usize,
        first: usize,
        size: usize,
        nodes: &'t [Node],
    }
    let all = Units::new(script, tree);
    let mut units: Vec<Found> = Vec::new();
    let mut seen = HashSet::new();
    for lead in lines.iter().filter_map(|line| all.lead(*line)).filter(|lead| seen.insert(*lead)) {
        let nodes = all.of(lead);
        let lines = lines_of(nodes);
        units.extend(lines.iter().min().map(|first| Found { lead, first: *first, size: lines.len(), nodes }));
    }
    // The biggest first, so that a block is there before what is in it
    units.sort_by_key(|unit| Reverse(unit.size));
    let mut covered: HashSet<usize> = HashSet::new();
    units.retain(|unit| {
        let is_outer = !covered.contains(&unit.lead);
        if is_outer {
            covered.extend(lines_of(unit.nodes));
        }
        is_outer
    });
    units.sort_by_key(|unit| unit.first);
    units.into_iter().map(|unit| unit.lead).collect()
}

/// The lines of some units with their parameters, in the order of the file.
pub fn copy(script: &Script, tree: &[Node], leads: &[usize]) -> Vec<ClipLine> {
    let (units, params) = (Units::new(script, tree), params_of(script.event));
    let lines = leads.iter().flat_map(|lead| lines_of(units.of(*lead)));
    lines.filter_map(|line| ClipLine::of(script, &params, line)).collect()
}

/// An edit of an event in the making: its lines, a copy of its tree, and the lines that are new. Their numbers go on after those
/// of the event.
pub struct TreeEdit<'a> {
    pub script: &'a Script<'a>,
    pub tree: Vec<Node>,
    pub added: Vec<ClipLine>,
}

impl<'a> TreeEdit<'a> {
    pub fn new(script: &'a Script<'a>) -> Self {
        Self { script, tree: decompile(script), added: Vec::new() }
    }

    fn unit(&self, line: usize) -> Option<Unit> {
        unit_of(self.script, &self.tree, line)
    }

    /// Nodes for new lines.
    fn add(&mut self, lines: Vec<ClipLine>) -> Vec<Node> {
        let first = self.script.lines.len() + self.added.len();
        let nodes = (first..first + lines.len()).map(Node::line).collect();
        self.added.extend(lines);
        nodes
    }

    /// Each of these methods answers whether there was something to do. If not, the edit is of no use any more.
    pub fn delete(&mut self, leads: &[usize]) -> bool {
        let mut any = false;
        for lead in leads {
            if let Some(unit) = self.unit(*lead) {
                unit.take(&mut self.tree);
                any = true;
            }
        }
        any
    }

    /// Puts a copy of each unit right after it.
    pub fn duplicate(&mut self, leads: &[usize]) -> bool {
        let params = params_of(self.script.event);
        let mut leads = leads.iter().peekable();
        while let Some(lead) = leads.next() {
            let Some(unit) = self.unit(*lead) else { continue };
            let source = unit.of(&self.tree);
            let Some(head) = source.first() else { continue };
            // Several selected conditions can belong to the same block. Every copy
            // would be spliced into the very same gap, shifting all previous copies.
            // Keep their line numbers and last-copy-first order with a single splice.
            let belongs =
                |line: &&usize| head.line == **line || head.else_line == Some(**line) || head.conditions.contains(line);
            let mut copies = 1;
            while leads.next_if(belongs).is_some() {
                copies += 1;
            }
            let lines = lines_of(source).into_iter();
            let clip: Vec<_> = lines.filter_map(|line| ClipLine::of(self.script, &params, line)).collect();
            let first = self.script.lines.len() + self.added.len();
            let width = clip.len();
            for _ in 1..copies {
                self.added.extend_from_slice(&clip);
            }
            self.added.extend(clip);
            let nodes = (0..copies)
                .rev()
                .flat_map(|copy| {
                    let start = first + width * copy;
                    (start..start + width).map(Node::line)
                })
                .collect();
            insert(&mut self.tree, unit.list, Some(unit.index + unit.count), nodes);
        }
        !self.added.is_empty()
    }

    /// Moves the unit past the next one, for which a block counts as one, or out of its block when it is the first or last one
    /// in it. Not at the top or bottom of the event.
    pub fn step(&mut self, line: usize, down: bool) -> bool {
        let Some(unit) = self.unit(line) else { return false };
        let count = unit.list.get(&self.tree).map_or(0, <[Node]>::len);
        let (list, index) = match unit.list.block {
            _ if !down && unit.index > 0 => (unit.list, unit.index - 1),
            _ if down && unit.index + unit.count < count => (unit.list, unit.index + 1),
            Some((block, _)) => match find(&self.tree, block) {
                Some((list, index)) => (list, index + usize::from(down)),
                None => return false,
            },
            None => return false,
        };
        let nodes = unit.take(&mut self.tree);
        insert(&mut self.tree, list, Some(index), nodes);
        true
    }

    /// Moves every unit by one step, those next to each other together. When one can't move, nothing does.
    pub fn step_all(&mut self, leads: &[usize], down: bool) -> bool {
        let is_done = match down {
            true => leads.iter().rev().all(|lead| self.step(*lead, true)),
            false => leads.iter().all(|lead| self.step(*lead, false)),
        };
        is_done && !leads.is_empty()
    }

    /// Moves units next to each other to a place, in the order of the file. Not into one of them.
    pub fn move_to(&mut self, leads: &[usize], place: Place) -> bool {
        let mut moving = Vec::new();
        for lead in leads {
            let Some(unit) = self.unit(*lead) else { return false };
            moving.extend_from_slice(unit.of(&self.tree));
        }
        let is_inside = |(block, _): (usize, Part)| find_block(&moving, block).is_some();
        let is_moving = |before| moving.iter().any(|node| node.line == before);
        let is_there = place.list.get(&self.tree).is_some();
        if moving.is_empty()
            || !is_there
            || place.list.block.is_some_and(is_inside)
            || place.before.is_some_and(is_moving)
        {
            return false;
        }
        self.delete(leads);
        let index = self.index_of(place);
        insert(&mut self.tree, place.list, index, moving)
    }

    /// Puts new lines at a place.
    pub fn insert_at(&mut self, place: Place, lines: Vec<ClipLine>) -> bool {
        let index = self.index_of(place);
        let nodes = self.add(lines);
        insert(&mut self.tree, place.list, index, nodes)
    }

    /// Puts new lines after the unit of a line, or at the top of the event without one.
    pub fn insert_after(&mut self, line: Option<usize>, lines: Vec<ClipLine>) -> bool {
        let place = match line {
            Some(line) => self.unit(line).map(|unit| (unit.list, unit.index + unit.count)),
            None => Some((ListOf::EVENT, 0)),
        };
        let Some((list, index)) = place else { return false };
        let nodes = self.add(lines);
        insert(&mut self.tree, list, Some(index), nodes)
    }

    fn index_of(&self, place: Place) -> Option<usize> {
        let before = place.before?;
        place.list.get(&self.tree)?.iter().position(|node| node.line == before)
    }

    /// Whether units are next to each other in one list, and which nodes they are.
    fn neighbours(&self, leads: &[usize]) -> Option<Unit> {
        let mut units = leads.iter().map(|lead| self.unit(*lead)).collect::<Option<Vec<_>>>()?;
        units.sort_by_key(|unit| unit.index);
        let first = *units.first()?;
        units.into_iter().skip(1).try_fold(first, |all, next| {
            let is_next = next.list == all.list && next.index == all.index + all.count;
            is_next.then_some(Unit { count: all.count + next.count, ..all })
        })
    }

    /// Whether units can be wrapped: they are next to each other.
    pub fn can_wrap(&self, leads: &[usize]) -> bool {
        self.neighbours(leads).is_some()
    }

    /// Wraps units that are next to each other in a new block with a skip or goto as its head. A skip gets its count when the
    /// tree is flattened, a goto a new label after the block: the lowest one that the event doesn't use. Not when a line outside
    /// jumps between them, as it would land past the head.
    pub fn wrap(&mut self, leads: &[usize], def: &InstrDef) -> bool {
        let layouts = self.script.layouts;
        let flow = layouts.flow(def.bank, def.id);
        let (kind, offset) = match flow {
            Flow::Skip(offset) => (NodeKind::Skip, offset),
            Flow::Goto(offset) => (NodeKind::Goto, offset),
            _ => return false,
        };
        let Some(unit) = self.neighbours(leads) else { return false };
        let args = required_args(def);
        let (offsets, _) = arg_offsets(&args.iter().map(|arg| arg.arg_type).collect::<Vec<_>>());
        let Some(flow_arg) = offsets.iter().position(|other| *other == offset) else { return false };
        if self.is_entered(&lines_of(unit.of(&self.tree)).into_iter().collect()) {
            return false;
        }

        let mut head = ClipLine::new(layouts, def);
        let mut label = None;
        if kind == NodeKind::Goto {
            let Some(new) = self.free_label() else { return false };
            let Some(value) = args[flow_arg].arg_type.from_int(new.id.into()) else { return false };
            put(&mut head.args, offset, &layouts.encode(value));
            label = Some(ClipLine::new(layouts, new));
        }
        let body = unit.take(&mut self.tree);
        let mut nodes = self.add(std::iter::once(head).chain(label).collect());
        nodes[0].kind = kind;
        nodes[0].body = body;
        insert(&mut self.tree, unit.list, Some(unit.index), nodes)
    }

    /// Whether a line outside of some lines jumps to one of them. Skips in blocks don't count, as they get new counts.
    fn is_entered(&self, inside: &HashSet<usize>) -> bool {
        let structured = structured_lines(&self.tree);
        let gotos = self.script.spans.iter().filter(|span| span.is_goto && !span.broken);
        let is_free = |line: &&Line| !structured.contains(&line.index) && !line.flow_is_param();
        let skips = self
            .script
            .lines
            .iter()
            .filter(|line| line.kind == BlockKind::Skip)
            .filter(is_free)
            .filter_map(|line| Some((line.index, line.index.saturating_add(1).saturating_add(line.skip_count?))));
        let mut jumps = gotos.map(|span| (span.from, span.to)).chain(skips);
        jumps.any(|(from, to)| !inside.contains(&from) && inside.contains(&to))
    }

    fn free_label(&self) -> Option<&'a InstrDef> {
        let lines = &self.script.lines;
        let used: HashSet<_> = lines.iter().flat_map(|line| [line.label, line.goto_label]).flatten().collect();
        let labels = self.script.layouts.catalog.classes.get(&1014)?.instructions.values();
        labels.filter(|label| !used.contains(&label.id)).min_by_key(|label| label.id)
    }

    /// Works out the event as it is after the edit.
    pub fn finish(&self) -> EditResult {
        let old = self.script.event;
        let count = old.instructions.len();
        // Only a skip needs its arguments decoded to flatten the tree. Reuse the original lines
        // and keep the new ones separate, beyond the reach of old, out-of-range parameters.
        let layouts = self.script.layouts;
        let added: Vec<_> = self.added.iter().map(ClipLine::instruction).collect();
        let skips: HashMap<_, _> = added
            .iter()
            .enumerate()
            .filter(|(_, item)| matches!(layouts.flow(item.bank, item.id), Flow::Skip(_)))
            .map(|(index, item)| (count + index, Line::new(layouts, count + index, item)))
            .collect();
        let line_at = |index| self.script.lines.get(index).or_else(|| skips.get(&index));
        let Compiled { order, skip_counts } =
            compile_with(&self.tree, &|index| line_at(index).is_some_and(|line| line.kind == BlockKind::Skip));
        let mut positions = vec![None; count + added.len()];
        for (at, &index) in order.iter().enumerate() {
            positions[index] = Some(at);
        }

        let mut result = EditResult {
            instructions: order
                .iter()
                .map(|&line| old.instructions.get(line).unwrap_or_else(|| &added[line - count]).clone())
                .collect(),
            ..EditResult::default()
        };
        for (at, &index) in order.iter().enumerate() {
            let Some(line) = line_at(index) else { continue };
            if line.kind != BlockKind::Skip || line.flow_is_param() {
                continue;
            }
            let new = match (skip_counts.get(&line.index), line.skip_count) {
                (Some(new), _) => Some(*new),
                // To the same line as before, or the next one that is left
                (None, Some(old)) if line.index < count => {
                    let targets = line.index.saturating_add(1).saturating_add(old)..count;
                    let target = targets.filter_map(|target| positions[target]).next();
                    target.unwrap_or(order.len()).checked_sub(at + 1)
                }
                _ => None,
            };
            let Some(new) = new.filter(|new| Some(*new) != line.skip_count) else { continue };
            let arg = line.flow_offset.and_then(|offset| line.arg_at(offset as i64));
            let Some(arg) = arg else { continue };
            match arg.def.arg_type.from_int(new as i64) {
                Some(value) => {
                    let bytes = self.script.layouts.encode(value);
                    put(&mut result.instructions[at].arg_data, arg.offset, &bytes);
                    if line.index < count {
                        result.patches.push(Patch { line: line.index, offset: arg.offset, bytes });
                    }
                }
                // Such as one of more than 255 lines in a byte
                None => result.overflows.push((at, new)),
            }
        }

        let kept = old.parameters.iter().filter_map(|param| {
            let at = positions[line_of(param, count)?]?;
            Some(Parameter { instruction_index: at as i64, ..param.clone() })
        });
        let added = self.added.iter().enumerate().flat_map(|(index, line)| {
            let at = positions[count + index];
            line.params.iter().filter_map(move |param| Some(param.at(at?)))
        });
        result.parameters = kept.chain(added).collect();
        // Those of a line stay as they are, so that an event of which no line moved has them in the old order
        result.parameters.sort_by_key(|param| param.instruction_index);
        result.lines = order
            .into_iter()
            .map(|line| if line < count { Origin::Old(line) } else { Origin::New(line - count) })
            .collect();
        result
    }
}

fn line_of(param: &Parameter, count: usize) -> Option<usize> {
    usize::try_from(param.instruction_index).ok().filter(|line| *line < count)
}

/// `None` for the end of the list. The answer is whether the list is there.
fn insert(tree: &mut Vec<Node>, list: ListOf, index: Option<usize>, nodes: Vec<Node>) -> bool {
    let Some(list) = list.get_mut(tree) else { return false };
    let index = index.unwrap_or(list.len()).min(list.len());
    list.splice(index..index, nodes);
    true
}

/// Where a line of an edited event comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    /// The number it had.
    Old(usize),
    /// Its number among the new lines.
    New(usize),
}

/// The new bytes of an old line's skip count.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Patch {
    /// The number that the line had.
    pub line: usize,
    pub offset: usize,
    pub bytes: Vec<u8>,
}

/// An edit worked out.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EditResult {
    pub lines: Vec<Origin>,
    /// One for each of `lines`, with the new skip counts.
    pub instructions: Vec<Instruction>,
    pub parameters: Vec<Parameter>,
    pub patches: Vec<Patch>,
    /// Lines by their new numbers whose skip count the argument can't hold, so that the edit can't be made.
    pub overflows: Vec<(usize, usize)>,
}

/// Why an edit isn't made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// A skip would have to skip more lines than its argument can hold.
    Overflow { line: usize, count: usize },
    /// Lines that were there would have problems that they didn't have.
    Problems(Vec<ProblemKind>),
}

/// Works out an edit, and refuses one that would break lines that were there: a goto without its label, a skip past the end, a
/// parameter beside its argument. New lines may have problems, as they are the user's work in progress: a new goto has no label
/// yet. `find_event` finds the event that an Initialize Event starts.
pub fn finish_checked<'e>(
    edit: &TreeEdit,
    find_event: &dyn Fn(i64) -> Option<&'e Event>,
) -> std::result::Result<EditResult, Refusal> {
    let reviewed = review(edit, find_event)?;
    if reviewed.worse.is_empty() {
        Ok(reviewed.result)
    } else {
        Err(Refusal::Problems(reviewed.worse.into_iter().map(|(kind, _)| kind).collect()))
    }
}

/// Problems added to old lines block the edit. Those on new lines are advisory.
pub struct Review {
    pub result: EditResult,
    pub worse: Vec<(ProblemKind, Vec<Problem>)>,
    pub warnings: Vec<Problem>,
}

/// As [`finish_checked`], retaining line numbers and details for the caller.
pub fn review<'e>(
    edit: &TreeEdit,
    find_event: &dyn Fn(i64) -> Option<&'e Event>,
) -> std::result::Result<Review, Refusal> {
    let mut result = edit.finish();
    if let Some((line, count)) = result.overflows.first() {
        return Err(Refusal::Overflow { line: *line, count: *count });
    }
    let script = edit.script;
    let event = Event {
        id: script.event.id,
        instructions: result.instructions,
        parameters: result.parameters,
        ..Event::default()
    };
    let is_new = |line: Option<usize>| {
        line.and_then(|line| result.lines.get(line)).is_some_and(|origin| matches!(origin, Origin::New(_)))
    };
    let before = check(script, Some(find_event), None);
    let after = check(&Script::new(script.layouts, &event), Some(find_event), None);
    result.instructions = event.instructions;
    result.parameters = event.parameters;
    let count = |kind| before.iter().filter(|problem| problem.kind == kind).count();
    let mut warnings = Vec::new();
    let mut worse: Vec<(ProblemKind, Vec<Problem>)> = Vec::new();
    for problem in after {
        if is_new(problem.line) {
            warnings.push(problem);
            continue;
        }
        match worse.iter_mut().find(|(kind, _)| *kind == problem.kind) {
            Some((_, problems)) => problems.push(problem),
            None => worse.push((problem.kind, vec![problem])),
        }
    }
    worse.retain(|(kind, after)| after.len() > count(*kind));
    Ok(Review { result, worse, warnings })
}

/// The place that a row of the nested view stands for when something is dropped on it: before its block, or at the end of the
/// part that an else, case or foot closes.
pub fn place_of(tree: &[Node], row: &Row) -> Option<Place> {
    let end_of = |line, part| Some(Place { list: ListOf { block: Some((line, part)) }, before: None });
    match row.kind {
        RowKind::Line => {
            let (list, index) = find(tree, row.line)?;
            Some(Place { list, before: Some(list.get(tree)?.get(index)?.line) })
        }
        RowKind::Else => {
            let (list, index) = find(tree, row.line)?;
            end_of(list.get(tree)?.get(index)?.line, Part::Body)
        }
        // Before the label itself would be in the case before it all the same
        RowKind::Case => match find(tree, row.line)?.0.block? {
            (switch, Part::Case(index)) if index > 0 => end_of(switch, Part::Case(index - 1)),
            (switch, Part::Case(_)) => end_of(switch, Part::Default),
            _ => None,
        },
        RowKind::Default => {
            let list = ListOf { block: Some((row.line, Part::Default)) };
            Some(Place { list, before: list.get(tree)?.first().map(|node| node.line) })
        }
        RowKind::End => {
            let node = find_block(tree, row.line)?;
            let last = match (node.kind, node.cases.len(), node.else_line) {
                (NodeKind::Switch, 0, _) => Part::Default,
                (NodeKind::Switch, cases, _) => Part::Case(cases - 1),
                (_, _, Some(_)) => Part::Else,
                _ => Part::Body,
            };
            end_of(row.line, last)
        }
    }
}
