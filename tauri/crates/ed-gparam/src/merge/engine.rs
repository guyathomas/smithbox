//! GparamMerge.BuildPlan. Repeated keys are distinct slots. Repeated IDs are a single ordered set
//! of time-of-day keyframes. The order of different IDs is not significant.
use std::collections::HashMap;
use std::fmt::{self, Display};
use std::hash::{Hash, Hasher};
use std::sync::Arc;

use indexmap::IndexMap;
use sb_core::merge::editor::{Difference, Policy, Row};
use sb_core::merge::MergeKind;
use sb_scripts::gparam::{Field, Gparam, Param};

use crate::gparam_core::{float_key, ValueRow, ValueType};
use crate::search_massedit::target::{RowSpot, Spot, Spots};

#[derive(Debug, Clone)]
pub(super) struct Slot {
    pub key: Arc<str>,
    pub occurrence: usize,
    index: usize,
}

impl PartialEq for Slot {
    fn eq(&self, other: &Self) -> bool {
        self.occurrence == other.occurrence && self.key == other.key
    }
}

impl Eq for Slot {}

impl Hash for Slot {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.key.hash(state);
        self.occurrence.hash(state);
    }
}

impl Display for Slot {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.key)?;
        if self.occurrence > 0 {
            write!(f, " [{}]", self.occurrence + 1)?;
        }
        Ok(())
    }
}

impl Slot {
    fn spot(&self) -> Spot {
        Spot { id: None, key: self.key.to_string(), index: self.index }
    }
}

