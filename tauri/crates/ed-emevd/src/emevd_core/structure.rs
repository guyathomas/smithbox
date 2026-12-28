//! An event as nested blocks (`Framework/EmevdStructure.cs`): made from the flat list of instructions, and flattened again.
//!
//! - A skip becomes a block when the lines it skips are whole nodes inside the same parent. When the block ends with 1000[03]
//!   Skip Unconditionally over the lines right after it, those are the else part.
//! - A goto becomes a block that runs to the first label of its own after it on the same level. When the block ends with 1000[103]
//!   Goto Unconditionally to a later label on that level, the lines between the two labels are the else part, which begins with
//!   the first label.
//! - Gotos in a row whose labels all come after them and cross, so that no blocks can nest them, are a switch: the lines up to
//!   the first label are the default part, and each label begins a case that runs to the next label. The switch ends where every
//!   part but the last one jumps to with 1000[103], if that is one label after the last case, or else with its parent.
//! - Condition lines right before 1000[00], [01], [02] or [101] belong to that line, which evaluates them.
//! - Everything else is a plain line: skips that run past their parent or get their count from a parameter, gotos without a
//!   label.
//!
//! Every line is in the tree once and in order, so that flattening it only has to work out the skip counts again.

use std::collections::{BTreeSet, HashMap, HashSet};

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::script::{BlockKind, Line, Script};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(rename = "EmevdNodeKind")]
pub enum NodeKind {
    /// One instruction, also a skip or goto that doesn't nest.
    #[default]
    Line,
    /// A skip with the lines that it skips.
    Skip,
    /// A goto with the lines that it jumps over.
    Goto,
    /// Gotos in a row, the first of which is the node's line, with a part for each of their labels.
    Switch,
}

/// A line, or a block with the lines in it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Node {
    pub kind: NodeKind,
    /// The line itself, or the block's skip or goto.
    pub line: usize,
    /// The condition lines just before a line that evaluates them.
    pub conditions: Vec<usize>,
    /// Of a switch, the gotos after the first one.
    pub body: Vec<Node>,
    /// The skip or goto that ends the body and jumps over the else part.
    pub else_line: Option<usize>,
    /// Of a goto, it begins with the label that the goto jumps to.
    pub else_part: Vec<Node>,
    /// The line jumps to the end of a block around it: 0 for the innermost, 1 for the next one.
    pub exit_level: Option<usize>,
    /// Of a switch, the lines between its gotos and the first label.
    pub default: Vec<Node>,
    /// Of a switch, in the order of the file. Each begins with its label.
    pub cases: Vec<Vec<Node>>,
}

/// One of the lists of nodes in a block.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "EmevdBlockPart")]
pub enum Part {
    Body,
    Else,
    Default,
    Case(usize),
}

impl Node {
    pub fn line(line: usize) -> Self {
        Self { line, ..Self::default() }
    }

    pub fn is_block(&self) -> bool {
        self.kind != NodeKind::Line
    }

    /// All lists of nodes in it, in the order of the file. Those that its kind doesn't have are empty.
    pub fn parts(&self) -> impl Iterator<Item = (Part, &Vec<Self>)> {
        let first = [(Part::Body, &self.body), (Part::Else, &self.else_part), (Part::Default, &self.default)];
        first.into_iter().chain(self.cases.iter().enumerate().map(|(index, case)| (Part::Case(index), case)))
    }

    pub fn part(&self, part: Part) -> Option<&Vec<Self>> {
        match part {
            Part::Body => Some(&self.body),
            Part::Else => Some(&self.else_part),
            Part::Default => Some(&self.default),
            Part::Case(index) => self.cases.get(index),
        }
    }

    pub fn part_mut(&mut self, part: Part) -> Option<&mut Vec<Self>> {
        match part {
            Part::Body => Some(&mut self.body),
            Part::Else => Some(&mut self.else_part),
            Part::Default => Some(&mut self.default),
            Part::Case(index) => self.cases.get_mut(index),
        }
    }
}

/// Every line of some nodes, in the order of the file.
pub fn lines_of(nodes: &[Node]) -> Vec<usize> {
    fn add(nodes: &[Node], lines: &mut Vec<usize>) {
        for node in nodes {
            lines.extend(&node.conditions);
            lines.push(node.line);
            for (part, nodes) in node.parts() {
                if part == Part::Else {
                    lines.extend(node.else_line);
                }
                add(nodes, lines);
            }
        }
    }
    let mut lines = Vec::new();
    add(nodes, &mut lines);
    lines
}

