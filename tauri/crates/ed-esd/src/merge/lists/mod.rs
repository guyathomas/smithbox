//! Three-way list merge from EsdMergeLists. First match exact commands/condition trees in order.
//! A second pass can align a condition whose children have changed, but only when both gaps have
//! the same number of siblings with its evaluator, target and parent/leaf status.
mod guard;

use std::collections::{HashMap, HashSet};

use sb_core::merge::alignment::align;

use crate::esd_core::compare::{Comparison, Copier, Renumbering};
use crate::esd_core::{CommandId, Condition, ConditionId, Editing, EsdModel, State, StateId};

pub(super) use guard::Guard;

type Result<T> = std::result::Result<T, &'static str>;

pub(super) struct Hunk {
    pub path: String,
    pub values: [String; 3],
}

enum Segment<T> {
    Mine(T),
    Other(T),
    Choice { index: usize, mine: Vec<T>, other: Vec<T> },
    Nested(Box<Nested>),
}

struct Nested {
    mine: ConditionId,
    other: ConditionId,
    pass: Vec<Segment<CommandId>>,
    children: Vec<Segment<ConditionId>>,
}

pub(super) struct Lists {
    entry: Vec<Segment<CommandId>>,
    during: Vec<Segment<CommandId>>,
    exit: Vec<Segment<CommandId>>,
    conditions: Vec<Segment<ConditionId>>,
    pub hunks: Vec<Hunk>,
}

struct Work<'a> {
    models: [&'a EsdModel; 3],
    ids: &'a Renumbering,
    mid: i64,
    hunks: Vec<Hunk>,
    active: HashSet<[ConditionId; 3]>,
    // A small graph can represent an exponentially large tree. Depth alone doesn't limit it.
    visits_left: usize,
    added_pairs_left: usize,
}

trait Element: Copy {
    fn same(comparison: Comparison, a: Self, b: Self) -> bool;
    fn describe(self, model: &EsdModel) -> String;
    fn refine(_work: &Work, _side: usize, _a: &[Self], _b: &[Self], _map: &mut [Option<usize>]) -> Result<()> {
        Ok(())
    }
    fn nested(_work: &mut Work, _ids: [Self; 3], _path: String) -> Result<Segment<Self>> {
        Err("Both_Changed")
    }
}

fn hex(bytes: &[u8]) -> String {
    let mut text: String = bytes.iter().take(32).map(|byte| format!("{byte:02X}")).collect();
    if bytes.len() > 32 {
        text.push('…');
    }
    text
}

impl Element for CommandId {
    fn same(comparison: Comparison, a: Self, b: Self) -> bool {
        comparison.command(a, b)
    }
    fn describe(self, model: &EsdModel) -> String {
        let command = &model[self];
        let values = command.args.iter().map(|arg| hex(arg)).collect::<Vec<_>>();
        format!("{}[{}]({})", command.bank, command.id, values.join(", "))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct Key<'a> {
    target: Option<i64>,
    evaluator: &'a [u8],
    leaf: bool,
}

fn ranks<'a>(keys: &[Key<'a>]) -> Vec<(Key<'a>, usize, usize)> {
    let mut counts = HashMap::<_, usize>::new();
    let ranked: Vec<_> = keys
        .iter()
        .map(|key| {
            let count = counts.entry(*key).or_default();
            *count += 1;
            (*key, *count)
        })
        .collect();
    ranked.into_iter().map(|(key, rank)| (key, rank, counts[&key])).collect()
}

impl Element for ConditionId {
    fn same(comparison: Comparison, a: Self, b: Self) -> bool {
        comparison.condition(a, b)
    }
    fn describe(self, model: &EsdModel) -> String {
        let condition = &model[self];
        format!(
            "{} → {} · {} / {}",
            hex(&condition.evaluator),
            condition.target.map(|id| id.to_string()).unwrap_or_else(|| "—".into()),
            condition.pass.len(),
            condition.subconditions.len()
        )
    }