pub(super) fn slots<'a, T: 'a>(items: impl IntoIterator<Item = (&'a str, T)>) -> IndexMap<Slot, T> {
    let mut seen = HashMap::<_, usize>::new();
    items
        .into_iter()
        .enumerate()
        .map(|(index, (key, value))| {
            let occurrence = seen.entry(key).or_default();
            let slot = Slot { key: key.into(), occurrence: *occurrence, index };
            *occurrence += 1;
            (slot, value)
        })
        .collect()
}

fn union<'a, K: Hash + Eq, V>(mine: &'a IndexMap<K, V>, theirs: &'a IndexMap<K, V>) -> impl Iterator<Item = &'a K> {
    mine.keys().chain(theirs.keys().filter(|k| !mine.contains_key(*k)))
}

/// Insertion after the nearest preceding key still present. One shared order per group or field.
#[derive(Debug, Clone)]
pub(super) struct Order<K>(Arc<[K]>);

impl<K: Clone + Eq> Order<K> {
    fn of<V>(map: &IndexMap<K, V>) -> Self {
        Self(map.keys().cloned().collect())
    }

    pub fn insert_at(&self, key: &K, mut last: impl FnMut(&K) -> Option<usize>) -> usize {
        let before = self.0.iter().position(|id| id == key).unwrap_or_default();
        self.0[..before].iter().rev().find_map(&mut last).map_or(0, |n| n + 1)
    }
}

#[derive(Debug, Clone)]
pub(super) struct Swap<T> {
    pub mine: Option<T>,
    pub theirs: Option<T>,
}

impl<T> Swap<T> {
    pub fn matches(&self, now: Option<&T>, same: impl Fn(&T, &T) -> bool) -> bool {
        match (&self.mine, now) {
            (Some(old), Some(now)) => same(old, now),
            (None, None) => true,
            _ => false,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Header(pub bool, pub f32, pub f32);

impl From<&Gparam> for Header {
    fn from(file: &Gparam) -> Self {
        Self(file.unk0d, file.unk40, file.unk50)
    }
}

impl PartialEq for Header {
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0 && float_key(self.1) == float_key(other.1) && float_key(self.2) == float_key(other.2)
    }
}

pub(super) type GroupText = (String, Vec<String>);
pub(super) type FieldText = (String, i16);

#[derive(Debug, Clone)]
pub(super) enum Operation {
    Header(Swap<Header>),
    Group(Swap<Param>, Order<Slot>),
    GroupText(Swap<GroupText>),
    Field(Swap<Field>, Order<Slot>),
    FieldText(Swap<FieldText>),
    Frames(Swap<Vec<ValueRow>>, Order<i32>, i32, ValueType),
}

#[derive(Debug, Clone)]
pub(super) struct Change {
    pub group: Option<Slot>,
    pub field: Option<Slot>,
    pub operation: Operation,
}

impl Change {
    pub fn spots(&self) -> Option<Spots> {
        let group = self.group.as_ref()?.spot();
        let field = self.field.as_ref().map(Slot::spot);
        let row = match &self.operation {
            Operation::Frames(swap, ..) => swap.mine.as_ref().and_then(|v| v.first()).map(|r| RowSpot::new(None, 0, r)),
            _ => None,
        };
        Some(Spots { group, field, row })
    }

    pub fn order(&self) -> (bool, usize, std::cmp::Reverse<usize>) {
        let (remove, level, slot) = match &self.operation {
            Operation::Header(_) => (false, 0, None),
            Operation::Group(swap, _) => (swap.theirs.is_none(), 1, self.group.as_ref()),
            Operation::GroupText(_) => (false, 2, None),
            Operation::Field(swap, _) => (swap.theirs.is_none(), 3, self.field.as_ref()),
            Operation::FieldText(_) => (false, 4, None),
            Operation::Frames(swap, ..) => (swap.theirs.is_none(), 5, None),
        };
        // Deleting a lower duplicate first would shift the ordinal of the next one.
        let last = if remove { slot.map_or(0, |s| s.occurrence) } else { 0 };
        (!remove, level, std::cmp::Reverse(last))
    }
}

fn frames(field: &Field) -> (ValueType, IndexMap<i32, Vec<ValueRow>>) {
    let (ty, rows) = ValueType::from_file(field.values.clone());
    let mut values = IndexMap::<_, Vec<_>>::new();
    for row in rows {
        values.entry(row.id).or_default().push(row);
    }
    (ty, values)
}

pub(super) fn same_frames(a: &[ValueRow], b: &[ValueRow]) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b)
            .all(|(a, b)| float_key(a.time_of_day) == float_key(b.time_of_day) && a.value.is_same(&b.value))
}

fn same_type(a: &Field, b: &Field) -> bool {
    std::mem::discriminant(&a.values) == std::mem::discriminant(&b.values)
}

pub(super) fn same_field(a: &Field, b: &Field) -> bool {
    if a.name != b.name || a.unk != b.unk || !same_type(a, b) {
        return false;
    }
    let (_, a) = frames(a);
    let (_, b) = frames(b);
    a.len() == b.len() && a.iter().all(|(id, values)| b.get(id).is_some_and(|other| same_frames(values, other)))
}

fn fields(group: &Param) -> IndexMap<Slot, &Field> {
    slots(group.fields.iter().map(|field| (field.key.as_str(), field)))
}

pub(super) fn same_group(a: &Param, b: &Param) -> bool {
    if a.name != b.name || a.comments != b.comments || a.fields.len() != b.fields.len() {
        return false;
    }
    let b = fields(b);
    fields(a).iter().all(|(slot, field)| b.get(slot).is_some_and(|other| same_field(field, other)))
}

struct Builder {
    policy: Policy,
    items: Vec<Difference<Change>>,
    group: Option<Slot>,
    field: Option<Slot>,
}

impl Builder {
    fn compare<T: Clone>(
        &mut self,
        sides: [Option<&T>; 3],
        same: impl Fn(&T, &T) -> bool,
        describe: impl Fn(&T) -> String,
        make: impl FnOnce(Swap<T>) -> Operation,
    ) {
        let [base, mine, theirs] = sides;
        let Some((kind, choice)) = self.policy.classify(base, mine, theirs, &same) else { return };
        let values = sides.map(|side| side.map(&describe));
        let operation = make(Swap { mine: mine.cloned(), theirs: theirs.cloned() });
        let mut path = self.group.as_ref().map(ToString::to_string).unwrap_or_else(|| "(header)".into());
        if let Some(field) = &self.field {
            path = format!("{path} → {field}");
        }
        let mut detail = match &operation {
            Operation::Header(_) => "Header",
            Operation::Group(..) => "Group",
            Operation::GroupText(_) => "Group properties",
            Operation::Field(..) => "Field",
            Operation::FieldText(_) => "Field properties",
            Operation::Frames(_, _, id, _) => {
                path = format!("{path} → {id}");
                "Value"
            }
        }
        .to_owned();
        if kind == MergeKind::Conflict {
            let reason = if matches!(&operation, Operation::Field(_, _)) && mine.is_some() {
                "Type mismatch"
            } else if mine.is_none() {
                "Deleted here, changed there"
            } else if base.is_none() {
                "Both added"
            } else {
                "Both changed"
            };
            detail.push_str(&format!(" · {reason}"));
        } else if kind == MergeKind::Removed && mine.zip(base).is_some_and(|(m, v)| !same(m, v)) {
            detail.push_str(" · Changed here");
        }
        let change = Change { group: self.group.clone(), field: self.field.clone(), operation };
        self.items.push((kind, choice, Row::new(path, detail, values, change)));
    }

    fn fields(&mut self, base: Option<&Param>, mine: &Param, theirs: &Param) {
        let (base, mine, theirs) = (base.map(fields).unwrap_or_default(), fields(mine), fields(theirs));
        let order = Order::of(&theirs);
        for key in union(&mine, &theirs) {
            self.field = Some(key.clone());
            let m = mine.get(key).copied();
            let t = theirs.get(key).copied();
            let mut v = base.get(key).copied();
            let mismatch = m.zip(t).is_some_and(|(m, t)| !same_type(m, t));
            if !mismatch {
                v = v.filter(|v| m.or(t).is_some_and(|f| same_type(f, v)));
                if let (Some(m), Some(t)) = (m, t) {
                    let props = [v, Some(m), Some(t)].map(|x| x.map(|f| (f.name.clone(), f.unk)));
                    self.compare(
                        props.each_ref().map(Option::as_ref),
                        PartialEq::eq,
                        |(name, unk)| format!("{name} ({unk})"),
                        Operation::FieldText,
                    );
                    self.values(v, m, t);
                    continue;
                }
            }
            self.compare(
                [v, m, t],
                same_field,
                |f| {
                    let ty = ValueType::from_file(f.values.clone()).0;
                    format!("{} ({}, {} values)", f.name, ty.label(), f.capacity)
                },
                |swap| Operation::Field(swap, order.clone()),
            );
        }
        self.field = None;
    }

    fn values(&mut self, base: Option<&Field>, mine: &Field, theirs: &Field) {
        let base = base.map(frames).map(|(_, rows)| rows).unwrap_or_default();
        let (ty, mine) = frames(mine);
        let (_, theirs) = frames(theirs);
        let order = Order::of(&theirs);
        for &id in union(&mine, &theirs) {
            self.compare(
                [base.get(&id), mine.get(&id), theirs.get(&id)],
                |a, b| same_frames(a, b),
                |rows| {
                    rows.iter()
                        .map(|r| format!("{}: {}", r.time_of_day, crate::ui::values::to_text(&r.value)))
                        .collect::<Vec<_>>()
                        .join(", ")
                },
                |swap| Operation::Frames(swap, order.clone(), id, ty),
            );
        }
    }
}

pub(super) fn compare(
    base: Option<&Gparam>,
    mine: &Gparam,
    theirs: &Gparam,
    policy: Policy,
) -> Vec<Difference<Change>> {
    let mut plan = Builder { policy, items: Vec::new(), group: None, field: None };
    let sides = [base, Some(mine), Some(theirs)];
    let headers = sides.map(|g| g.map(Header::from));
    plan.compare(
        headers.each_ref().map(Option::as_ref),
        PartialEq::eq,
        |Header(a, b, c)| format!("{a}, {b}, {c}"),
        Operation::Header,
    );
    let [base, mine, theirs] =
        sides.map(|file| slots(file.into_iter().flat_map(|g| &g.params).map(|p| (p.key.as_str(), p))));
    let order = Order::of(&theirs);
    for key in union(&mine, &theirs) {
        plan.group = Some(key.clone());
        let v = base.get(key).copied();
        let m = mine.get(key).copied();
        let t = theirs.get(key).copied();
        if let (Some(m), Some(t)) = (m, t) {
            let props = [v, Some(m), Some(t)].map(|p| p.map(|p| (p.name.clone(), p.comments.clone())));
            plan.compare(
                props.each_ref().map(Option::as_ref),
                PartialEq::eq,
                |(name, comments)| format!("{name} {}", comments.join(" ")),
                Operation::GroupText,
            );
            plan.fields(v, m, t);
        } else {
            plan.compare(
                [v, m, t],
                same_group,
                |p| format!("{} ({} fields)", p.name, p.fields.len()),
                |swap| Operation::Group(swap, order.clone()),
            );
        }
    }
    plan.items
}