/// Blocks nest at most this deep. No event of a game comes near it, but a damaged file could take all of the stack.
const DEEPEST: usize = 200;

fn is_skip_always(line: &Line) -> bool {
    (line.instruction.bank, line.instruction.id) == (1000, 3)
}

fn is_goto_always(line: &Line) -> bool {
    (line.instruction.bank, line.instruction.id) == (1000, 103)
}

/// The line evaluates the conditions that were registered before it.
fn evaluates(line: &Line) -> bool {
    line.instruction.bank == 1000 && matches!(line.instruction.id, 0..=2 | 101)
}

/// How many lines a skip skips, when the file says so and not a parameter.
fn skip_of(line: &Line) -> Option<usize> {
    let is_usable = line.kind == BlockKind::Skip && !line.flow_is_param();
    line.skip_count.filter(|count| is_usable && *count > 0)
}

fn goto_of(line: &Line) -> Option<i32> {
    line.goto_label.filter(|_| line.kind == BlockKind::Goto && !line.flow_is_param())
}

/// The nested blocks of an event.
pub fn decompile(script: &Script) -> Vec<Node> {
    let mut labels: HashMap<i32, Vec<usize>> = HashMap::new();
    for line in &script.lines {
        if let Some(label) = line.label {
            labels.entry(label).or_default().push(line.index);
        }
    }
    let end = script.lines.len();
    Parser { lines: &script.lines, labels }.parse(0, end, &mut vec![end])
}

struct Parser<'a> {
    lines: &'a [Line<'a>],
    /// The lines of each label.
    labels: HashMap<i32, Vec<usize>>,
}