    fn refine(work: &Work, side: usize, a: &[Self], b: &[Self], map: &mut [Option<usize>]) -> Result<()> {
        let keys = |side: usize, items: &[Self]| {
            items
                .iter()
                .map(|id| {
                    let c = &work.models[side][*id];
                    let target = if side == 2 { c.target.map(|id| work.ids.state(work.mid, id)) } else { c.target };
                    Key { target, evaluator: &c.evaluator, leaf: c.subconditions.is_empty() }
                })
                .collect::<Vec<_>>()
        };
        let (left, right) = (keys(0, a), keys(side, b));
        let (mut i, mut j) = (0, 0);
        for end in 0..=a.len() {
            let Some(other) = map.get(end).copied().unwrap_or(Some(b.len())) else { continue };
            if i < end && j < other {
                let left = ranks(&left[i..end]);
                let right = ranks(&right[j..other]);
                let found = align(left.len(), right.len(), |l, r| left[l] == right[r]).ok_or("Too_Many_Items")?;
                for (offset, slot) in found.into_iter().enumerate() {
                    map[i + offset] = slot.map(|r| j + r);
                }
            }
            i = end + 1;
            j = other + 1;
        }
        Ok(())
    }

    fn nested(work: &mut Work, ids: [Self; 3], path: String) -> Result<Segment<Self>> {
        // ESD is a graph, so two changed condition trees can have a common ancestor.
        // A cycle or unreasonable nesting remains a whole-state conflict.
        work.visits_left = work.visits_left.checked_sub(1).ok_or("Too_Many_Items")?;
        if work.active.len() >= 48 || !work.active.insert(ids) {
            return Err("Cyclic_Conditions");
        }
        let [v, m, o] = std::array::from_fn(|i| &work.models[i][ids[i]]);
        let pass = work.compare([&v.pass, &m.pass, &o.pass], &format!("{path}/pass"))?;
        let children =
            work.compare([&v.subconditions, &m.subconditions, &o.subconditions], &format!("{path}/subconditions"))?;
        work.active.remove(&ids);
        Ok(Segment::Nested(Box::new(Nested { mine: ids[1], other: ids[2], pass, children })))
    }
}

impl<'a> Work<'a> {
    fn cmp(&self, left: usize, right: usize) -> Comparison<'a> {
        if right == 2 {
            Comparison::renumbered(self.models[left], self.models[right], self.ids, self.mid)
        } else {
            Comparison::new(self.models[left], self.models[right])
        }
    }

    fn compare<T: Element>(&mut self, rows: [&[T]; 3], path: &str) -> Result<Vec<Segment<T>>> {
        let [v, m, o] = rows;
        let alignment = |side| -> Result<Vec<_>> {
            let cmp = self.cmp(0, side);
            let target = rows[side];
            let mut found =
                align(v.len(), target.len(), |i, j| T::same(cmp, v[i], target[j])).ok_or("Too_Many_Items")?;
            T::refine(self, side, v, target, &mut found)?;
            Ok(found)
        };
        let (vm, vo) = (alignment(1)?, alignment(2)?);
        let [vm_eq, vo_eq, mo_eq] = [self.cmp(0, 1), self.cmp(0, 2), self.cmp(1, 2)];
        let mut segments = vec![];
        let (mut iv, mut im, mut io) = (0, 0, 0);
        for i in 0..=v.len() {
            let (mi, oi) = if i == v.len() {
                (m.len(), o.len())
            } else {
                let (Some(mi), Some(oi)) = (vm[i], vo[i]) else { continue };
                (mi, oi)
            };
            let (bv, bm, bo) = (&v[iv..i], &m[im..mi], &o[io..oi]);
            let same = |cmp, a: &[T], b: &[T]| a.len() == b.len() && a.iter().zip(b).all(|(&a, &b)| T::same(cmp, a, b));
            if bv.is_empty() {
                self.added_pairs_left =
                    self.added_pairs_left.checked_sub(bm.len().saturating_mul(bo.len())).ok_or("Too_Many_Items")?;
                segments.extend(bm.iter().copied().map(Segment::Mine));
                segments.extend(
                    bo.iter()
                        .filter(|&&right| !bm.iter().any(|&left| T::same(mo_eq, left, right)))
                        .copied()
                        .map(Segment::Other),
                );
            } else if same(vo_eq, bv, bo) || same(mo_eq, bm, bo) {
                segments.extend(bm.iter().copied().map(Segment::Mine));
            } else if same(vm_eq, bv, bm) {
                segments.extend(bo.iter().copied().map(Segment::Other));
            } else {
                let index = self.hunks.len();
                let sides = [bv, bm, bo];
                let values = std::array::from_fn(|side| {
                    if sides[side].is_empty() {
                        return "—".to_owned();
                    }
                    let mut shown: Vec<_> =
                        sides[side].iter().take(8).map(|id| id.describe(self.models[side])).collect();
                    if sides[side].len() > 8 {
                        shown.push("…".into())
                    }
                    shown.join("\n")
                });
                self.hunks.push(Hunk { path: path.to_owned(), values });
                segments.push(Segment::Choice { index, mine: bm.to_vec(), other: bo.to_vec() });
            }
            if i == v.len() {
                break;
            }
            segments.push(if T::same(vo_eq, v[i], o[oi]) || T::same(mo_eq, m[mi], o[oi]) {
                Segment::Mine(m[mi])
            } else if T::same(vm_eq, v[i], m[mi]) {
                Segment::Other(o[oi])
            } else {
                T::nested(self, [v[i], m[mi], o[oi]], format!("{path}[{i}]"))?
            });
            (iv, im, io) = (i + 1, mi + 1, oi + 1);
        }
        Ok(segments)
    }
}

