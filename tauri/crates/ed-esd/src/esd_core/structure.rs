//! A machine as nested code (`EsdStructure`).
//!
//! A state that a single transition leads to, and that isn't the head of a loop, is drawn inside that transition. Then
//! chains read as sequences, and branches as if, else if and else. Every other state comes after the state that all
//! ways to it go through, at the depth of that one. What the machine can't reach from its start is at the end.

use std::iter::once;
use std::ops::Range;

use serde::Serialize;
use ts_rs::TS;

use super::expr::{Expr, ALWAYS, CALL_DONE, MACHINE_ARG};
use super::layout::{CommandsOf, Inside, Place, Row, RowBlock, Rows, Unfolded};
use super::model::{EsdModel, Machine, StateId};

/// How the target of a transition is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, TS)]
pub enum Flow {
    /// It has none, and only leads to its subconditions.
    None,
    /// Inside the transition, which is the only one that leads there.
    Inline,
    /// Right after the block that the transition is in.
    Next,
    /// Further down in a block around it.
    Forward,
    /// It is the head of a loop around the transition.
    Repeat,
    /// Any other jump: back to a state that isn't the head of a loop around it, or out of a part that isn't reached.
    Goto,
    /// The machine has no such state.
    Missing,
}

/// The word that the block of a transition starts with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, TS)]
pub enum Label {
    If,
    ElseIf,
    Else,
    /// In a state that waits.
    When,
    /// The first transition is always taken, and has something in it.
    Then,
    /// The first transition is always taken, and is only a jump.
    GoTo,
    /// Waits for the machine that the state called.
    CallDone,
}

/// How a state is shown in the code view.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct StepLook {
    /// It is in the only transition that leads to it.
    pub inline: bool,
    /// A transition in its own block comes back to it.
    pub loop_head: bool,
    /// None of its transitions is always taken, so the machine waits for one.
    pub waits: bool,
    /// It has no transitions, so the machine stays there.
    pub stops: bool,
}

/// How a condition is shown in the code view.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
pub struct BranchLook {
    pub flow: Flow,
    pub label: Label,
}

/// A machine as code.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Code {
    /// The states by ID.
    pub steps: Vec<Step>,
    /// The conditions of the first step at every place where they are, then those of the second, and so on.
    pub branches: Vec<Branch>,
    /// The steps at the outermost level. The first is where the machine starts.
    pub top: Vec<usize>,
    /// How many arguments the machine reads.
    pub args: usize,
}

/// A state in the code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    pub id: i64,
    pub state: StateId,
    pub look: StepLook,
    /// Which of the branches are its own.
    pub branches: Range<usize>,
    /// The steps that come after it at the same depth.
    pub after: Vec<usize>,
}

/// A condition in the code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Branch {
    pub place: Place,
    /// The one it belongs to.
    pub step: usize,
    /// The one it leads to.
    pub target: Option<usize>,
    pub look: BranchLook,
    /// The only transition of its state, always taken, with nothing in it, to what is drawn next. It isn't drawn.
    pub fallthrough: bool,
}

impl Branch {
    /// The step that is drawn in it.
    pub fn inlined(&self) -> Option<usize> {
        self.target.filter(|_| self.look.flow == Flow::Inline)
    }
}

/// What comes next in the code, by its place in [`Code::steps`] or [`Code::branches`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Visit {
    Step(usize),
    /// Its subconditions and the step in it come next, then its end.
    Branch(usize),
    End(usize),
}

impl Code {
    pub fn new(model: &EsdModel, machine: &Machine) -> Self {
        let Unfolded { states, places } = Unfolded::new(model, machine);
        let mut code = Self { args: model.arg_count(machine), ..Self::default() };
        let mut places = places.into_iter();
        for (step, (id, state, range)) in states.into_iter().enumerate() {
            let conditions = &model[state].conditions;
            let look = StepLook {
                waits: !conditions.is_empty() && !conditions.iter().any(|id| model[*id].evaluator == ALWAYS),
                stops: conditions.is_empty(),
                ..StepLook::default()
            };
            for place in places.by_ref().take(range.len()) {
                // The flow and the label are found out below
                let look = BranchLook { flow: Flow::None, label: Label::If };
                code.branches.push(Branch { place, step, target: None, look, fallthrough: false });
            }
            code.steps.push(Step { id, state, look, branches: range, after: Vec::new() });
        }
        code.place_steps(model);
        code.mark_next();
        code.label(model);
        code
    }