impl Parser<'_> {
    fn find_label(&self, from: usize, end: usize, label: i32) -> Option<usize> {
        let lines = self.labels.get(&label)?;
        lines.get(lines.partition_point(|line| *line < from)).copied().filter(|line| *line < end)
    }

    /// The line that a skip or goto lands on.
    fn target_of(&self, line: &Line) -> Option<usize> {
        match (skip_of(line), goto_of(line)) {
            (Some(count), _) => (line.index + 1).checked_add(count),
            (_, Some(label)) => self.find_label(line.index + 1, self.lines.len(), label),
            _ => None,
        }
    }

    /// The nodes of a range in a range. `ends` has the end of every range around it, the outermost first.
    fn parse_in(&self, start: usize, end: usize, ends: &mut Vec<usize>) -> Vec<Node> {
        ends.push(end);
        let nodes = self.parse(start, end, ends);
        ends.pop();
        nodes
    }

    fn parse(&self, start: usize, end: usize, ends: &mut Vec<usize>) -> Vec<Node> {
        let mut nodes = Vec::new();
        let mut at = start;
        while at < end {
            let line = &self.lines[at];
            let block = match ends.len() <= DEEPEST {
                true => self
                    .skip(line, end, ends)
                    .or_else(|| self.switch(at, end, ends))
                    .or_else(|| self.goto(line, end, ends)),
                false => None,
            };
            let (node, next) = block.unwrap_or_else(|| {
                // The last of equal ends is the innermost one
                let level = self.target_of(line).and_then(|target| ends.iter().rev().position(|end| *end == target));
                (Node { exit_level: level, ..Node::line(at) }, at + 1)
            });
            nodes.push(node);
            at = next;
        }
        self.attach_conditions(nodes)
    }

    /// The jump that ends a body, when it is a plain line there.
    fn last_jump(&self, body: &[Node]) -> Option<&Line<'_>> {
        let last = body.last().filter(|last| !last.is_block() && last.conditions.is_empty())?;
        Some(&self.lines[last.line])
    }

    fn skip(&self, line: &Line, end: usize, ends: &mut Vec<usize>) -> Option<(Node, usize)> {
        let start = line.index + 1;
        let body_end = start.checked_add(skip_of(line)?).filter(|body_end| *body_end <= end)?;
        let body = self.parse_in(start, body_end, ends);
        let mut node = Node { kind: NodeKind::Skip, body, ..Node::line(line.index) };

        let jump = self.last_jump(&node.body).filter(|jump| is_skip_always(jump));
        let jump = jump.and_then(|jump| Some((jump.index, body_end.checked_add(skip_of(jump)?)?)));
        let Some((jump, else_end)) = jump.filter(|(_, else_end)| *else_end <= end) else {
            return Some((node, body_end));
        };
        node.body.pop();
        node.else_line = Some(jump);
        node.else_part = self.parse_in(body_end, else_end, ends);
        Some((node, else_end))
    }

    fn goto(&self, line: &Line, end: usize, ends: &mut Vec<usize>) -> Option<(Node, usize)> {
        let start = line.index + 1;
        let label = self.find_label(start, end, goto_of(line)?)?;
        let body = self.parse_in(start, label, ends);
        let mut node = Node { kind: NodeKind::Goto, body, ..Node::line(line.index) };

        // The label that the jump lands on has to be after the one that this goto lands on
        let jump = self.last_jump(&node.body).filter(|jump| is_goto_always(jump));
        let jump = jump.and_then(|jump| {
            let else_end = self.find_label(label + 1, end, goto_of(jump)?)?;
            (self.find_label(jump.index + 1, end, goto_of(jump)?)? == else_end).then_some((jump.index, else_end))
        });
        let Some((jump, else_end)) = jump else { return Some((node, label)) };
        node.body.pop();
        node.else_line = Some(jump);
        node.else_part = vec![Node::line(label)];
        node.else_part.extend(self.parse_in(label + 1, else_end, ends));
        Some((node, else_end))
    }

    /// The gotos in a row from `start` on, each with the conditions just before it.
    fn selectors(&self, start: usize, end: usize) -> Vec<(usize, Vec<usize>)> {
        let mut selectors = vec![(start, Vec::new())];
        let mut at = start + 1;
        loop {
            let goto = (at..end).find(|line| self.lines[*line].kind != BlockKind::Condition);
            let Some(goto) = goto.filter(|goto| goto_of(&self.lines[*goto]).is_some()) else { return selectors };
            if goto > at && !evaluates(&self.lines[goto]) {
                return selectors;
            }
            selectors.push((goto, (at..goto).collect()));
            at = goto + 1;
        }
    }

    fn switch(&self, start: usize, end: usize, ends: &mut Vec<usize>) -> Option<(Node, usize)> {
        // Without a label here there is no switch. To look at that first keeps many gotos in a row from being read again for each
        self.find_label(start + 1, end, goto_of(&self.lines[start])?)?;
        let mut selectors = self.selectors(start, end);
        if selectors.len() < 2 {
            return None;
        }
        let target = |(line, _): &(usize, Vec<usize>)| self.find_label(line + 1, end, goto_of(&self.lines[*line])?);
        let mut targets: Vec<Option<usize>> = selectors.iter().map(target).collect();

        // One that ends with Goto Unconditionally past all other labels: that is the default part, which jumps to the end. With
        // one goto left it is the else of a block
        if let [others @ .., last] = &targets[..] {
            let jump = &self.lines[selectors[selectors.len() - 1].0];
            if is_goto_always(jump) && *last > others.iter().copied().max().flatten() {
                selectors.pop();
                targets.pop();
                if selectors.len() < 2 {
                    return None;
                }
            }
        }

        let last_selector = selectors[selectors.len() - 1].0;
        let targets: Vec<usize> = targets.into_iter().collect::<Option<_>>()?;
        if targets.iter().any(|target| *target <= last_selector) {
            return None;
        }

        // Two gotos of which the later one's label comes first are blocks in each other. Three with a label each are a switch in
        // any case, or they would be a staircase
        let labels: Vec<usize> = BTreeSet::from_iter(targets.iter().copied()).into_iter().collect();
        let mut nearest = usize::MAX;
        let is_crossing = targets.iter().any(|target| {
            let is_crossing = *target > nearest;
            nearest = nearest.min(*target);
            is_crossing
        });
        if labels.len() < 3 && !is_crossing {
            return None;
        }

        let (first_label, last_label) = (*labels.first()?, *labels.last()?);
        let mut sections = vec![(last_selector + 1, first_label)];
        sections.extend(labels.windows(2).map(|pair| (pair[0], pair[1])));
        let switch_end = self.common_exit(&sections, last_label, end).unwrap_or(end);

        ends.push(switch_end);
        let selector = |(line, conditions)| Node { conditions, ..Node::line(line) };
        let mut node = Node { kind: NodeKind::Switch, ..Node::line(start) };
        node.body = selectors.into_iter().skip(1).map(selector).collect();
        node.default = self.parse_in(last_selector + 1, first_label, ends);
        for (index, label) in labels.iter().enumerate() {
            let to = labels.get(index + 1).copied().unwrap_or(switch_end);
            let mut case = vec![Node::line(*label)];
            case.extend(self.parse_in(label + 1, to, ends));
            node.cases.push(case);
        }
        ends.pop();
        Some((node, switch_end))
    }

    /// Where a switch ends when its default part and every case but the last one end with Goto Unconditionally to one label after
    /// the last case.
    fn common_exit(&self, sections: &[(usize, usize)], last_label: usize, end: usize) -> Option<usize> {
        let mut exit = None;
        // An empty default part goes on into the first case; a case has at least its label
        for (_, to) in sections.iter().filter(|(from, to)| from != to) {
            let last = &self.lines[to - 1];
            // Nothing goes on after the end of the event
            if last.is_cap {
                continue;
            }
            let label = goto_of(last).filter(|label| is_goto_always(last) && exit.is_none_or(|exit| exit == *label))?;
            exit = Some(label);
        }
        let exit = exit?;
        let at = self.find_label(last_label + 1, end, exit)?;
        // Not an earlier label with the same ID
        let lands = |to: usize| self.find_label(to, end, exit) == Some(at);
        sections.iter().filter(|(from, to)| to > from).all(|(_, to)| lands(*to)).then_some(at)
    }

    /// Moves the condition lines just before a line that evaluates them into its node.
    fn attach_conditions(&self, nodes: Vec<Node>) -> Vec<Node> {
        let mut attached: Vec<Node> = Vec::with_capacity(nodes.len());
        for mut node in nodes {
            if evaluates(&self.lines[node.line]) {
                let is_condition = |other: &Node| {
                    !other.is_block()
                        && other.conditions.is_empty()
                        && self.lines[other.line].kind == BlockKind::Condition
                };
                let first = attached.iter().rposition(|other| !is_condition(other)).map_or(0, |last| last + 1);
                node.conditions = attached.drain(first..).map(|condition| condition.line).collect();
            }
            attached.push(node);
        }
        attached
    }
}