impl Lists {
    pub fn compare(models: [&EsdModel; 3], states: [StateId; 3], ids: &Renumbering, mid: i64) -> Result<Self> {
        let mut work = Work {
            models,
            ids,
            mid,
            hunks: vec![],
            active: HashSet::new(),
            visits_left: 2048,
            added_pairs_left: 16_000_000,
        };
        let [v, m, o] = std::array::from_fn(|i| &models[i][states[i]]);
        Ok(Self {
            entry: work.compare([&v.entry, &m.entry, &o.entry], "entry")?,
            during: work.compare([&v.during, &m.during, &o.during], "while")?,
            exit: work.compare([&v.exit, &m.exit, &o.exit], "exit")?,
            conditions: work.compare([&v.conditions, &m.conditions, &o.conditions], "conditions")?,
            hunks: work.hunks,
        })
    }

    pub fn build(&self, edit: &mut Editing, copier: &mut Copier, mid: i64, take: &dyn Fn(usize) -> bool) -> State {
        State {
            entry: commands(&self.entry, edit, copier, take),
            during: commands(&self.during, edit, copier, take),
            exit: commands(&self.exit, edit, copier, take),
            conditions: conditions(&self.conditions, edit, copier, mid, take),
        }
    }
}

fn commands(
    parts: &[Segment<CommandId>],
    edit: &mut Editing,
    copier: &mut Copier,
    take: &dyn Fn(usize) -> bool,
) -> Vec<CommandId> {
    let mut result = vec![];
    for part in parts {
        match part {
            Segment::Mine(id) => result.push(*id),
            Segment::Other(id) => result.push(copier.command(edit, *id)),
            Segment::Choice { index, other, .. } if take(*index) => {
                result.extend(other.iter().map(|id| copier.command(edit, *id)))
            }
            Segment::Choice { mine, .. } => result.extend(mine),
            Segment::Nested(_) => unreachable!("only conditions have children"),
        }
    }
    result
}

fn conditions(
    parts: &[Segment<ConditionId>],
    edit: &mut Editing,
    copier: &mut Copier,
    mid: i64,
    take: &dyn Fn(usize) -> bool,
) -> Vec<ConditionId> {
    let mut result = vec![];
    for part in parts {
        match part {
            Segment::Mine(id) => result.push(*id),
            Segment::Other(id) => result.push(copier.condition(edit, *id, mid)),
            Segment::Choice { index, other, .. } if take(*index) => {
                result.extend(other.iter().map(|id| copier.condition(edit, *id, mid)))
            }
            Segment::Choice { mine, .. } => result.extend(mine),
            Segment::Nested(child) => {
                let condition = Condition {
                    target: edit[child.mine].target,
                    evaluator: edit[child.mine].evaluator.clone(),
                    pass: commands(&child.pass, edit, copier, take),
                    subconditions: conditions(&child.children, edit, copier, mid, take),
                };
                let built = edit.add_condition(condition);
                result.push(copier.share_merged(edit, child.mine, child.other, built));
            }
        }
    }
    result
}