    /// Finds out what each branch leads to and where each step is drawn.
    fn place_steps(&mut self, model: &EsdModel) {
        let Self { steps, branches, top, .. } = self;
        let mut graph = Graph { next: vec![Vec::new(); steps.len()], from: vec![Vec::new(); steps.len()] };
        for branch in branches.iter_mut() {
            let Some(target) = model[branch.place.condition].target else { continue };
            branch.target = steps.binary_search_by_key(&target, |step| step.id).ok();
            branch.look.flow = Flow::Missing;
            if let Some(target) = branch.target {
                graph.next[branch.step].push(target);
                graph.from[target].push(branch.step);
            }
        }

        let walk = graph.walk();
        let dominators = Dominators::new(&graph, &walk);
        for (step, from) in graph.from.iter().enumerate() {
            let look = &mut steps[step].look;
            look.loop_head = from.iter().any(|from| dominators.is_above(step, *from));
            // It isn't the head of a loop then: that has one more, or is a root
            look.inline = from.len() == 1 && !walk.is_root(step);
        }
        for branch in branches {
            let Some(target) = branch.target else { continue };
            branch.look.flow = if steps[target].look.inline {
                Flow::Inline
            } else if dominators.is_above(target, branch.step) {
                Flow::Repeat
            } else if walk.place[target] > walk.place[branch.step] {
                Flow::Forward
            } else {
                Flow::Goto
            };
        }
        for &step in &walk.order {
            if !steps[step].look.inline {
                dominators.above(step).map_or(&mut *top, |above| &mut steps[above].after).push(step);
            }
        }
    }

    /// Finds the jumps to what is drawn next anyway.
    fn mark_next(&mut self) {
        /// The steps of a list with what follows each.
        fn followed(list: &[usize], last: Option<usize>) -> impl Iterator<Item = (usize, Option<usize>)> + '_ {
            let next = list.iter().skip(1).copied().map(Some).chain(once(last));
            list.iter().copied().zip(next)
        }
        let mut open: Vec<_> = followed(&self.top, None).collect();
        while let Some((step, last)) = open.pop() {
            let Step { after, branches, .. } = &self.steps[step];
            open.extend(followed(after, last));
            let next = after.first().copied().or(last);
            for branch in &mut self.branches[branches.clone()] {
                if matches!(branch.look.flow, Flow::Forward | Flow::Goto) && branch.target == next {
                    branch.look.flow = Flow::Next;
                }
                open.extend(branch.inlined().map(|step| (step, next)));
            }
        }
    }

    fn label(&mut self, model: &EsdModel) {
        for branch in &mut self.branches {
            let Place { depth, index, .. } = branch.place;
            let condition = &model[branch.place.condition];
            let step = &self.steps[branch.step];
            let always = condition.evaluator == ALWAYS;
            let is_empty = condition.pass.is_empty() && condition.subconditions.is_empty();
            branch.look.label = if condition.evaluator == CALL_DONE {
                Label::CallDone
            } else if step.look.waits && depth == 0 {
                Label::When
            } else {
                match (index, always) {
                    (0, false) => Label::If,
                    (0, true) if is_empty && branch.look.flow != Flow::Inline => Label::GoTo,
                    (0, true) => Label::Then,
                    (_, false) => Label::ElseIf,
                    (_, true) => Label::Else,
                }
            };
            branch.fallthrough =
                always && is_empty && step.branches.len() == 1 && matches!(branch.look.flow, Flow::Inline | Flow::Next);
        }
    }

    /// How many transitions are drawn in one way. With [`Flow::Goto`]: how many jumps couldn't be nested.
    pub fn count(&self, flow: Flow) -> usize {
        self.branches.iter().filter(|branch| branch.look.flow == flow).count()
    }

    /// Whether the conditions of a step aren't all there, because the machine is too large to repeat them at every
    /// place. Such code must not be written back.
    pub fn is_cut(&self) -> bool {
        self.branches.iter().any(|branch| branch.place.inside == Inside::Cut)
    }

    /// The code from top to bottom, with the depth of everything. A [fallthrough](Branch::fallthrough) is left out.
    pub fn walk(&self) -> impl Iterator<Item = (Visit, usize)> + '_ {
        enum Open {
            Step(usize),
            Branches(Range<usize>),
            End(usize),
        }
        let steps = |steps: &[usize]| steps.iter().rev().copied().map(Open::Step).collect::<Vec<_>>();
        let mut open: Vec<_> = steps(&self.top).into_iter().map(|step| (step, 1)).collect();
        std::iter::from_fn(move || loop {
            let (next, depth) = open.pop()?;
            match next {
                Open::Step(index) => {
                    let step = &self.steps[index];
                    open.extend(steps(&step.after).into_iter().map(|step| (step, depth)));
                    open.push((Open::Branches(step.branches.clone()), depth));
                    return Some((Visit::Step(index), depth));
                }
                Open::Branches(range) if range.is_empty() => {}
                Open::Branches(Range { start, end }) => {
                    let branch = &self.branches[start];
                    open.push((Open::Branches(branch.place.end..end), depth));
                    let inlined = branch.inlined().map(Open::Step);
                    if branch.fallthrough {
                        open.extend(inlined.map(|step| (step, depth)));
                        continue;
                    }
                    open.push((Open::End(start), depth));
                    open.extend(inlined.map(|step| (step, depth + 1)));
                    open.push((Open::Branches(start + 1..branch.place.end), depth + 1));
                    return Some((Visit::Branch(start), depth));
                }
                Open::End(branch) => return Some((Visit::End(branch), depth)),
            }
        })
    }

    /// The rows of the code view.
    pub fn rows(&self, model: &EsdModel, machine: &Machine) -> Vec<Row> {
        let mut rows = Rows::new(model, machine);
        if !self.steps.is_empty() {
            rows.add(0, None, RowBlock::Function { args: self.args });
        }
        for (visit, depth) in self.walk() {
            match visit {
                Visit::Step(step) => {
                    let Step { id, state, look, .. } = self.steps[step];
                    rows.add(depth, id, RowBlock::State { state, look: Some(look) });
                    // Commands on entry need no label where there are no others
                    let has_others = !model[state].during.is_empty() || !model[state].exit.is_empty();
                    rows.add_commands(depth, id, CommandsOf::Entry(state), has_others);
                    rows.add_commands(depth, id, CommandsOf::During(state), true);
                    rows.add_commands(depth, id, CommandsOf::Exit(state), true);
                }
                Visit::Branch(branch) => {
                    let Branch { place, step, look, .. } = &self.branches[branch];
                    let id = self.steps[*step].id;
                    rows.open(depth, id, place, Some(*look));
                    if place.inside != Inside::Cut {
                        rows.add_commands(depth + 1, id, CommandsOf::Pass(place.condition), false);
                    }
                }
                Visit::End(_) => rows.close(),
            }
        }
        rows.finish()
    }
}