/// A tree flattened: the order of the lines, and the count that each skip in a block has to have for the tree as it is. Skips
/// that aren't in blocks keep theirs, and have none here.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Compiled {
    pub order: Vec<usize>,
    pub skip_counts: HashMap<usize, usize>,
}

/// Flattens a tree of the script's lines.
pub fn compile(script: &Script, nodes: &[Node]) -> Compiled {
    compile_with(nodes, &|index| script.lines.get(index).is_some_and(|line| line.kind == BlockKind::Skip))
}

pub(super) fn compile_with(nodes: &[Node], is_skip: &dyn Fn(usize) -> bool) -> Compiled {
    let mut compiler = Compiler { is_skip, compiled: Compiled::default(), exits: Vec::new() };
    compiler.range(|compiler| compiler.flatten(nodes));
    compiler.compiled
}

struct Compiler<'a> {
    is_skip: &'a dyn Fn(usize) -> bool,
    compiled: Compiled,
    /// For each range that is open, the skips that leave it and where they are in the order.
    exits: Vec<Vec<(usize, usize)>>,
}

impl Compiler<'_> {
    fn position(&self) -> usize {
        self.compiled.order.len()
    }

    /// Runs `add` for a range. The skips that leave it land on the line after it.
    fn range(&mut self, add: impl FnOnce(&mut Self)) {
        self.exits.push(Vec::new());
        add(self);
        let end = self.position();
        for (line, at) in self.exits.pop().unwrap_or_default() {
            self.compiled.skip_counts.insert(line, end - (at + 1));
        }
    }

    fn flatten(&mut self, nodes: &[Node]) {
        for node in nodes {
            self.compiled.order.extend(&node.conditions);
            self.compiled.order.push(node.line);
            match node.kind {
                NodeKind::Line => self.exit(node),
                // A range with one for each part in it, as they were parsed
                NodeKind::Switch => self.range(|this| {
                    this.flatten(&node.body);
                    let parts = node.parts().filter(|(part, _)| !matches!(part, Part::Body | Part::Else));
                    parts.for_each(|(_, nodes)| this.range(|this| this.flatten(nodes)));
                }),
                NodeKind::Skip | NodeKind::Goto => self.block(node),
            }
        }
    }

    fn exit(&mut self, node: &Node) {
        let Some(level) = node.exit_level.filter(|_| (self.is_skip)(node.line)) else { return };
        let at = self.position() - 1;
        // Moved to where fewer blocks are around it than it leaves, it goes to the end of the event
        let outermost = self.exits.len() - 1;
        self.exits[outermost - level.min(outermost)].push((node.line, at));
    }

    fn block(&mut self, node: &Node) {
        let start = self.position();
        // The jump over the else part is the last line of the body in the file
        self.range(|this| {
            this.flatten(&node.body);
            this.compiled.order.extend(node.else_line);
        });
        let count = self.position() - start;
        if let Some(jump) = node.else_line {
            let start = self.position();
            self.range(|this| this.flatten(&node.else_part));
            if node.kind == NodeKind::Skip {
                self.compiled.skip_counts.insert(jump, self.position() - start);
            }
        }
        if node.kind == NodeKind::Skip {
            self.compiled.skip_counts.insert(node.line, count);
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(rename = "EmevdRowKind")]
pub enum RowKind {
    #[default]
    Line,
    /// The jump that ends the body of a block and begins its else part.
    Else,
    /// The label that begins a case.
    Case,
    /// The heading of a switch's default part.
    Default,
    /// The foot of a block.
    End,
}

/// A row of the nested view: a line, or what a block needs besides its lines.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "EmevdRow")]
pub struct Row {
    pub kind: RowKind,
    /// The line, or that of the block that the row belongs to.
    pub line: usize,
    pub depth: usize,
    /// Of the row that heads a block, the row of its foot.
    pub end_row: Option<usize>,
    /// The row of the line that evaluates this condition.
    pub condition_of: Option<usize>,
    pub is_switch: bool,
    /// Of the row that heads a collapsed block, how many lines it hides. They have no rows.
    pub hidden: Option<usize>,
}

/// The rows of a tree, in the order of the file.
#[derive(Debug, Default)]
pub struct Rows {
    pub rows: Vec<Row>,
    /// Each line in a collapsed block, and the row that heads the block.
    pub hidden: HashMap<usize, usize>,
}

/// The rows of a tree. `is_collapsed` tells whether the block that a line heads is collapsed.
pub fn rows(nodes: &[Node], is_collapsed: &dyn Fn(usize) -> bool) -> Rows {
    let mut rows = Rows::default();
    rows.add(nodes, 0, is_collapsed);
    rows
}

impl Rows {
    fn add(&mut self, nodes: &[Node], depth: usize, is_collapsed: &dyn Fn(usize) -> bool) {
        for node in nodes {
            let header = self.rows.len() + node.conditions.len();
            let row = |line| Row { line, depth, ..Row::default() };
            self.rows.extend(node.conditions.iter().map(|line| Row { condition_of: Some(header), ..row(*line) }));
            self.rows.push(Row { is_switch: node.kind == NodeKind::Switch, ..row(node.line) });
            if !node.is_block() {
                continue;
            }

            let inner = |rows: &mut Self, nodes: &[Node]| rows.add(nodes, depth + 1, is_collapsed);
            if is_collapsed(node.line) {
                let mut inner = lines_of(std::slice::from_ref(node));
                inner.drain(..=node.conditions.len());
                self.rows[header].hidden = Some(inner.len());
                self.hidden.extend(inner.into_iter().map(|line| (line, header)));
            } else {
                inner(self, &node.body);
                if let Some(line) = node.else_line {
                    self.rows.push(Row { kind: RowKind::Else, ..row(line) });
                    inner(self, &node.else_part);
                }
                if node.kind == NodeKind::Switch {
                    self.rows.push(Row { kind: RowKind::Default, ..row(node.line) });
                    inner(self, &node.default);
                }
                for case in &node.cases {
                    let Some((label, rest)) = case.split_first() else { continue };
                    self.rows.push(Row { kind: RowKind::Case, ..row(label.line) });
                    inner(self, rest);
                }
            }
            self.rows.push(Row { kind: RowKind::End, ..row(node.line) });
            self.rows[header].end_row = Some(self.rows.len() - 1);
        }
    }
}

/// The rows of the flat view: one for each line.
pub fn flat_rows(script: &Script) -> Vec<Row> {
    (0..script.lines.len()).map(|line| Row { line, ..Row::default() }).collect()
}

/// The lines that the blocks show the jumps of, so that they need no bracket.
pub fn structured_lines(nodes: &[Node]) -> HashSet<usize> {
    fn add(nodes: &[Node], lines: &mut HashSet<usize>) {
        for node in nodes {
            if node.exit_level.is_some() || node.is_block() {
                lines.insert(node.line);
            }
            lines.extend(node.else_line);
            if node.kind == NodeKind::Switch {
                lines.extend(node.body.iter().map(|selector| selector.line));
            }
            node.parts().for_each(|(_, nodes)| add(nodes, lines));
        }
    }
    let mut lines = HashSet::new();
    add(nodes, &mut lines);
    lines
}