/// Which step leads to which, once for every transition.
struct Graph {
    next: Vec<Vec<usize>>,
    from: Vec<Vec<usize>>,
}

/// A walk over all steps, each part from its root on: first the start, then what it doesn't reach.
struct Walk {
    /// The steps in reverse postorder, so that a step comes after those that all ways to it go through.
    order: Vec<usize>,
    /// Where each step is in that order.
    place: Vec<usize>,
    /// The steps as they were found, and the number of each step, which counts them from 1. 0 stands for what is above
    /// all roots.
    found: Vec<usize>,
    number: Vec<usize>,
    /// By number: which one it was found from.
    parent: Vec<usize>,
}

impl Graph {
    fn walk(&self) -> Walk {
        let count = self.next.len();
        let (mut order, mut found, mut number, mut parent) = (Vec::new(), Vec::new(), vec![0; count], vec![0]);
        let unled = (0..count).filter(|step| self.from[*step].is_empty());
        for root in (0..count).take(1).chain(unled).chain(0..count) {
            if number[root] != 0 {
                continue;
            }
            let part = order.len();
            let mut open = Vec::new();
            let mut enter = Some((root, 0));
            loop {
                if let Some((step, from)) = enter.take() {
                    found.push(step);
                    number[step] = found.len();
                    parent.push(from);
                    open.push((step, self.next[step].iter()));
                }
                let Some((step, targets)) = open.last_mut() else { break };
                match targets.find(|target| number[**target] == 0) {
                    Some(target) => enter = Some((*target, number[*step])),
                    None => {
                        order.push(*step);
                        open.pop();
                    }
                }
            }
            order[part..].reverse();
        }
        let mut place = vec![0; count];
        for (index, step) in order.iter().enumerate() {
            place[*step] = index;
        }
        Walk { order, place, found, number, parent }
    }
}

impl Walk {
    fn is_root(&self, step: usize) -> bool {
        self.parent[self.number[step]] == 0
    }
}

/// Which steps all ways from the roots to a step go through. Everything is by the numbers of [`Walk`].
struct Dominators<'a> {
    walk: &'a Walk,
    /// The nearest of them.
    above: Vec<usize>,
    /// An order in which each comes right before all that it is above of: its place, up to the end of theirs.
    places: Vec<Range<usize>>,
}

impl<'a> Dominators<'a> {
    /// The algorithm of Lengauer and Tarjan. Shorter ones take the square of the number of states for some machines.
    fn new(graph: &Graph, walk: &'a Walk) -> Self {
        let count = walk.parent.len();
        let mut lowest: Vec<_> = (0..count).collect();
        let mut forest = Forest { up: vec![None; count], best: lowest.clone() };
        let mut waiting = vec![Vec::new(); count];
        let mut above = vec![0; count];
        for this in (1..count).rev() {
            let parent = walk.parent[this];
            lowest[this] = parent;
            for from in &graph.from[walk.found[this - 1]] {
                let best = forest.best(walk.number[*from], &lowest);
                lowest[this] = lowest[this].min(lowest[best]);
            }
            waiting[lowest[this]].push(this);
            forest.up[this] = Some(parent);
            for one in std::mem::take(&mut waiting[parent]) {
                let best = forest.best(one, &lowest);
                above[one] = if lowest[best] < lowest[one] { best } else { parent };
            }
        }
        for this in 1..count {
            if above[this] != lowest[this] {
                above[this] = above[above[this]];
            }
        }

        let mut sizes = vec![1; count];
        for this in (1..count).rev() {
            sizes[above[this]] += sizes[this];
        }
        let mut places = vec![0..sizes[0]; count];
        let mut next = vec![1; count];
        for this in 1..count {
            let start = next[above[this]];
            places[this] = start..start + sizes[this];
            next[above[this]] = places[this].end;
            next[this] = start + 1;
        }
        Self { walk, above, places }
    }

    /// The nearest step that all ways to this one go through, if any.
    fn above(&self, step: usize) -> Option<usize> {
        let above = self.above[self.walk.number[step]];
        above.checked_sub(1).map(|index| self.walk.found[index])
    }

    /// Whether all ways to `other` go through `step`, or they are the same.
    fn is_above(&self, step: usize, other: usize) -> bool {
        self.places[self.walk.number[step]].contains(&self.places[self.walk.number[other]].start)
    }
}

/// The part of a walk that [`Dominators::new`] is done with.
struct Forest {
    up: Vec<Option<usize>>,
    best: Vec<usize>,
}

impl Forest {
    /// The one with the lowest value among this one and those above it, without the uppermost.
    fn best(&mut self, this: usize, lowest: &[usize]) -> usize {
        // Those on the way are put right below the uppermost, so that the next time is faster
        let mut path = Vec::new();
        let mut at = this;
        while let Some(up) = self.up[at].filter(|up| self.up[*up].is_some()) {
            path.push((at, up));
            at = up;
        }
        for (at, up) in path.into_iter().rev() {
            if lowest[self.best[up]] < lowest[self.best[at]] {
                self.best[at] = self.best[up];
            }
            self.up[at] = self.up[up];
        }
        self.best[this]
    }
}

impl EsdModel {
    /// How many arguments a machine reads: one more than the highest that it names. Those from 64 on don't count.
    pub fn arg_count(&self, machine: &Machine) -> usize {
        let named = |code: &Vec<u8>| {
            let Some(root) = Expr::decode(code) else { return 0 };
            let (mut open, mut count) = (vec![&root], 0);
            while let Some(node) = open.pop() {
                if let Expr::Unary { op: MACHINE_ARG, value } = node {
                    count = count.max(value.constant().filter(|arg| (0..64).contains(arg)).map_or(0, |arg| arg + 1));
                }
                open.extend(node.children());
            }
            count as usize
        };
        let of_commands = self.commands_of(machine).flat_map(|id| &self[id].args).map(named);
        let of_conditions = self.conditions_of(machine).into_iter().map(|id| named(&self[id].evaluator));
        of_commands.chain(of_conditions).max().unwrap_or(0)
    }
}
